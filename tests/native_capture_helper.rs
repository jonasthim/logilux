//! Native capture acceptance uses only the owned private generated-tone graph.
use logilux::capture::SourceTarget;
use std::{
    fs,
    io::Read,
    os::fd::AsRawFd,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};
struct Children(Vec<Child>);
impl Drop for Children {
    fn drop(&mut self) {
        for child in &mut self.0 {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}
fn pactl(args: &[&str]) -> Vec<u8> {
    let r = Command::new("pactl").args(args).output().unwrap();
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    r.stdout
}
fn nonblocking(pipe: &impl AsRawFd) {
    let fd = pipe.as_raw_fd();
    let flags = unsafe { libc::fcntl(fd, libc::F_GETFL) };
    assert!(flags >= 0);
    assert_eq!(
        unsafe { libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK) },
        0
    );
}
fn private_root() -> tempfile::TempDir {
    assert_eq!(std::env::var("LOGILUX_PRIVATE_AUDIO").as_deref(), Ok("1"));
    let runtime = std::env::var("XDG_RUNTIME_DIR").unwrap();
    assert!(runtime.starts_with("/tmp/logilux-audio-qa-"));
    tempfile::tempdir_in(runtime).unwrap()
}
struct Module(Option<String>);
impl Drop for Module {
    fn drop(&mut self) {
        if let Some(id) = self.0.take() {
            pactl(&["unload-module", &id]);
        }
    }
}
struct Feed {
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    worker: Option<std::thread::JoinHandle<()>>,
}
impl Drop for Feed {
    fn drop(&mut self) {
        self.stop.store(true, std::sync::atomic::Ordering::Release);
        if let Some(w) = self.worker.take() {
            w.join().unwrap();
        }
    }
}
fn pipe_source(root: &std::path::Path, stereo: bool) -> (Module, Feed) {
    pipe_source_layout(root, stereo, false)
}
fn pipe_source_layout(root: &std::path::Path, stereo: bool, auxiliary: bool) -> (Module, Feed) {
    use std::{io::Write, os::unix::fs::OpenOptionsExt};
    let path = root.join("input.fifo");
    let c = std::ffi::CString::new(path.to_str().unwrap()).unwrap();
    assert_eq!(unsafe { libc::mkfifo(c.as_ptr(), 0o600) }, 0);
    let mut file = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .custom_flags(libc::O_NONBLOCK)
        .open(&path)
        .unwrap();
    let id = String::from_utf8(pactl(&[
        "load-module",
        "module-pipe-source",
        &format!("file={}", path.display()),
        "source_name=logilux_qa_capture_source",
        "format=float32le",
        "rate=48000",
        if stereo { "channels=2" } else { "channels=1" },
        match (stereo, auxiliary) {
            (false, false) => "channel_map=mono",
            (true, false) => "channel_map=front-left,front-right",
            (false, true) => "channel_map=aux0",
            (true, true) => "channel_map=aux0,aux1",
        },
    ]))
    .unwrap();
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let flag = stop.clone();
    let worker = std::thread::spawn(move || {
        let mut index = 0u64;
        let started = Instant::now();
        while !flag.load(std::sync::atomic::Ordering::Acquire) {
            let bytes: Vec<u8> = (index..index + 256)
                .flat_map(|i| {
                    let a = (0.1 * (std::f64::consts::TAU * 500. * i as f64 / 48000.).sin()) as f32;
                    if stereo {
                        [
                            a,
                            (0.04 * (std::f64::consts::TAU * 2000. * i as f64 / 48000.).sin())
                                as f32,
                        ]
                        .into_iter()
                        .flat_map(f32::to_le_bytes)
                        .collect::<Vec<_>>()
                    } else {
                        a.to_le_bytes().to_vec()
                    }
                })
                .collect();
            let mut offset = 0;
            while offset < bytes.len() && !flag.load(std::sync::atomic::Ordering::Acquire) {
                match file.write(&bytes[offset..]) {
                    Ok(n) => offset += n,
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(1))
                    }
                    Err(e) => panic!("{e}"),
                }
            }
            index += 256;
            // A source has a sample clock. An unpaced writer overruns the
            // pipe-tunnel ring and repeatedly resynchronizes instead of
            // representing a real-time microphone's continuous tone.
            let due = started + Duration::from_secs_f64(index as f64 / 48000.);
            while Instant::now() < due && !flag.load(std::sync::atomic::Ordering::Acquire) {
                std::thread::sleep(
                    Duration::from_millis(1).min(due.saturating_duration_since(Instant::now())),
                );
            }
        }
    });
    (
        Module(Some(id.trim().into())),
        Feed {
            stop,
            worker: Some(worker),
        },
    )
}
fn start_capture(
    target: &SourceTarget,
    errors: &std::path::Path,
) -> (Children, std::process::ChildStdout) {
    let child = Command::new(env!("CARGO_BIN_EXE_logilux-audio"))
        .args([
            "capture",
            &serde_json::json!({"target":target,"name":"logilux_qa_capture_owned"}).to_string(),
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::from(fs::File::create(errors).unwrap()))
        .spawn()
        .unwrap();
    let mut children = Children(vec![child]);
    let mut reader = children.0[0].stdout.take().unwrap();
    nonblocking(&reader);
    let expected = logilux::playback::HELPER_READY.as_bytes();
    let mut token = vec![0; expected.len()];
    let mut have = 0;
    let end = Instant::now() + Duration::from_secs(5);
    while have < token.len() {
        match reader.read(&mut token[have..]) {
            Ok(n) => have += n,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
            Err(e) => panic!("{e}"),
        };
        assert!(
            children.0[0].try_wait().unwrap().is_none(),
            "helper exited: {}",
            fs::read_to_string(errors).unwrap()
        );
        assert!(
            Instant::now() < end,
            "helper never ready: {}",
            fs::read_to_string(errors).unwrap()
        );
        std::thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(token, expected);
    let dump = Command::new("pw-dump").output().unwrap();
    assert!(dump.status.success());
    let plan = logilux::capture::CapturePlan::from_dump(
        &dump.stdout,
        target,
        "logilux_qa_capture_owned",
        children.0[0].id(),
    )
    .unwrap();
    assert!(plan.ready_from_dump(&dump.stdout).unwrap().is_some());
    (children, reader)
}
fn read_pcm(reader: &mut impl Read, pcm: &mut Vec<u8>) {
    let mut block = [0; 8192];
    match reader.read(&mut block) {
        Ok(n) => pcm.extend_from_slice(&block[..n]),
        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
        Err(e) => panic!("{e}"),
    };
    assert!(pcm.len() < 1024 * 1024);
}
fn amplitude(pcm: &[u8], hz: f64) -> f64 {
    let frames = pcm.as_chunks::<4>().0;
    if frames.len() < 12000 {
        return 0.;
    }
    let steady = &frames[frames.len() - 12000..];
    let (mut re, mut im) = (0f64, 0f64);
    for (i, w) in steady.iter().enumerate() {
        let v = f32::from_le_bytes(*w);
        assert!(v.is_finite());
        let a = std::f64::consts::TAU * hz * i as f64 / 48000.;
        re += f64::from(v) * a.cos();
        im += f64::from(v) * a.sin();
    }
    2. * re.hypot(im) / steady.len() as f64
}
#[test]
#[ignore = "requires tests/private_audio.py; no physical capture"]
fn capture_monitor_receives_normalized_stereo_as_raw_mono() {
    assert_eq!(std::env::var("LOGILUX_PRIVATE_AUDIO").as_deref(), Ok("1"));
    let runtime = std::env::var("XDG_RUNTIME_DIR").unwrap();
    assert!(runtime.starts_with("/tmp/logilux-audio-qa-"));
    let root = tempfile::tempdir_in(runtime).unwrap();
    let target = SourceTarget::from_pactl(
        &pactl(&["--format=json", "list", "sources"]),
        "logilux_qa_baseline.monitor",
    )
    .unwrap();
    let errors = root.path().join("helper-errors");
    let child = Command::new(env!("CARGO_BIN_EXE_logilux-audio"))
        .args([
            "capture",
            &serde_json::json!({"target":target,"name":"logilux_qa_capture_owned"}).to_string(),
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::from(fs::File::create(&errors).unwrap()))
        .spawn()
        .unwrap();
    let mut children = Children(vec![child]);
    let mut reader = children.0[0].stdout.take().unwrap();
    nonblocking(&reader);
    let expected = logilux::playback::HELPER_READY.as_bytes();
    let mut token = vec![0; expected.len()];
    let mut have = 0;
    let end = Instant::now() + Duration::from_secs(5);
    while have < token.len() {
        match reader.read(&mut token[have..]) {
            Ok(n) => have += n,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
            Err(e) => panic!("{e}"),
        };
        assert!(
            children.0[0].try_wait().unwrap().is_none(),
            "helper exited: {}",
            fs::read_to_string(&errors).unwrap()
        );
        assert!(
            Instant::now() < end,
            "helper never ready: {}",
            fs::read_to_string(&errors).unwrap()
        );
        std::thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(token, expected);
    let tone = root.path().join("tone.f32");
    let pcm: Vec<u8> = (0..48000 * 4)
        .flat_map(|i| {
            [500f32, 2000.].into_iter().flat_map(move |hz| {
                (0.08 * (std::f32::consts::TAU * hz * i as f32 / 48000.).sin()).to_le_bytes()
            })
        })
        .collect();
    fs::write(&tone, pcm).unwrap();
    let producer = Command::new("pacat")
        .args([
            "--playback",
            "--raw",
            "--format=float32le",
            "--rate=48000",
            "--channels=2",
            "--device=logilux_qa_baseline",
        ])
        .arg(&tone)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    children.0.push(producer);
    let mut pcm = Vec::new();
    let end = Instant::now() + Duration::from_secs(3);
    let mut last = (0., 0.);
    loop {
        let mut b = [0; 8192];
        match reader.read(&mut b) {
            Ok(n) => pcm.extend_from_slice(&b[..n]),
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
            Err(e) => panic!("{e}"),
        };
        assert!(pcm.len() < 1024 * 1024);
        if pcm.len() >= 48000 * 4 {
            let frames = pcm.as_chunks::<4>().0;
            let steady = &frames[frames.len() - 12000..];
            let magnitude = |hz: f64| {
                let (mut re, mut im) = (0., 0.);
                for (i, w) in steady.iter().enumerate() {
                    let v = f32::from_le_bytes(*w);
                    assert!(v.is_finite());
                    let a = std::f64::consts::TAU * hz * i as f64 / 48000.;
                    re += f64::from(v) * a.cos();
                    im += f64::from(v) * a.sin();
                }
                2. * re.hypot(im) / steady.len() as f64
            };
            last = (magnitude(500.), magnitude(2000.));
            if (last.0 - 0.04).abs() < 0.005 && (last.1 - 0.04).abs() < 0.005 {
                println!("Native capture mono amplitudes {last:?}");
                break;
            }
        }
        assert!(
            children.0[0].try_wait().unwrap().is_none(),
            "helper failed: {}",
            fs::read_to_string(&errors).unwrap()
        );
        assert!(
            Instant::now() < end,
            "capture PCM {last:?}: {}",
            fs::read_to_string(&errors).unwrap()
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
#[ignore = "requires tests/private_audio.py; generated mono/stereo sources only"]
fn capture_sources_keep_channel_mapping_and_stop_on_source_replacement() {
    capture_source_layouts(false);
}
#[test]
#[ignore = "requires tests/private_audio.py; generated auxiliary mono/stereo only"]
fn auxiliary_capture_keeps_pcm_and_stops_on_source_replacement() {
    capture_source_layouts(true);
}
fn capture_source_layouts(auxiliary: bool) {
    for stereo in [false, true] {
        let root = private_root();
        let (mut module, _feed) = pipe_source_layout(root.path(), stereo, auxiliary);
        let target = SourceTarget::from_pactl(
            &pactl(&["--format=json", "list", "sources"]),
            "logilux_qa_capture_source",
        )
        .unwrap();
        let errors = root.path().join("helper-errors");
        let (mut children, mut reader) = start_capture(&target, &errors);
        let recorder = Command::new("parec")
            .args([
                "--raw",
                "--format=float32le",
                "--rate=48000",
                "--channels=1",
                "--property=node.dont-fallback=true",
                "--property=node.dont-reconnect=true",
                "--device=logilux_qa_capture_source",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        children.0.push(recorder);
        let mut pcm = Vec::new();
        let end = Instant::now() + Duration::from_secs(3);
        let (left, right) = loop {
            read_pcm(&mut reader, &mut pcm);
            let a = amplitude(&pcm, 500.);
            let b = amplitude(&pcm, 2000.);
            if pcm.len() >= 48000 * 4
                && (a - if stereo { 0.05 } else { 0.1 }).abs() < 0.005
                && (b - if stereo { 0.02 } else { 0. }).abs() < 0.005
            {
                break (a, b);
            }
            assert!(
                children.0[0].try_wait().unwrap().is_none(),
                "{}",
                fs::read_to_string(&errors).unwrap()
            );
            if Instant::now() >= end {
                if let Ok(path) = std::env::var("LOGILUX_QA_CAPTURE_OUTPUT") {
                    fs::write(path, &pcm).unwrap();
                }
                println!(
                    "Last samples {:?}",
                    pcm.as_chunks::<4>()
                        .0
                        .iter()
                        .rev()
                        .take(24)
                        .map(|w| f32::from_le_bytes(*w))
                        .collect::<Vec<_>>()
                );
            }
            assert!(
                Instant::now() < end,
                "mono capture tones {a}/{b}, bytes={}, max={}: {}",
                pcm.len(),
                pcm.as_chunks::<4>()
                    .0
                    .iter()
                    .map(|w| f32::from_le_bytes(*w).abs())
                    .fold(0f32, f32::max),
                fs::read_to_string(&errors).unwrap()
            );
            std::thread::sleep(Duration::from_millis(5));
        };
        assert!(
            children.0[1].try_wait().unwrap().is_none(),
            "shared source recorder ended"
        );
        println!("Native source stereo={stereo} mono L500={left:.5} R2000={right:.5}");
        pactl(&["unload-module", &module.0.take().unwrap()]);
        let replacement = String::from_utf8(pactl(&[
            "load-module",
            "module-pipe-source",
            &format!("file={}", root.path().join("input.fifo").display()),
            "source_name=logilux_qa_capture_source",
            "format=float32le",
            "rate=48000",
            if stereo { "channels=2" } else { "channels=1" },
            if stereo {
                "channel_map=front-left,front-right"
            } else {
                "channel_map=mono"
            },
        ]))
        .unwrap();
        module.0 = Some(replacement.trim().into());
        let end = Instant::now() + Duration::from_secs(1);
        loop {
            let mut discarded = Vec::new();
            read_pcm(&mut reader, &mut discarded);
            if let Some(code) = children.0[0].try_wait().unwrap() {
                assert_eq!(code.code(), Some(1));
                break;
            }
            assert!(Instant::now() < end, "capture survived replacement");
            std::thread::sleep(Duration::from_millis(2));
        }
        assert!(
            !fs::read_to_string(&errors)
                .unwrap()
                .contains("not accepting"),
            "backpressure masked source loss"
        );
    }
}
#[test]
#[ignore = "requires tests/private_audio.py; owned pipe backpressure only"]
fn capture_backpressure_is_bounded_and_does_not_leave_a_live_stream() {
    let root = private_root();
    let (_module, _feed) = pipe_source(root.path(), false);
    let target = SourceTarget::from_pactl(
        &pactl(&["--format=json", "list", "sources"]),
        "logilux_qa_capture_source",
    )
    .unwrap();
    let errors = root.path().join("helper-errors");
    let (mut children, _reader) = start_capture(&target, &errors);
    let end = Instant::now() + Duration::from_secs(2);
    loop {
        if let Some(code) = children.0[0].try_wait().unwrap() {
            assert_eq!(code.code(), Some(1));
            break;
        }
        assert!(Instant::now() < end, "capture output remained unbounded");
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(
        fs::read_to_string(&errors)
            .unwrap()
            .contains("not accepting")
    );
    let dump = Command::new("pw-dump").output().unwrap();
    assert!(dump.status.success());
    let rows: serde_json::Value = serde_json::from_slice(&dump.stdout).unwrap();
    assert!(
        !rows
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["info"]["props"]["node.name"] == "logilux_qa_capture_owned")
    );
}

#[test]
#[ignore = "requires tests/private_audio.py; nonexistent synthetic source only"]
fn missing_capture_source_never_emits_readiness_or_pcm() {
    let root = private_root();
    let errors = root.path().join("helper-errors");
    let child=Command::new(env!("CARGO_BIN_EXE_logilux-audio")).args(["capture",&serde_json::json!({"target":{"source":"logilux_qa_missing_capture","node":"logilux_qa_missing_capture","serial":9999999,"monitor":false,"layout":"Mono"},"name":"logilux_qa_capture_missing"}).to_string()]).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::from(fs::File::create(errors).unwrap())).spawn().unwrap();
    let mut children = Children(vec![child]);
    let mut reader = children.0[0].stdout.take().unwrap();
    nonblocking(&reader);
    let mut bytes = Vec::new();
    let end = Instant::now() + Duration::from_secs(5);
    loop {
        read_pcm(&mut reader, &mut bytes);
        assert!(bytes.is_empty(), "missing source emitted data");
        if let Some(code) = children.0[0].try_wait().unwrap() {
            assert_eq!(code.code(), Some(1));
            break;
        }
        assert!(
            Instant::now() < end,
            "missing capture source did not time out"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}
