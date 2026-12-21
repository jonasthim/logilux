//! Private Unix leases and owned generated producers; no video device access.
use logilux::{
    camera::{
        frame::{self, Direction, PreviewPacket, RgbFrame},
        preview::{PreviewSessions, PreviewSourceFactory, SessionDescriptor},
    },
    devices::Device,
};
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    os::{
        fd::{AsRawFd, FromRawFd, OwnedFd},
        linux::net::SocketAddrExt,
        unix::{
            net::{SocketAddr, UnixStream},
            process::CommandExt,
        },
    },
    path::{Path, PathBuf},
    process::{Child, ChildStdout, Command, Stdio},
    sync::Arc,
    time::{Duration, Instant},
};
use uuid::Uuid;

fn camera(id: &str) -> Device {
    Device {
        id: id.into(),
        model_id: "generated-camera".into(),
        name: "Generated camera".into(),
        kind: "CAMERA".into(),
        usb_id: "046d:086b".into(),
        hid_path: None,
        capabilities: vec![],
        status: "Synthetic".into(),
        battery: None,
        hidpp: None,
    }
}
fn event(root: &Path, text: &str) {
    writeln!(
        OpenOptions::new()
            .create(true)
            .append(true)
            .open(root.join("events"))
            .unwrap(),
        "{text}"
    )
    .unwrap();
}
fn events(root: &Path) -> String {
    fs::read_to_string(root.join("events")).unwrap_or_default()
}
fn producer(root: &Path, mode: &str, device: &Device, session: Uuid) -> Child {
    let (parent, child) = UnixStream::pair().unwrap();
    let fd = child.as_raw_fd();
    let mut command = Command::new(std::env::current_exe().unwrap());
    command
        .args(["--exact", "producer_child", "--ignored", "--test-threads=1"])
        .env("LOGILUX_PREVIEW_TEST_ROOT", root)
        .env("LOGILUX_PREVIEW_TEST_MODE", mode)
        .env("LOGILUX_PREVIEW_TEST_DEVICE", &device.id)
        .env("LOGILUX_PREVIEW_TEST_SESSION", session.to_string())
        .env("LOGILUX_PREVIEW_TEST_DATA", fd.to_string())
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    // SAFETY: only async-signal-safe descriptor flags change after fork.
    unsafe {
        command.pre_exec(move || {
            if libc::fcntl(fd, libc::F_SETFD, 0) < 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    let mut spawned = command.spawn().unwrap();
    spawned.stdout = Some(ChildStdout::from(OwnedFd::from(parent)));
    spawned
}
fn manager(root: &Path, mode: &str) -> PreviewSessions {
    PreviewSessions::with_factory(factory(root, mode))
}
fn factory(root: &Path, mode: &str) -> Arc<dyn PreviewSourceFactory> {
    let root = root.to_path_buf();
    let mode = mode.to_owned();
    Arc::new(move |device: &Device, session| {
        event(&root, &format!("spawn:{}", device.id));
        if mode == "delayed-spawn" {
            std::thread::sleep(Duration::from_millis(200));
        }
        Ok(producer(&root, &mode, device, session))
    })
}
struct OwnedProcess(Child);
impl Drop for OwnedProcess {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
// Used only inside the private subreaper proof. Its fresh process group contains
// exactly our owner and fixture helper, including before the helper publishes PID.
struct OwnedProofGroup(Child, bool);
impl Drop for OwnedProofGroup {
    fn drop(&mut self) {
        if !self.1 {
            return;
        }
        let group = self.0.id() as i32;
        unsafe {
            libc::kill(-group, libc::SIGKILL);
        }
        let _ = self.0.wait();
        let mut status = 0;
        while unsafe { libc::waitpid(-group, &mut status, 0) } > 0 {}
    }
}
fn proof_process(root: &Path, mode: &str) -> OwnedProcess {
    OwnedProcess(
        Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "producer_child", "--ignored", "--test-threads=1"])
            .env("LOGILUX_PREVIEW_TEST_ROOT", root)
            .env("LOGILUX_PREVIEW_TEST_MODE", mode)
            .stdin(Stdio::null())
            .stdout(Stdio::from(
                File::create(root.join(format!("proof-{mode}-stdout.log"))).unwrap(),
            ))
            .stderr(Stdio::from(
                File::create(root.join(format!("proof-{mode}-stderr.log"))).unwrap(),
            ))
            .spawn()
            .unwrap(),
    )
}
fn connect(s: &SessionDescriptor) -> UnixStream {
    let addr = SocketAddr::from_abstract_name(s.socket_name.as_bytes()).unwrap();
    let stream = UnixStream::connect_addr(&addr).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(8)))
        .unwrap();
    stream
        .set_write_timeout(Some(Duration::from_secs(1)))
        .unwrap();
    stream
}
fn subscribe(s: &SessionDescriptor) -> UnixStream {
    let mut stream = connect(s);
    frame::write_packet(&mut stream, &PreviewPacket::Hello(s.session_id)).unwrap();
    stream
}
fn packet(stream: &mut UnixStream, s: &SessionDescriptor, sequence: &mut u64) -> PreviewPacket {
    frame::read_packet(stream, s.session_id, Direction::ToConsumer, sequence).unwrap()
}
fn idle(manager: &mut PreviewSessions, seconds: u64) {
    let deadline = Instant::now() + Duration::from_secs(seconds);
    while manager.active_count() != 0 {
        assert!(
            Instant::now() < deadline,
            "Preview ownership was not reaped"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    manager.reap();
}
fn stop(stream: &mut UnixStream, s: &SessionDescriptor, sequence: &mut u64) {
    frame::write_packet(stream, &PreviewPacket::Stop(s.session_id)).unwrap();
    loop {
        match packet(stream, s, sequence) {
            PreviewPacket::Frame(_) => {}
            PreviewPacket::Stopped(_) => break,
            p => panic!("Unexpected Stop reply: {p:?}"),
        }
    }
}

#[test]
#[ignore = "private producer entry; invoked by parent tests only"]
fn producer_child() {
    // Harness output is discarded; packets use a separately inherited socket.
    let root = PathBuf::from(std::env::var("LOGILUX_PREVIEW_TEST_ROOT").unwrap());
    let mode = std::env::var("LOGILUX_PREVIEW_TEST_MODE").unwrap();
    if mode == "startup-owned-manager" {
        let mut manager = PreviewSessions::new(root.join("startup-helper")).unwrap();
        let lease = manager
            .start(camera(root.to_str().unwrap()), Uuid::new_v4())
            .unwrap();
        fs::write(
            root.join("startup-descriptor.new"),
            serde_json::to_vec(&lease).unwrap(),
        )
        .unwrap();
        fs::rename(
            root.join("startup-descriptor.new"),
            root.join("startup-descriptor.json"),
        )
        .unwrap();
        loop {
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    if mode == "startup-crash-proof" {
        assert_eq!(unsafe { libc::prctl(libc::PR_SET_CHILD_SUBREAPER, 1) }, 0);
        let mut owner = OwnedProofGroup(
            Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "producer_child", "--ignored", "--test-threads=1"])
                .env("LOGILUX_PREVIEW_TEST_ROOT", &root)
                .env("LOGILUX_PREVIEW_TEST_MODE", "startup-owned-manager")
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::inherit())
                .process_group(0)
                .spawn()
                .unwrap(),
            true,
        );
        let deadline = Instant::now() + Duration::from_secs(5);
        while !root.join("startup-helper.pid").exists() {
            assert!(
                Instant::now() < deadline,
                "Startup helper never received Hello"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        let pid: i32 = fs::read_to_string(root.join("startup-helper.pid"))
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        loop {
            let status = fs::read_to_string(format!("/proc/{pid}/stat")).unwrap();
            if status.rsplit_once(") ").unwrap().1.starts_with('T') {
                break;
            }
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(unsafe { libc::getpgid(pid) }, owner.0.id() as i32);
        // A stopped process group can receive HUP/CONT when it becomes orphaned.
        // Exercise that independent signal path while the owner is still alive;
        // the fixture must survive it before this proof can attribute death to
        // the production pre-exec SIGKILL guard.
        assert_eq!(unsafe { libc::kill(pid, libc::SIGHUP) }, 0);
        assert_eq!(unsafe { libc::kill(pid, libc::SIGCONT) }, 0);
        loop {
            let status = fs::read_to_string(format!("/proc/{pid}/stat")).unwrap();
            let state = status.rsplit_once(") ").unwrap().1.chars().next().unwrap();
            assert_ne!(
                state, 'Z',
                "Startup fixture was killed by the competing SIGHUP"
            );
            if state == 'S' {
                break;
            }
            assert!(Instant::now() < deadline, "Startup fixture did not resume");
            std::thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(unsafe { libc::kill(pid, libc::SIGSTOP) }, 0);
        loop {
            let status = fs::read_to_string(format!("/proc/{pid}/stat")).unwrap();
            if status.rsplit_once(") ").unwrap().1.starts_with('T') {
                break;
            }
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(2));
        }
        owner.0.kill().unwrap();
        owner.0.wait().unwrap();
        let reaped = Instant::now() + Duration::from_secs(2);
        let mut status = 0;
        loop {
            let result = unsafe { libc::waitpid(pid, &mut status, libc::WNOHANG) };
            if result == pid {
                owner.1 = false; // Both processes reaped; never signal a reused group ID.
                break;
            }
            assert!(
                result == 0 && Instant::now() < reaped,
                "Startup helper not reaped: waitpid={result}, error={}, proc={:?}",
                std::io::Error::last_os_error(),
                fs::read_to_string(format!("/proc/{pid}/stat"))
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(libc::WIFSIGNALED(status));
        assert_eq!(libc::WTERMSIG(status), libc::SIGKILL);
        drop(owner);
        std::process::exit(0);
    }
    if mode == "owned-manager" {
        assert_eq!(
            unsafe { libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL) },
            0
        );
        let state = root.join("private-service");
        let service = logilux::service::Service::bind_with_camera_backend(
            &state,
            PathBuf::from("unused-audio-helper"),
            || vec![camera("a")],
            factory(&root, "normal"),
        )
        .unwrap();
        let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let _server = std::thread::spawn(move || service.run_until(stop).unwrap());
        let logilux::protocol::Response::CameraPreviewSession(descriptor) =
            logilux::client::Client::new(&state)
                .request(logilux::protocol::Request::StartCameraPreview {
                    device_id: "a".into(),
                    session_id: Uuid::new_v4(),
                    selection: Default::default(),
                })
                .unwrap()
        else {
            panic!("Expected private service lease")
        };
        fs::write(
            root.join("descriptor.new"),
            serde_json::to_vec(&descriptor).unwrap(),
        )
        .unwrap();
        fs::rename(root.join("descriptor.new"), root.join("descriptor.json")).unwrap();
        loop {
            std::thread::sleep(Duration::from_secs(1));
        }
    }
    if mode == "crash-proof" {
        assert_eq!(unsafe { libc::prctl(libc::PR_SET_CHILD_SUBREAPER, 1) }, 0);
        let mut owner = proof_process(&root, "owned-manager");
        let deadline = Instant::now() + Duration::from_secs(8);
        while !root.join("kill-manager").exists() {
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(5));
        }
        let pid: i32 = fs::read_to_string(root.join("pid-a"))
            .unwrap()
            .parse()
            .unwrap();
        // Isolate parent-death signaling from the producer's valid graceful
        // EOF path: only our known child is paused, with its OS parent checked.
        let process_status = fs::read_to_string(format!("/proc/{pid}/status")).unwrap();
        let parent = process_status
            .lines()
            .find_map(|line| line.strip_prefix("PPid:"))
            .unwrap()
            .trim()
            .parse::<u32>()
            .unwrap();
        assert_eq!(parent, owner.0.id());
        assert_eq!(unsafe { libc::kill(pid, libc::SIGSTOP) }, 0);
        let stopped = Instant::now() + Duration::from_secs(1);
        loop {
            let status = fs::read_to_string(format!("/proc/{pid}/stat")).unwrap();
            if status.rsplit_once(") ").unwrap().1.starts_with('T') {
                break;
            }
            assert!(Instant::now() < stopped, "Owned producer did not suspend");
            std::thread::sleep(Duration::from_millis(2));
        }
        owner.0.kill().unwrap();
        owner.0.wait().unwrap();
        let mut status = 0;
        loop {
            let result = unsafe { libc::waitpid(pid, &mut status, libc::WNOHANG) };
            if result == pid {
                break;
            }
            assert!(
                result == 0 && Instant::now() < deadline,
                "waitpid={result}, error={}",
                std::io::Error::last_os_error()
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(
            libc::WIFSIGNALED(status),
            "Reaped helper status {status}, events: {}",
            events(&root)
        );
        assert_eq!(libc::WTERMSIG(status), libc::SIGKILL);
        std::process::exit(0);
    }
    let device = std::env::var("LOGILUX_PREVIEW_TEST_DEVICE").unwrap();
    let session = Uuid::parse_str(&std::env::var("LOGILUX_PREVIEW_TEST_SESSION").unwrap()).unwrap();
    let fd = std::env::var("LOGILUX_PREVIEW_TEST_DATA")
        .unwrap()
        .parse()
        .unwrap();
    // SAFETY: this dedicated child owns its one inherited packet descriptor.
    let mut output = unsafe { File::from_raw_fd(fd) };
    let mut input = std::io::stdin();
    assert_eq!(
        unsafe { libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL) },
        0
    );
    assert_eq!(unsafe { libc::prctl(libc::PR_SET_DUMPABLE, 0) }, 0);
    fs::write(
        root.join(format!("pid-{device}")),
        std::process::id().to_string(),
    )
    .unwrap();
    if mode == "hung" {
        loop {
            std::thread::sleep(Duration::from_secs(1));
        }
    }
    assert_eq!(
        frame::read_packet(&mut input, session, Direction::ToProducer, &mut 0).unwrap(),
        PreviewPacket::Hello(session)
    );
    event(&root, &format!("open:{device}"));
    if mode == "crash" {
        std::process::exit(19);
    }
    if mode == "wrong-session" {
        frame::write_packet(
            &mut output,
            &PreviewPacket::Frame(RgbFrame::new(Uuid::new_v4(), 1, 1, 1, vec![1, 2, 3]).unwrap()),
        )
        .unwrap();
        std::thread::sleep(Duration::from_secs(8));
        std::process::exit(22);
    }
    if mode == "malformed" {
        output.write_all(&[0; 44]).unwrap();
        output.flush().unwrap();
        std::thread::sleep(Duration::from_secs(8));
        std::process::exit(20);
    }
    let mut sequence = 0;
    if mode != "startup-stall" {
        sequence += 1;
        let pixels = if mode == "large" {
            vec![127; 1920 * 1080 * 3]
        } else {
            vec![1, 2, 3, 4, 5, 6]
        };
        let (width, height) = if mode == "large" {
            (1920, 1080)
        } else {
            (2, 1)
        };
        frame::write_packet(
            &mut output,
            &PreviewPacket::Frame(RgbFrame::new(session, sequence, width, height, pixels).unwrap()),
        )
        .unwrap();
        output.flush().unwrap();
    }
    if mode == "startup-stall" || mode == "live-stall" {
        std::thread::sleep(Duration::from_secs(10));
        std::process::exit(21);
    }
    let control = frame::read_packet(&mut input, session, Direction::ToProducer, &mut sequence);
    event(&root, &format!("control:{control:?}"));
    event(&root, &format!("cleanup:{device}"));
    if mode == "late-exit" {
        std::thread::sleep(Duration::from_millis(250));
    }
    let _ = frame::write_packet(&mut output, &PreviewPacket::Stopped(session));
    std::process::exit(0);
}

#[test]
fn unused_leases_expire_without_spawning_and_reserve_the_camera() {
    let root = tempfile::tempdir().unwrap();
    let mut m = manager(root.path(), "normal");
    let s = m.start(camera("a"), Uuid::new_v4()).unwrap();
    assert_eq!(m.active_count(), 1);
    assert!(m.start(camera("a"), Uuid::new_v4()).is_err());
    assert!(events(root.path()).is_empty());
    idle(&mut m, 5);
    assert!(events(root.path()).is_empty());
    assert!(
        UnixStream::connect_addr(
            &SocketAddr::from_abstract_name(s.socket_name.as_bytes()).unwrap()
        )
        .is_err()
    );
}

#[test]
fn stop_before_hello_and_incomplete_handshakes_never_spawn() {
    let root = tempfile::tempdir().unwrap();
    let mut m = manager(root.path(), "normal");
    let s = m.start(camera("a"), Uuid::new_v4()).unwrap();
    let mut stream = connect(&s);
    frame::write_packet(&mut stream, &PreviewPacket::Stop(s.session_id)).unwrap();
    assert_eq!(
        packet(&mut stream, &s, &mut 0),
        PreviewPacket::Stopped(s.session_id)
    );
    idle(&mut m, 2);
    let s = m.start(camera("a"), Uuid::new_v4()).unwrap();
    let mut stream = connect(&s);
    stream.write_all(b"LP").unwrap();
    assert!(matches!(
        packet(&mut stream, &s, &mut 0),
        PreviewPacket::Error { .. }
    ));
    idle(&mut m, 2);
    assert!(events(root.path()).is_empty());
}

#[test]
fn bounded_stop_all_retains_pending_ownership_until_actual_reaping() {
    let root = tempfile::tempdir().unwrap();
    let mut m = manager(root.path(), "hung");
    let s = m.start(camera("a"), Uuid::new_v4()).unwrap();
    let _stream = subscribe(&s);
    let deadline = Instant::now() + Duration::from_secs(2);
    while !root.path().join("pid-a").exists() {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(
        m.stop_all(Duration::ZERO)
            .unwrap_err()
            .to_string()
            .contains("pending")
    );
    assert_eq!(m.active_count(), 1);
    assert!(m.start(camera("a"), Uuid::new_v4()).is_err());
    idle(&mut m, 2);
    m.start(camera("a"), Uuid::new_v4()).unwrap();
    m.stop_all(Duration::from_secs(1)).unwrap();
}
#[test]
fn bad_handshakes_open_nothing_and_a_valid_subscriber_can_retry() {
    let root = tempfile::tempdir().unwrap();
    let mut m = manager(root.path(), "normal");
    let s = m.start(camera("a"), Uuid::new_v4()).unwrap();
    for bad in [
        PreviewPacket::Hello(Uuid::new_v4()),
        PreviewPacket::Stopped(s.session_id),
    ] {
        let mut stream = connect(&s);
        frame::write_packet(&mut stream, &bad).unwrap();
        assert!(matches!(
            packet(&mut stream, &s, &mut 0),
            PreviewPacket::Error { .. }
        ));
    }
    assert!(events(root.path()).is_empty());
    let mut stream = subscribe(&s);
    let mut seq = 0;
    assert!(matches!(
        packet(&mut stream, &s, &mut seq),
        PreviewPacket::Frame(_)
    ));
    stop(&mut stream, &s, &mut seq);
    idle(&mut m, 2);
}
#[test]
fn session_limits_identity_and_two_camera_ownership_are_independent() {
    let root = tempfile::tempdir().unwrap();
    let mut m = manager(root.path(), "normal");
    assert!(m.start(camera("a"), Uuid::nil()).is_err());
    let mut wrong = camera("mouse");
    wrong.kind = "MOUSE".into();
    assert!(m.start(wrong, Uuid::new_v4()).is_err());
    let a = m.start(camera("a"), Uuid::new_v4()).unwrap();
    assert!(m.start(camera("b"), a.session_id).is_err());
    let b = m.start(camera("b"), Uuid::new_v4()).unwrap();
    m.start(camera("c"), Uuid::new_v4()).unwrap();
    m.start(camera("d"), Uuid::new_v4()).unwrap();
    assert!(m.start(camera("e"), Uuid::new_v4()).is_err());
    let mut one = subscribe(&a);
    let mut two = subscribe(&b);
    let mut seq_a = 0;
    let mut seq_b = 0;
    assert!(matches!(
        packet(&mut one, &a, &mut seq_a),
        PreviewPacket::Frame(_)
    ));
    assert!(matches!(
        packet(&mut two, &b, &mut seq_b),
        PreviewPacket::Frame(_)
    ));
    stop(&mut one, &a, &mut seq_a);
    assert!(!events(root.path()).contains("cleanup:b"));
    stop(&mut two, &b, &mut seq_b);
    m.stop_all(Duration::from_secs(1)).unwrap();
    assert_eq!(m.active_count(), 0);
}
#[test]
fn stop_is_acknowledged_only_after_the_producer_exits() {
    let root = tempfile::tempdir().unwrap();
    let mut m = manager(root.path(), "late-exit");
    let s = m.start(camera("a"), Uuid::new_v4()).unwrap();
    let mut stream = subscribe(&s);
    let mut sequence = 0;
    let PreviewPacket::Frame(f) = packet(&mut stream, &s, &mut sequence) else {
        panic!("Expected generated frame")
    };
    assert_eq!(f.rgb, [1, 2, 3, 4, 5, 6]);
    let now = Instant::now();
    stop(&mut stream, &s, &mut sequence);
    assert!(now.elapsed() >= Duration::from_millis(200));
    idle(&mut m, 2);
    assert!(events(root.path()).contains("cleanup:a"));
    let pid: i32 = fs::read_to_string(root.path().join("pid-a"))
        .unwrap()
        .parse()
        .unwrap();
    assert_eq!(unsafe { libc::kill(pid, 0) }, -1);
    assert_eq!(
        std::io::Error::last_os_error().raw_os_error(),
        Some(libc::ESRCH)
    );
}
#[test]
fn hung_producers_are_killed_and_reaped_on_stop_or_peer_loss() {
    for stop_requested in [false, true] {
        let root = tempfile::tempdir().unwrap();
        let mut m = manager(root.path(), "hung");
        let s = m.start(camera("a"), Uuid::new_v4()).unwrap();
        let mut stream = subscribe(&s);
        let end = Instant::now() + Duration::from_secs(2);
        while !root.path().join("pid-a").exists() {
            assert!(Instant::now() < end);
            std::thread::sleep(Duration::from_millis(5));
        }
        let now = Instant::now();
        if stop_requested {
            stop(&mut stream, &s, &mut 0);
        } else {
            drop(stream);
        }
        idle(&mut m, 2);
        assert!(now.elapsed() < Duration::from_secs(2));
    }
}

#[test]
fn stop_while_the_producer_is_starting_opens_no_capture() {
    let root = tempfile::tempdir().unwrap();
    let mut m = manager(root.path(), "delayed-spawn");
    let s = m.start(camera("a"), Uuid::new_v4()).unwrap();
    let mut stream = subscribe(&s);
    let deadline = Instant::now() + Duration::from_secs(2);
    while !events(root.path()).contains("spawn:a") {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(2));
    }
    stop(&mut stream, &s, &mut 0);
    idle(&mut m, 2);
    assert!(!events(root.path()).contains("open:"));
}
#[test]
fn producer_crash_malformed_packets_and_stalls_release_ownership() {
    for mode in [
        "crash",
        "malformed",
        "wrong-session",
        "startup-stall",
        "live-stall",
    ] {
        let root = tempfile::tempdir().unwrap();
        let mut m = manager(root.path(), mode);
        let s = m.start(camera("a"), Uuid::new_v4()).unwrap();
        let mut stream = subscribe(&s);
        let mut seq = 0;
        if mode == "live-stall" {
            assert!(matches!(
                packet(&mut stream, &s, &mut seq),
                PreviewPacket::Frame(_)
            ));
        }
        assert!(
            matches!(
                packet(&mut stream, &s, &mut seq),
                PreviewPacket::Error { .. }
            ),
            "{mode}"
        );
        idle(&mut m, 2);
    }
}
#[test]
fn nonreading_subscribers_and_manager_drop_reap_owned_children() {
    for mode in ["large", "normal"] {
        let root = tempfile::tempdir().unwrap();
        let mut m = manager(root.path(), mode);
        let s = m.start(camera("a"), Uuid::new_v4()).unwrap();
        let mut stream = subscribe(&s);
        if mode == "large" {
            idle(&mut m, 3);
            let mut bytes = Vec::new();
            stream.read_to_end(&mut bytes).unwrap();
            assert!(!bytes.is_empty());
        } else {
            assert!(matches!(
                packet(&mut stream, &s, &mut 0),
                PreviewPacket::Frame(_)
            ));
            let now = Instant::now();
            drop(m);
            assert!(now.elapsed() < Duration::from_secs(2));
            assert!(events(root.path()).contains("cleanup:a"));
        }
    }
}

#[test]
fn service_owner_crash_kills_its_helper_and_owned_subreaper_collects_it() {
    let root = tempfile::tempdir().unwrap();
    let mut proof = proof_process(root.path(), "crash-proof");
    let deadline = Instant::now() + Duration::from_secs(3);
    while !root.path().join("descriptor.json").exists() {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(5));
    }
    let s: SessionDescriptor =
        serde_json::from_slice(&fs::read(root.path().join("descriptor.json")).unwrap()).unwrap();
    let mut stream = subscribe(&s);
    assert!(matches!(
        packet(&mut stream, &s, &mut 0),
        PreviewPacket::Frame(_)
    ));
    fs::write(root.path().join("kill-manager"), "yes").unwrap();
    loop {
        if let Some(status) = proof.0.try_wait().unwrap() {
            assert!(
                status.success(),
                "Proof status {status}; supervisor: {}; service: {}; events: {}",
                fs::read_to_string(root.path().join("proof-crash-proof-stderr.log"))
                    .unwrap_or_default(),
                fs::read_to_string(root.path().join("proof-owned-manager-stderr.log"))
                    .unwrap_or_default(),
                events(root.path())
            );
            break;
        }
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn native_helper_owner_death_before_helper_guard_kills_and_reaps_it() {
    let root = tempfile::tempdir().unwrap();
    let helper = root.path().join("startup-helper");
    assert!(
        Command::new("cc")
            .args(["-O2", "-Wall", "-Werror"])
            .arg(
                Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("tests/fixtures/camera_before_parent_guard.c")
            )
            .arg("-o")
            .arg(&helper)
            .status()
            .unwrap()
            .success()
    );
    let mut proof = proof_process(root.path(), "startup-crash-proof");
    let deadline = Instant::now() + Duration::from_secs(8);
    while !root.path().join("startup-descriptor.json").exists() {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(5));
    }
    let descriptor: SessionDescriptor =
        serde_json::from_slice(&fs::read(root.path().join("startup-descriptor.json")).unwrap())
            .unwrap();
    let _subscriber = subscribe(&descriptor);
    loop {
        if let Some(status) = proof.0.try_wait().unwrap() {
            assert!(
                status.success(),
                "Startup proof {status}; stdout: {}; stderr: {}",
                fs::read_to_string(root.path().join("proof-startup-crash-proof-stdout.log"))
                    .unwrap_or_default(),
                fs::read_to_string(root.path().join("proof-startup-crash-proof-stderr.log"))
                    .unwrap_or_default()
            );
            break;
        }
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn native_factory_keeps_the_selected_executable_after_path_replacement() {
    use std::os::unix::fs::PermissionsExt;
    let root = tempfile::tempdir().unwrap();
    let app = root.path().join("logilux");
    // Other tests fork children concurrently. Keep the writable executable
    // descriptor in a separate process until the copy is complete.
    assert!(
        Command::new("cp")
            .args(["--", env!("CARGO_BIN_EXE_logilux")])
            .arg(&app)
            .status()
            .unwrap()
            .success()
    );
    let mut m = PreviewSessions::new(&app).unwrap();
    fs::rename(&app, root.path().join("original-logilux")).unwrap();
    fs::write(&app, "#!/bin/sh\nexit 29\n").unwrap();
    fs::set_permissions(&app, fs::Permissions::from_mode(0o755)).unwrap();
    let s = m
        .start(
            camera("generated-camera-never-a-physical-id"),
            Uuid::new_v4(),
        )
        .unwrap();
    let mut stream = subscribe(&s);
    let PreviewPacket::Error { message, .. } = packet(&mut stream, &s, &mut 0) else {
        panic!("Expected missing-camera error from the pinned app")
    };
    assert!(
        message.contains("Selected camera is no longer connected"),
        "Executed replacement instead of selected app: {message}"
    );
    idle(&mut m, 2);
}
