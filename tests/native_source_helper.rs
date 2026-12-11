//! A generated signal in the private graph, never a physical microphone.
//! Removing always-process or changing source ownership must fail these checks.
use std::{
    fs,
    io::{Read, Write},
    os::fd::AsRawFd,
    process::{Child, Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};
struct Owned(Child);
impl Drop for Owned {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
fn nonblocking(fd: &impl AsRawFd) {
    let fd = fd.as_raw_fd();
    let flags = unsafe { libc::fcntl(fd, libc::F_GETFL) };
    assert!(flags >= 0);
    assert_eq!(
        unsafe { libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK) },
        0
    );
}
fn graph() -> Vec<serde_json::Value> {
    let dump = Command::new("pw-dump").output().unwrap();
    assert!(dump.status.success());
    let rows: Vec<serde_json::Value> = serde_json::from_slice(&dump.stdout).unwrap();
    assert!(
        !rows
            .iter()
            .any(|r| r["type"] == "PipeWire:Interface:Device")
    );
    rows
}
fn private_root() -> tempfile::TempDir {
    assert_eq!(std::env::var("LOGILUX_PRIVATE_AUDIO").as_deref(), Ok("1"));
    let runtime = std::env::var("XDG_RUNTIME_DIR").unwrap();
    assert!(runtime.starts_with("/tmp/logilux-audio-qa-"));
    graph();
    tempfile::tempdir_in(runtime).unwrap()
}
fn start(name: &str, errors: &std::path::Path) -> Owned {
    let mut child = Owned(
        Command::new(env!("CARGO_BIN_EXE_logilux-audio"))
            .args(["source", &serde_json::json!({"name":name}).to_string()])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::from(fs::File::create(errors).unwrap()))
            .spawn()
            .unwrap(),
    );
    let mut reader = child.0.stdout.take().unwrap();
    nonblocking(&reader);
    let mut token = vec![0; logilux::playback::HELPER_READY.len()];
    let mut have = 0;
    let end = Instant::now() + Duration::from_secs(5);
    let mut snapshot = false;
    while have < token.len() {
        match reader.read(&mut token[have..]) {
            Ok(n) => have += n,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
            Err(e) => panic!("{e}"),
        }
        if !snapshot && end.saturating_duration_since(Instant::now()) < Duration::from_secs(3) {
            let rows = graph();
            let own = rows.iter().find(|r| {
                r["type"] == "PipeWire:Interface:Node" && r["info"]["props"]["node.name"] == name
            });
            eprintln!("pending source: {}", serde_json::to_string(&own).unwrap());
            snapshot = true;
        }
        assert!(
            child.0.try_wait().unwrap().is_none(),
            "source exited: {}",
            fs::read_to_string(errors).unwrap()
        );
        assert!(
            Instant::now() < end,
            "source never ready: {}",
            fs::read_to_string(errors).unwrap()
        );
        std::thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(token, logilux::playback::HELPER_READY.as_bytes());
    child
}
struct Feed {
    stop: Arc<AtomicBool>,
    frames: Arc<AtomicU64>,
    worker: Option<std::thread::JoinHandle<()>>,
}
impl Feed {
    fn new(mut pipe: std::process::ChildStdin) -> Self {
        nonblocking(&pipe);
        let stop = Arc::new(AtomicBool::new(false));
        let frames = Arc::new(AtomicU64::new(0));
        let (flag, count) = (stop.clone(), frames.clone());
        let worker = std::thread::spawn(move || {
            let started = Instant::now();
            let mut index = 0u64;
            while !flag.load(Ordering::Acquire) {
                let bytes: Vec<_> = (index..index + 256)
                    .flat_map(|i| {
                        (0.12 * (std::f64::consts::TAU * 750. * i as f64 / 48000.).sin() as f32)
                            .to_le_bytes()
                    })
                    .collect();
                let mut offset = 0;
                while offset < bytes.len() && !flag.load(Ordering::Acquire) {
                    match pipe.write(&bytes[offset..]) {
                        Ok(n) => offset += n,
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                            std::thread::sleep(Duration::from_millis(1))
                        }
                        Err(_) => return,
                    }
                }
                index += 256;
                count.store(index, Ordering::Release);
                let due = started + Duration::from_secs_f64(index as f64 / 48000.);
                while Instant::now() < due && !flag.load(Ordering::Acquire) {
                    std::thread::sleep(Duration::from_millis(1));
                }
            }
        });
        Self {
            stop,
            frames,
            worker: Some(worker),
        }
    }
}
impl Drop for Feed {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        self.worker.take().unwrap().join().unwrap();
    }
}
fn wait_frames(feed: &Feed, child: &mut Owned, frames: u64, errors: &std::path::Path) {
    let end = Instant::now() + Duration::from_secs(4);
    while feed.frames.load(Ordering::Acquire) < frames {
        assert!(
            child.0.try_wait().unwrap().is_none(),
            "source failed: {}",
            fs::read_to_string(errors).unwrap()
        );
        assert!(
            Instant::now() < end,
            "source stopped accepting PCM at {} frames",
            feed.frames.load(Ordering::Acquire)
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}
fn record(name: &str, root: &std::path::Path) {
    let mut recorder = Owned(
        Command::new("parec")
            .args([
                "--raw",
                "--format=float32le",
                "--rate=48000",
                "--channels=1",
                "--channel-map=mono",
                "--no-remix",
                "--no-remap",
                "--device",
                name,
            ])
            .stdout(Stdio::piped())
            .stderr(Stdio::from(
                fs::File::create(root.join("recorder-errors")).unwrap(),
            ))
            .spawn()
            .unwrap(),
    );
    let mut reader = recorder.0.stdout.take().unwrap();
    nonblocking(&reader);
    let end = Instant::now() + Duration::from_secs(3);
    let mut pcm = Vec::new();
    while pcm.len() < 48000 * 4 {
        let mut block = [0; 8192];
        match reader.read(&mut block) {
            Ok(n) => pcm.extend_from_slice(&block[..n]),
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
            Err(e) => panic!("{e}"),
        }
        assert!(
            recorder.0.try_wait().unwrap().is_none(),
            "recorder exited: {}",
            fs::read_to_string(root.join("recorder-errors")).unwrap()
        );
        assert!(
            Instant::now() < end,
            "recorder stalled at {} bytes",
            pcm.len()
        );
        std::thread::sleep(Duration::from_millis(2));
    }
    let frames = pcm.as_chunks::<4>().0;
    let steady = &frames[frames.len() - 12000..];
    let (mut re, mut im) = (0., 0.);
    let (mut quiet_frames, mut longest_gap) = (0, 0);
    for (i, &word) in steady.iter().enumerate() {
        let sample = f32::from_le_bytes(word);
        assert!(sample.is_finite());
        quiet_frames = if sample.abs() < 1e-8 {
            quiet_frames + 1
        } else {
            0
        };
        longest_gap = longest_gap.max(quiet_frames);
        let phase = std::f64::consts::TAU * 750. * i as f64 / 48000.;
        re += f64::from(sample) * phase.cos();
        im += f64::from(sample) * phase.sin();
    }
    let amplitude = 2. * re.hypot(im) / steady.len() as f64;
    eprintln!(
        "native source 750 Hz amplitude={amplitude:.5}, recorded {} bytes",
        pcm.len()
    );
    assert!((amplitude - 0.12).abs() < 0.005, "{amplitude}");
    // A real PCM dropout can pass the average level check. A 750 Hz sine
    // crosses zero at individual samples and never stays there for 32 frames.
    assert!(
        longest_gap < 32,
        "steady PCM contains {longest_gap} quiet frames"
    );
}

#[test]
#[ignore = "requires tests/private_audio.py; generated PCM only"]
fn source_drains_without_recorders_and_survives_attach_detach() {
    let root = private_root();
    let name = format!("logilux_microphone_{}", uuid::Uuid::new_v4().simple());
    let errors = root.path().join("source-errors");
    let mut source = start(&name, &errors);
    let own = graph()
        .into_iter()
        .find(|r| r["type"] == "PipeWire:Interface:Node" && r["info"]["props"]["node.name"] == name)
        .unwrap();
    assert_eq!(own["info"]["props"]["media.class"], "Audio/Source");
    assert_eq!(
        own["info"]["props"]["node.description"],
        "Logilux Microphone"
    );
    let feed = Feed::new(source.0.stdin.take().unwrap());
    wait_frames(&feed, &mut source, 96000, &errors);
    record(&name, root.path());
    let next = feed.frames.load(Ordering::Acquire) + 96000;
    wait_frames(&feed, &mut source, next, &errors);
    record(&name, root.path());
    let after = graph()
        .into_iter()
        .find(|r| r["type"] == "PipeWire:Interface:Node" && r["info"]["props"]["node.name"] == name)
        .unwrap();
    assert_eq!(own["id"], after["id"]);
    assert_eq!(
        own["info"]["props"]["object.serial"],
        after["info"]["props"]["object.serial"]
    );
    drop(source);
    drop(feed);
    let end = Instant::now() + Duration::from_secs(1);
    while graph()
        .iter()
        .any(|r| r["type"] == "PipeWire:Interface:Node" && r["info"]["props"]["node.name"] == name)
    {
        assert!(Instant::now() < end, "source survived helper death");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
#[ignore = "requires tests/private_audio.py; generated PCM only"]
fn idle_source_eof_is_bounded_and_bad_samples_fail_closed() {
    let root = private_root();
    for (label, pcm, valid) in [
        ("complete", vec![0, 0, 0, 0, 0, 0, 0x80, 0x3f], true),
        ("partial", vec![0, 0, 0], false),
        ("nonfinite", f32::NAN.to_le_bytes().to_vec(), false),
    ] {
        let name = format!("logilux_microphone_{}", uuid::Uuid::new_v4().simple());
        let errors = root.path().join(label);
        let mut source = start(&name, &errors);
        let mut input = source.0.stdin.take().unwrap();
        input.write_all(&pcm).unwrap();
        drop(input);
        let end = Instant::now() + Duration::from_secs(2);
        let status = loop {
            if let Some(status) = source.0.try_wait().unwrap() {
                break status;
            }
            assert!(
                Instant::now() < end,
                "{label} EOF stalled: {}",
                fs::read_to_string(&errors).unwrap()
            );
            std::thread::sleep(Duration::from_millis(5));
        };
        assert_eq!(
            status.success(),
            valid,
            "{label}: {}",
            fs::read_to_string(&errors).unwrap()
        );
        let end = Instant::now() + Duration::from_secs(1);
        while graph().iter().any(|r| {
            r["type"] == "PipeWire:Interface:Node" && r["info"]["props"]["node.name"] == name
        }) {
            assert!(Instant::now() < end, "source survived terminal PCM");
        }
    }
}

#[test]
#[ignore = "requires tests/private_audio.py; changes only owned server quantum"]
fn source_keeps_live_pcm_with_large_and_changed_server_quanta() {
    let root = private_root();
    struct Reset;
    impl Drop for Reset {
        fn drop(&mut self) {
            let _ = Command::new("pw-metadata")
                .args(["-n", "settings", "0", "clock.force-quantum", "0"])
                .output();
        }
    }
    let _reset = Reset;
    let quantum = |frames: &str| {
        let result = Command::new("pw-metadata")
            .args(["-n", "settings", "0", "clock.force-quantum", frames])
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
    };
    quantum("1024");
    let name = format!("logilux_microphone_{}", uuid::Uuid::new_v4().simple());
    let errors = root.path().join("source-errors");
    let mut source = start(&name, &errors);
    let feed = Feed::new(source.0.stdin.take().unwrap());
    wait_frames(&feed, &mut source, 48000, &errors);
    for frames in ["1024", "2048", "4096"] {
        quantum(frames);
        record(&name, root.path());
        assert!(
            source.0.try_wait().unwrap().is_none(),
            "{frames}: {}",
            fs::read_to_string(&errors).unwrap()
        );
    }
}
