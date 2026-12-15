//! Owned test children and generated pixels; never a physical camera.
use logilux::{
    camera::{
        capture::{Dequeued, StreamIo},
        decode::{ColorEncoding, ColorRange, PixelFormat, VideoFormat},
        frame::{self, Direction, PreviewPacket},
    },
    error::{Error, Result},
};
use std::{
    fs::{self, File, OpenOptions},
    io::Write,
    os::{
        fd::{AsRawFd, FromRawFd},
        unix::{net::UnixStream, process::CommandExt},
    },
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};
use uuid::Uuid;
const SESSION: Uuid = Uuid::from_u128(42);

fn event(root: &Path, text: &str) {
    let mut f = OpenOptions::new()
        .create(true)
        .append(true)
        .open(root.join("events"))
        .unwrap();
    writeln!(f, "{text}").unwrap();
}
struct Generated {
    root: PathBuf,
    mode: String,
    data: Vec<u8>,
    frames: u64,
}
impl StreamIo for Generated {
    fn negotiate(&mut self) -> Result<VideoFormat> {
        event(&self.root, "negotiate");
        if self.mode == "failed-start" {
            return Err(Error::Unavailable("scripted initialization failed".into()));
        }
        let is_jpeg = self.mode.starts_with("jpeg-");
        let (width, height) = if is_jpeg {
            (64, 64)
        } else if self.mode == "large" {
            (1920, 1080)
        } else {
            (2, 1)
        };
        Ok(VideoFormat {
            width,
            height,
            stride: if is_jpeg { 0 } else { width * 2 },
            pixel_format: if is_jpeg {
                PixelFormat::Mjpeg
            } else {
                PixelFormat::Yuyv
            },
            encoding: ColorEncoding::Bt601,
            range: ColorRange::Limited,
        })
    }
    fn request_buffers(&mut self, _: u32) -> Result<u32> {
        event(&self.root, "request");
        Ok(1)
    }
    fn map_buffer(&mut self, _: u32) -> Result<usize> {
        event(&self.root, "map");
        if self.mode == "slow-init" {
            let deadline = Instant::now() + Duration::from_secs(3);
            while !self.root.join("allow-init").exists() && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(2));
            }
        }
        Ok(self.data.len())
    }
    fn queue(&mut self, _: u32) -> Result<()> {
        event(&self.root, "queue");
        Ok(())
    }
    fn stream_on(&mut self) -> Result<()> {
        event(&self.root, "on");
        Ok(())
    }
    fn next_buffer(&mut self, deadline: Instant, cancel: &AtomicBool) -> Result<Option<Dequeued>> {
        let stall = self.mode == "stall" || (self.mode == "live-stall" && self.frames > 0);
        let end = if stall {
            deadline
        } else {
            (Instant::now() + Duration::from_millis(20)).min(deadline)
        };
        while Instant::now() < end && !cancel.load(Ordering::Acquire) {
            std::thread::sleep(Duration::from_millis(2));
        }
        if stall || cancel.load(Ordering::Acquire) {
            return Ok(None);
        }
        self.frames += 1;
        let flagged = self.mode == "transient" && matches!(self.frames, 1 | 3 | 5);
        let empty = self.mode == "transient" && self.frames == 2;
        let truncated = self.mode == "jpeg-transient" && matches!(self.frames, 1 | 3);
        if flagged {
            event(&self.root, "driver:damaged");
        } else if empty {
            event(&self.root, "driver:empty");
        } else if truncated {
            event(&self.root, "driver:truncated-jpeg");
        }
        Ok(Some(Dequeued {
            index: 0,
            bytes_used: if empty {
                0
            } else {
                self.data.len() - usize::from(truncated)
            },
            error: flagged,
        }))
    }
    fn buffer(&self, _: u32) -> Result<&[u8]> {
        Ok(&self.data)
    }
    fn stream_off(&mut self) -> Result<()> {
        event(&self.root, "off");
        if self.mode == "failed-cleanup" {
            return Err(Error::Unavailable("scripted cleanup pending".into()));
        }
        Ok(())
    }
    fn unmap_buffer(&mut self, _: u32) -> Result<()> {
        event(&self.root, "unmap");
        Ok(())
    }
    fn release_buffers(&mut self) -> Result<()> {
        event(&self.root, "release");
        Ok(())
    }
}
fn command(root: &Path, mode: &str, control: i32, data: i32) -> Command {
    let mut c = Command::new(std::env::current_exe().unwrap());
    c.args(["--exact", "helper_child", "--ignored", "--test-threads=1"])
        .env("LOGILUX_TEST_CAMERA_ROOT", root)
        .env("LOGILUX_TEST_CAMERA_MODE", mode)
        .env("LOGILUX_TEST_CAMERA_CONTROL", control.to_string())
        .env("LOGILUX_TEST_CAMERA_DATA", data.to_string())
        .stdin(Stdio::null())
        .stdout(Stdio::from(
            File::create(root.join(format!("child-{mode}.log"))).unwrap(),
        ))
        .stderr(Stdio::null());
    // SAFETY: only async-signal-safe fcntl calls run after fork.
    unsafe {
        c.pre_exec(move || {
            for fd in [control, data] {
                if libc::fcntl(fd, libc::F_SETFD, 0) < 0 {
                    return Err(std::io::Error::last_os_error());
                }
            }
            Ok(())
        });
    }
    c
}
struct Running {
    child: OwnedChild,
    control: UnixStream,
    data: UnixStream,
    root: tempfile::TempDir,
    sequence: u64,
}
struct OwnedChild(Child);
impl std::ops::Deref for OwnedChild {
    type Target = Child;
    fn deref(&self) -> &Child {
        &self.0
    }
}
impl std::ops::DerefMut for OwnedChild {
    fn deref_mut(&mut self) -> &mut Child {
        &mut self.0
    }
}
impl Drop for OwnedChild {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
impl Running {
    fn start(mode: &str) -> Self {
        let root = tempfile::tempdir().unwrap();
        let (control, child_control) = UnixStream::pair().unwrap();
        let (data, child_data) = UnixStream::pair().unwrap();
        data.set_read_timeout(Some(Duration::from_secs(8))).unwrap();
        let child = command(
            root.path(),
            mode,
            child_control.as_raw_fd(),
            child_data.as_raw_fd(),
        )
        .spawn()
        .unwrap();
        Self {
            child: OwnedChild(child),
            control,
            data,
            root,
            sequence: 0,
        }
    }
    fn send(&mut self, packet: PreviewPacket) {
        frame::write_packet(&mut self.control, &packet).unwrap();
    }
    fn read(&mut self) -> PreviewPacket {
        frame::read_packet(
            &mut self.data,
            SESSION,
            Direction::ToConsumer,
            &mut self.sequence,
        )
        .unwrap()
    }
    fn wait(&mut self, seconds: u64) -> std::process::ExitStatus {
        let end = Instant::now() + Duration::from_secs(seconds);
        loop {
            if let Some(s) = self.child.try_wait().unwrap() {
                return s;
            }
            assert!(Instant::now() < end, "Helper did not exit");
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    fn events(&self) -> String {
        fs::read_to_string(self.root.path().join("events")).unwrap_or_default()
    }
}

#[test]
#[ignore = "owned child entry point; parent tests supply private descriptors"]
fn helper_child() {
    let root = PathBuf::from(std::env::var("LOGILUX_TEST_CAMERA_ROOT").unwrap());
    let mode = std::env::var("LOGILUX_TEST_CAMERA_MODE").unwrap();
    let control: i32 = std::env::var("LOGILUX_TEST_CAMERA_CONTROL")
        .unwrap()
        .parse()
        .unwrap();
    let data: i32 = std::env::var("LOGILUX_TEST_CAMERA_DATA")
        .unwrap()
        .parse()
        .unwrap();
    if mode == "thread-proof" {
        // The creator thread must remain alive even while its process survives.
        let (sender, receiver) = std::sync::mpsc::channel();
        let owner = std::thread::spawn(move || {
            let worker = OwnedChild(command(&root, "normal", control, data).spawn().unwrap());
            let end = Instant::now() + Duration::from_secs(8);
            while !root.join("frame-observed").exists() {
                assert!(Instant::now() < end);
                std::thread::sleep(Duration::from_millis(5));
            }
            sender
                .send(worker)
                .unwrap_or_else(|_| panic!("Proof owner disappeared"));
        });
        let mut worker = receiver.recv_timeout(Duration::from_secs(9)).unwrap();
        owner.join().unwrap();
        let end = Instant::now() + Duration::from_secs(2);
        let status = loop {
            if let Some(status) = worker.try_wait().unwrap() {
                break status;
            }
            assert!(Instant::now() < end);
            std::thread::sleep(Duration::from_millis(5));
        };
        use std::os::unix::process::ExitStatusExt;
        assert_eq!(status.signal(), Some(libc::SIGKILL));
        std::process::exit(0);
    }
    if mode == "parent-proof" {
        // This is an owned proof subprocess, not the parallel test runner.
        assert_eq!(unsafe { libc::prctl(libc::PR_SET_CHILD_SUBREAPER, 1) }, 0);
        let mut driver = OwnedChild(command(&root, "driver", control, data).spawn().unwrap());
        let end = Instant::now() + Duration::from_secs(8);
        while !root.join("frame-observed").exists() || !root.join("worker-pid").exists() {
            assert!(Instant::now() < end);
            std::thread::sleep(Duration::from_millis(5));
        }
        let pid: i32 = fs::read_to_string(root.join("worker-pid"))
            .unwrap()
            .parse()
            .unwrap();
        driver.kill().unwrap();
        driver.wait().unwrap();
        let mut status = 0;
        loop {
            let rc = unsafe { libc::waitpid(pid, &mut status, libc::WNOHANG) };
            if rc == pid {
                break;
            }
            assert!(rc == 0 && Instant::now() < end);
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(libc::WIFSIGNALED(status));
        assert_eq!(libc::WTERMSIG(status), libc::SIGKILL);
        std::process::exit(0);
    }
    if mode == "driver" {
        // The owned driver also dies if the proof parent fails or exits early.
        assert_eq!(
            unsafe { libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL) },
            0
        );
        let mut worker = OwnedChild(command(&root, "normal", control, data).spawn().unwrap());
        fs::write(root.join("worker-pid"), worker.id().to_string()).unwrap();
        loop {
            std::thread::sleep(Duration::from_millis(20));
            if let Some(s) = worker.try_wait().unwrap() {
                std::process::exit(if s.success() { 0 } else { 7 });
            }
        }
    }
    // SAFETY: these two distinct private descriptors were inherited for this child only.
    let input = unsafe { File::from_raw_fd(control) };
    let output = unsafe { File::from_raw_fd(data) };
    if mode == "tighter-limit" {
        let limit = libc::rlimit {
            rlim_cur: 384 * 1024 * 1024,
            rlim_max: 384 * 1024 * 1024,
        };
        assert_eq!(unsafe { libc::setrlimit(libc::RLIMIT_AS, &limit) }, 0);
    }
    let factory = || {
        let mut address = libc::rlimit {
            rlim_cur: 0,
            rlim_max: 0,
        };
        let mut core = libc::rlimit {
            rlim_cur: 0,
            rlim_max: 0,
        };
        assert_eq!(unsafe { libc::getrlimit(libc::RLIMIT_AS, &mut address) }, 0);
        assert_eq!(unsafe { libc::getrlimit(libc::RLIMIT_CORE, &mut core) }, 0);
        assert!(address.rlim_cur <= 512 * 1024 * 1024 && address.rlim_max <= 512 * 1024 * 1024);
        assert_eq!((core.rlim_cur, core.rlim_max), (0, 0));
        assert_eq!(unsafe { libc::prctl(libc::PR_GET_DUMPABLE) }, 0);
        if mode == "tighter-limit" {
            assert_eq!(
                (address.rlim_cur, address.rlim_max),
                (384 * 1024 * 1024, 384 * 1024 * 1024)
            );
        }
        // PROT_NONE reserves virtual space only. The kernel must refuse an
        // oversized mapping; undo it before asserting if the limit regresses.
        let length = 600 * 1024 * 1024;
        let mapping = unsafe {
            libc::mmap(
                std::ptr::null_mut(),
                length,
                libc::PROT_NONE,
                libc::MAP_PRIVATE | libc::MAP_ANONYMOUS,
                -1,
                0,
            )
        };
        let refused = mapping == libc::MAP_FAILED;
        let error = std::io::Error::last_os_error();
        if !refused {
            assert_eq!(unsafe { libc::munmap(mapping, length) }, 0);
        }
        assert!(refused);
        assert_eq!(error.raw_os_error(), Some(libc::ENOMEM));
        event(&root, "open");
        if mode == "busy-open" {
            return Err(std::io::Error::from_raw_os_error(libc::EBUSY).into());
        }
        if mode == "long-error" {
            return Err(Error::Unavailable("é".repeat(5000)));
        }
        let data = if mode.starts_with("jpeg-") {
            let pixels: Vec<u8> = (0..64_u8)
                .flat_map(|y| {
                    (0..64_u8).flat_map(move |x| {
                        [
                            x.wrapping_mul(17).wrapping_add(y.wrapping_mul(3)),
                            y.wrapping_mul(19).wrapping_add(x.wrapping_mul(5)),
                            x.wrapping_mul(7).wrapping_add(y.wrapping_mul(11)),
                        ]
                    })
                })
                .collect();
            let mut jpeg = Vec::new();
            image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 100)
                .encode(&pixels, 64, 64, image::ExtendedColorType::Rgb8)
                .unwrap();
            if matches!(mode.as_str(), "jpeg-truncated" | "jpeg-truncated-eoi") {
                let sos = jpeg.windows(2).position(|w| w == [0xff, 0xda]).unwrap();
                let scan =
                    sos + 2 + usize::from(u16::from_be_bytes([jpeg[sos + 2], jpeg[sos + 3]]));
                jpeg.truncate(scan + 1);
                if mode == "jpeg-truncated-eoi" {
                    jpeg.extend_from_slice(&[0xff, 0xd9]);
                }
            }
            jpeg
        } else if mode == "large" {
            [16, 128, 235, 128].repeat(1920 * 1080 / 2)
        } else {
            vec![16, 128, 235, 128]
        };
        Ok(Generated {
            root: root.clone(),
            mode: mode.clone(),
            data,
            frames: 0,
        })
    };
    let result = logilux::camera::helper::run_with_factory(factory, SESSION, input, output);
    if let Err(e) = &result {
        event(&root, &format!("error:{e}"));
    }
    std::process::exit(if result.is_ok() { 0 } else { 7 });
}

#[test]
fn hello_is_required_before_open_and_stop_can_precede_it() {
    let mut r = Running::start("normal");
    std::thread::sleep(Duration::from_millis(100));
    assert!(r.events().is_empty());
    r.send(PreviewPacket::Stop(SESSION));
    assert_eq!(r.read(), PreviewPacket::Stopped(SESSION));
    assert!(r.wait(2).success());
    assert!(r.events().is_empty());
}
#[test]
fn busy_open_reaches_the_subscriber_as_an_actionable_preview_error() {
    let mut r = Running::start("busy-open");
    r.send(PreviewPacket::Hello(SESSION));
    let PreviewPacket::Error { message, .. } = r.read() else {
        panic!("Expected an error before any preview frame");
    };
    assert!(message.contains("Camera is busy"), "{message}");
    assert!(message.contains("retry preview"), "{message}");
    assert!(!r.wait(2).success());
}
#[test]
fn generated_frames_limits_and_cleanup_precede_stopped() {
    let mut r = Running::start("normal");
    r.send(PreviewPacket::Hello(SESSION));
    for sequence in [1, 2] {
        let PreviewPacket::Frame(frame) = r.read() else {
            panic!("Expected generated frame")
        };
        assert_eq!(frame.sequence, sequence);
        assert_eq!(frame.rgb, [0, 0, 0, 255, 255, 255]);
    }
    r.send(PreviewPacket::Stop(SESSION));
    loop {
        if r.read() == PreviewPacket::Stopped(SESSION) {
            break;
        }
    }
    assert!(r.events().ends_with("off\nunmap\nrelease\n"));
    assert!(r.wait(2).success());
}
#[test]
fn transient_buffers_do_not_end_helper_startup_or_live_stream() {
    let mut r = Running::start("transient");
    r.send(PreviewPacket::Hello(SESSION));
    for sequence in [1, 2] {
        let PreviewPacket::Frame(frame) = r.read() else {
            panic!("Transient buffers must be discarded before publishing a valid frame")
        };
        assert_eq!(frame.sequence, sequence);
        assert_eq!(frame.rgb, [0, 0, 0, 255, 255, 255]);
    }
    let events = r.events();
    assert_eq!(
        events
            .lines()
            .filter(|line| *line == "driver:damaged")
            .count(),
        3
    );
    assert_eq!(
        events
            .lines()
            .filter(|line| *line == "driver:empty")
            .count(),
        1
    );
    r.send(PreviewPacket::Stop(SESSION));
    loop {
        if r.read() == PreviewPacket::Stopped(SESSION) {
            break;
        }
    }
    assert!(r.events().ends_with("off\nunmap\nrelease\n"));
    assert!(r.wait(2).success());
}
#[test]
fn bad_session_and_direction_do_not_open_a_camera() {
    for packet in [
        PreviewPacket::Hello(Uuid::from_u128(43)),
        PreviewPacket::Stopped(SESSION),
    ] {
        let mut r = Running::start("normal");
        r.send(packet);
        assert!(matches!(r.read(), PreviewPacket::Error { .. }));
        assert!(!r.wait(2).success());
        assert!(!r.events().contains("open"));
    }
}
#[test]
fn control_eof_before_hello_and_during_capture_retires_owned_work() {
    for started in [false, true] {
        let mut r = Running::start("normal");
        if started {
            r.send(PreviewPacket::Hello(SESSION));
            assert!(matches!(r.read(), PreviewPacket::Frame(_)));
        }
        r.control.shutdown(std::net::Shutdown::Write).unwrap();
        assert!(r.wait(2).success());
        if started {
            assert!(r.events().ends_with("off\nunmap\nrelease\n"));
        } else {
            assert!(r.events().is_empty());
        }
    }
}
#[test]
fn initialization_failure_emits_error_without_live_capture() {
    let mut r = Running::start("failed-start");
    r.send(PreviewPacket::Hello(SESSION));
    assert!(matches!(r.read(), PreviewPacket::Error { .. }));
    assert!(!r.wait(2).success());
    assert!(!r.events().contains("on\n"));
}

#[test]
fn jpeg_payload_recovery_is_bounded_and_cleanup_is_owned() {
    for mode in ["jpeg-truncated", "jpeg-truncated-eoi"] {
        let mut r = Running::start(mode);
        r.send(PreviewPacket::Hello(SESSION));
        assert!(
            matches!(r.read(), PreviewPacket::Error { message, .. } if message.contains("too many damaged or empty frames")),
            "Repeated malformed frames should exhaust the discard budget without publishing pixels"
        );
        assert_eq!(r.sequence, 0);
        assert!(!r.wait(2).success());
        let events = r.events();
        assert!(events.contains("off\nunmap\nrelease\n"), "{events}");
        assert_eq!(events.matches("release\n").count(), 1);
        assert_eq!(events.matches("queue\n").count(), 33);
    }
    let mut r = Running::start("jpeg-transient");
    r.send(PreviewPacket::Hello(SESSION));
    for sequence in [1, 2] {
        assert!(
            matches!(r.read(), PreviewPacket::Frame(frame) if frame.width == 64 && frame.height == 64 && frame.sequence == sequence)
        );
    }
    assert_eq!(r.events().matches("driver:truncated-jpeg\n").count(), 2);
    r.send(PreviewPacket::Stop(SESSION));
    loop {
        match r.read() {
            PreviewPacket::Frame(_) => {}
            PreviewPacket::Stopped(_) => break,
            _ => panic!("Expected cleanup acknowledgment after the valid JPEG"),
        }
    }
    assert!(r.wait(2).success());
    assert!(r.events().contains("off\nunmap\nrelease\n"));
}

#[test]
fn tighter_memory_limits_are_preserved_and_errors_stay_bounded_utf8() {
    let mut r = Running::start("tighter-limit");
    r.send(PreviewPacket::Hello(SESSION));
    assert!(matches!(r.read(), PreviewPacket::Frame(_)));
    r.send(PreviewPacket::Stop(SESSION));
    loop {
        if r.read() == PreviewPacket::Stopped(SESSION) {
            break;
        }
    }
    assert!(r.wait(2).success());
    let mut r = Running::start("long-error");
    r.send(PreviewPacket::Hello(SESSION));
    let PreviewPacket::Error { message, .. } = r.read() else {
        panic!("Expected bounded error");
    };
    assert_eq!(message.len(), frame::MAX_ERROR_BYTES);
    assert!(message.chars().all(|c| c == 'é'));
    assert!(!r.wait(2).success());
}

#[test]
fn interrupted_frame_contains_no_terminal_packet_inside_its_payload() {
    use std::io::Read;
    let mut r = Running::start("large");
    r.send(PreviewPacket::Hello(SESSION));
    let mut header = [0; frame::HEADER_BYTES];
    r.data.read_exact(&mut header).unwrap();
    assert_eq!(&header[..4], b"LPVX");
    assert_eq!(u16::from_le_bytes(header[6..8].try_into().unwrap()), 2);
    r.send(PreviewPacket::Stop(SESSION));
    // Do not drain until the producer is reaped: output must be interrupted.
    assert!(r.wait(2).success());
    let mut remainder = Vec::new();
    r.data.read_to_end(&mut remainder).unwrap();
    let declared = u32::from_le_bytes(header[40..44].try_into().unwrap()) as usize;
    assert!(remainder.len() < declared);
    // All generated bytes are black/white; LPVX would reveal an appended header.
    assert!(remainder.iter().all(|b| matches!(b, 0 | 255)));
    assert!(r.events().ends_with("off\nunmap\nrelease\n"));
}

#[test]
fn stop_during_partial_initialization_is_clean_cancellation() {
    let mut r = Running::start("slow-init");
    r.send(PreviewPacket::Hello(SESSION));
    let deadline = Instant::now() + Duration::from_secs(2);
    while !r.events().contains("map\n") {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(2));
    }
    r.send(PreviewPacket::Stop(SESSION));
    // Let the independent reader observe Stop while initialization is blocked.
    std::thread::sleep(Duration::from_millis(100));
    fs::write(r.root.path().join("allow-init"), "yes").unwrap();
    assert_eq!(r.read(), PreviewPacket::Stopped(SESSION));
    assert!(r.wait(2).success());
    assert!(r.events().ends_with("unmap\nrelease\n"));
    assert!(!r.events().contains("on\n"));
}

#[test]
fn cleanup_failure_and_invalid_live_control_never_confirm_stopped() {
    for mode in ["failed-cleanup", "normal"] {
        let mut r = Running::start(mode);
        r.send(PreviewPacket::Hello(SESSION));
        assert!(matches!(r.read(), PreviewPacket::Frame(_)));
        r.send(if mode == "normal" {
            PreviewPacket::Hello(SESSION)
        } else {
            PreviewPacket::Stop(SESSION)
        });
        loop {
            match r.read() {
                PreviewPacket::Frame(_) => {}
                PreviewPacket::Error { .. } => break,
                other => panic!("Invalid termination: {other:?}"),
            }
        }
        assert!(!r.wait(2).success());
        if mode == "normal" {
            assert!(r.events().contains("off\nunmap\nrelease\n"));
        } else {
            assert!(!r.events().contains("release\n"));
        }
    }
}

#[test]
fn missing_and_truncated_hello_have_bounded_errors_without_open() {
    for partial in [false, true] {
        let mut r = Running::start("normal");
        let now = Instant::now();
        if partial {
            r.control.write_all(b"LP").unwrap();
            r.control.shutdown(std::net::Shutdown::Write).unwrap();
        }
        assert!(matches!(r.read(), PreviewPacket::Error { .. }));
        assert!(!r.wait(2).success());
        assert!(!r.events().contains("open"));
        assert!(now.elapsed() < Duration::from_secs(7));
    }
}
#[test]
fn no_reader_and_stop_during_backpressure_are_bounded() {
    for stop in [false, true] {
        let mut r = Running::start("large");
        r.send(PreviewPacket::Hello(SESSION));
        if stop {
            std::thread::sleep(Duration::from_millis(100));
            r.send(PreviewPacket::Stop(SESSION));
        }
        let now = Instant::now();
        let status = r.wait(3);
        assert!(now.elapsed() < Duration::from_secs(2));
        if stop {
            assert!(status.success());
        } else {
            assert!(!status.success());
        }
        assert!(r.events().contains("off\nunmap\nrelease\n"));
    }
}
#[test]
fn startup_and_live_stalls_have_real_deadlines() {
    for (mode, minimum) in [("stall", 4), ("live-stall", 2)] {
        let mut r = Running::start(mode);
        let now = Instant::now();
        r.send(PreviewPacket::Hello(SESSION));
        if mode == "live-stall" {
            assert!(matches!(r.read(), PreviewPacket::Frame(_)));
        }
        assert!(matches!(r.read(), PreviewPacket::Error { .. }));
        assert!(
            now.elapsed() >= Duration::from_secs(minimum) && now.elapsed() < Duration::from_secs(7)
        );
        assert!(!r.wait(2).success());
        assert!(
            r.events().ends_with("error:Camera preview stalled\n")
                || r.events().contains("release\n")
        );
    }
}
#[test]
fn parent_death_kills_and_reaps_the_helper_in_an_owned_subreaper() {
    for mode in ["parent-proof", "thread-proof"] {
        let mut r = Running::start(mode);
        r.send(PreviewPacket::Hello(SESSION));
        assert!(matches!(r.read(), PreviewPacket::Frame(_)));
        fs::write(r.root.path().join("frame-observed"), "yes").unwrap();
        assert!(r.wait(5).success(), "{mode}");
    }
}
#[test]
fn internal_cli_does_not_require_home_or_start_the_service() {
    let mut command = Command::new(env!("CARGO_BIN_EXE_logilux"));
    command
        .args([
            "camera-preview-helper",
            "logilux_qa_missing_camera",
            &SESSION.to_string(),
        ])
        .env_remove("HOME")
        .env_remove("XDG_STATE_HOME")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let mut child = OwnedChild(command.spawn().unwrap());
    let mut control = child.stdin.take().unwrap();
    let mut output = child.stdout.take().unwrap();
    frame::write_packet(&mut control, &PreviewPacket::Stop(SESSION)).unwrap();
    let end = Instant::now() + Duration::from_secs(2);
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if Instant::now() >= end {
            let _ = child.kill();
            let _ = child.wait();
            panic!("CLI helper did not exit");
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    let result = frame::read_packet(&mut output, SESSION, Direction::ToConsumer, &mut 0);
    assert_eq!(result.unwrap(), PreviewPacket::Stopped(SESSION));
    assert!(status.success());
}
