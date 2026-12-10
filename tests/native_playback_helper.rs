//! Opt-in native helper acceptance against the private audio harness only.
use logilux::playback::{links::RoutePlan, target::OutputTarget};
use serde_json::{Value, json};
use std::{
    fs,
    io::{Read, Write},
    os::{fd::AsRawFd, unix::process::CommandExt},
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};
struct Children(Vec<Child>);
impl Drop for Children {
    fn drop(&mut self) {
        for c in &mut self.0 {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}
fn pactl(args: &[&str]) -> Vec<u8> {
    let r = Command::new("pactl").args(args).output().unwrap();
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    r.stdout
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
fn wait_ready(child: &mut Child, errors: &std::path::Path) {
    let mut ready = child.stdout.take().unwrap();
    nonblocking(&ready);
    let mut token = Vec::new();
    let end = Instant::now() + Duration::from_millis(4500);
    while token != logilux::playback::HELPER_READY.as_bytes() {
        let mut bytes = [0; 32];
        match ready.read(&mut bytes) {
            Ok(n) => token.extend_from_slice(&bytes[..n]),
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
            Err(e) => panic!("{e}"),
        };
        assert!(token.len() <= logilux::playback::HELPER_READY.len());
        assert!(
            child.try_wait().unwrap().is_none(),
            "{}",
            fs::read_to_string(errors).unwrap()
        );
        assert!(
            Instant::now() < end,
            "{}",
            fs::read_to_string(errors).unwrap()
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}
fn spawn_helper(target: &OutputTarget, name: &str, errors: &std::path::Path) -> Child {
    Command::new(env!("CARGO_BIN_EXE_logilux-audio"))
        .args([
            "playback",
            &json!({"target":target,"name":name}).to_string(),
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::from(fs::File::create(errors).unwrap()))
        .process_group(0)
        .spawn()
        .unwrap()
}
fn private_root() -> tempfile::TempDir {
    assert_eq!(std::env::var("LOGILUX_PRIVATE_AUDIO").as_deref(), Ok("1"));
    let runtime = std::env::var("XDG_RUNTIME_DIR").unwrap();
    assert!(runtime.starts_with("/tmp/logilux-audio-qa-"));
    tempfile::tempdir_in(runtime).unwrap()
}
#[test]
fn helper_version_does_not_connect_audio_or_create_state() {
    let root = tempfile::tempdir().unwrap();
    let r = Command::new(env!("CARGO_BIN_EXE_logilux-audio"))
        .arg("--version")
        .env("HOME", root.path())
        .env("XDG_STATE_HOME", root.path().join("state"))
        .env("PIPEWIRE_REMOTE", "nonexistent-logilux-qa")
        .output()
        .unwrap();
    assert!(r.status.success());
    assert_eq!(
        String::from_utf8(r.stdout).unwrap(),
        format!("logilux-audio {}\n", env!("CARGO_PKG_VERSION"))
    );
    assert!(r.stderr.is_empty());
    assert_eq!(fs::read_dir(root.path()).unwrap().count(), 0);
}
#[test]
fn invalid_helper_arguments_fail_before_opening_audio_or_creating_state() {
    let root = tempfile::tempdir().unwrap();
    let r = Command::new(env!("CARGO_BIN_EXE_logilux-audio"))
        .arg("unknown")
        .env("HOME", root.path())
        .env("XDG_STATE_HOME", root.path().join("state"))
        .env("PIPEWIRE_REMOTE", "nonexistent-logilux-qa")
        .output()
        .unwrap();
    assert!(!r.status.success());
    assert!(r.stdout.is_empty());
    assert!(String::from_utf8_lossy(&r.stderr).contains("Usage"));
    assert_eq!(fs::read_dir(root.path()).unwrap().count(), 0);
}
struct Module(String);
impl Drop for Module {
    fn drop(&mut self) {
        let _ = Command::new("pactl")
            .args(["unload-module", &self.0])
            .output();
    }
}
#[test]
#[ignore = "requires tests/private_audio.py; generated tones and owned null sinks only"]
fn helper_proves_route_transfers_stereo_and_stops_on_same_name_target_replacement() {
    playback_channels("front-left,front-right");
}
#[test]
#[ignore = "requires tests/private_audio.py; generated auxiliary stereo only"]
fn auxiliary_playback_proves_stereo_pcm_and_stops_on_target_replacement() {
    playback_channels("aux0,aux1");
}
fn playback_channels(channel_map: &str) {
    assert_eq!(std::env::var("LOGILUX_PRIVATE_AUDIO").as_deref(), Ok("1"));
    let runtime = std::env::var("XDG_RUNTIME_DIR").unwrap();
    assert!(runtime.starts_with("/tmp/logilux-audio-qa-"));
    let root = tempfile::tempdir_in(runtime).unwrap();
    let suffix = uuid::Uuid::new_v4().simple().to_string();
    let sink = format!("logilux_qa_helper_{suffix}");
    let name = format!("logilux_headphones_{suffix}_playback");
    let load = || {
        let id = String::from_utf8(pactl(&[
            "load-module",
            "module-null-sink",
            &format!("sink_name={sink}"),
            "rate=48000",
            "channels=2",
            &format!("channel_map={channel_map}"),
            "sink_properties=priority.session=0",
        ]))
        .unwrap();
        Module(id.trim().into())
    };
    let module = load();
    let target =
        OutputTarget::from_pactl(&pactl(&["--format=json", "list", "sinks"]), &sink).unwrap();
    let captured = root.path().join("tone.f32");
    let errors = root.path().join("helper.log");
    let consumer = Command::new("parec")
        .args([
            "--raw",
            "--format=float32le",
            "--rate=48000",
            "--channels=2",
            &format!("--channel-map={channel_map}"),
            "--no-remix",
            "--no-remap",
            "--latency-msec=10",
            &format!("--device={sink}.monitor"),
        ])
        .stdout(Stdio::from(fs::File::create(&captured).unwrap()))
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let child = Command::new(env!("CARGO_BIN_EXE_logilux-audio"))
        .args([
            "playback",
            &json!({"target":target,"name":name}).to_string(),
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::from(fs::File::create(&errors).unwrap()))
        .process_group(0)
        .spawn()
        .unwrap();
    let mut children = Children(vec![consumer, child]);
    let pid = children.0[1].id();
    wait_ready(&mut children.0[1], &errors);
    let dump = Command::new("pw-dump").output().unwrap();
    assert!(dump.status.success());
    let plan = RoutePlan::from_dump(&dump.stdout, &target, &name, pid).unwrap_or_else(|error| {
        panic!(
            "{error}; child status {:?}; helper: {}",
            children.0[1].try_wait().unwrap(),
            fs::read_to_string(&errors).unwrap()
        )
    });
    plan.ready_from_dump(&dump.stdout)
        .unwrap()
        .unwrap()
        .verify_dump(&dump.stdout)
        .unwrap();
    // Ordinary desktop/controller clients can disappear while our registry
    // subscription is active. Their lifetime must not stop this route.
    for _ in 0..12 {
        pactl(&["list", "short", "clients"]);
    }
    let mut writer = children.0[1].stdin.take().unwrap();
    let producer = std::thread::spawn(move || {
        for base in (0..48000 * 4).step_by(256) {
            let mut bytes = Vec::with_capacity(256 * 8);
            for frame in base..base + 256 {
                for hz in [500f32, 2000.] {
                    bytes.extend_from_slice(
                        &(0.08 * (std::f32::consts::TAU * hz * frame as f32 / 48000.).sin())
                            .to_le_bytes(),
                    );
                }
            }
            if writer.write_all(&bytes).is_err() {
                break;
            }
        }
    });
    let end = Instant::now() + Duration::from_secs(3);
    let measured = loop {
        let bytes = fs::read(&captured).unwrap();
        assert!(bytes.len() < 4 * 1024 * 1024);
        if bytes.len() >= 48000 * 8 {
            let frames = bytes.as_chunks::<8>().0;
            let steady = &frames[frames.len() - 12000..];
            let amplitude = |channel: usize, hz: f64| {
                let (mut re, mut im) = (0f64, 0f64);
                for (i, f) in steady.iter().enumerate() {
                    let v = f32::from_le_bytes(f[channel * 4..channel * 4 + 4].try_into().unwrap());
                    assert!(v.is_finite());
                    let p = std::f64::consts::TAU * hz * i as f64 / 48000.;
                    re += f64::from(v) * p.cos();
                    im += f64::from(v) * p.sin();
                }
                2. * re.hypot(im) / steady.len() as f64
            };
            let values = [
                amplitude(0, 500.),
                amplitude(1, 2000.),
                amplitude(0, 2000.),
                amplitude(1, 500.),
            ];
            if (values[0] - 0.08).abs() < 0.012
                && (values[1] - 0.08).abs() < 0.012
                && values[2] < 0.003
                && values[3] < 0.003
            {
                break values;
            }
        }
        assert!(
            children.0[1].try_wait().unwrap().is_none(),
            "{}",
            fs::read_to_string(&errors).unwrap()
        );
        assert!(
            Instant::now() < end,
            "No correct stereo PCM: {}",
            fs::read_to_string(&errors).unwrap()
        );
        std::thread::sleep(Duration::from_millis(20));
    };
    println!(
        "Native helper measured L500={:.5} R2000={:.5}; cross={:.5}/{:.5}",
        measured[0], measured[1], measured[2], measured[3]
    );
    assert!(children.0[1].try_wait().unwrap().is_none());
    drop(module);
    let _replacement = load();
    let end = Instant::now() + Duration::from_secs(1);
    loop {
        if let Some(status) = children.0[1].try_wait().unwrap() {
            assert_eq!(
                status.code(),
                Some(1),
                "helper exited abnormally: {}",
                fs::read_to_string(&errors).unwrap()
            );
            break;
        }
        assert!(
            Instant::now() < end,
            "helper kept running after target replacement"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    producer.join().unwrap();
    let rows: Vec<Value> =
        serde_json::from_slice(&pactl(&["--format=json", "list", "sink-inputs"])).unwrap();
    assert!(!rows.iter().any(|r| r["properties"]["node.name"] == name));
}

#[test]
#[ignore = "requires tests/private_audio.py; owned silent source and null output only"]
fn helper_drains_complete_eof_and_rejects_a_truncated_stereo_frame() {
    let root = private_root();
    let target = OutputTarget::from_pactl(
        &pactl(&["--format=json", "list", "sinks"]),
        "logilux_qa_baseline",
    )
    .unwrap();
    for (count, code) in [(16, 0), (7, 1)] {
        let name = format!(
            "logilux_headphones_{}_playback",
            uuid::Uuid::new_v4().simple()
        );
        let errors = root.path().join(format!("eof-{count}.log"));
        let child = spawn_helper(&target, &name, &errors);
        let mut children = Children(vec![child]);
        wait_ready(&mut children.0[0], &errors);
        let mut writer = children.0[0].stdin.take().unwrap();
        writer.write_all(&vec![0; count]).unwrap();
        drop(writer);
        for _ in 0..6 {
            pactl(&["list", "short", "clients"]);
        }
        let end = Instant::now() + Duration::from_secs(1);
        loop {
            if let Some(status) = children.0[0].try_wait().unwrap() {
                assert_eq!(
                    status.code(),
                    Some(code),
                    "{}",
                    fs::read_to_string(&errors).unwrap()
                );
                break;
            }
            assert!(
                Instant::now() < end,
                "EOF did not finish: {}",
                fs::read_to_string(&errors).unwrap()
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}
#[test]
#[ignore = "requires tests/private_audio.py; invalid target must never choose the default"]
fn missing_target_never_announces_ready_and_has_a_bounded_failure() {
    let root = private_root();
    let suffix = uuid::Uuid::new_v4().simple().to_string();
    let target = OutputTarget {
        name: format!("logilux_qa_missing_{suffix}"),
        index: 1,
        serial: u64::MAX - 1,
        layout: logilux::audio_layout::ChannelLayout::Stereo,
    };
    let errors = root.path().join("missing.log");
    let child = spawn_helper(
        &target,
        &format!("logilux_headphones_{suffix}_playback"),
        &errors,
    );
    let mut children = Children(vec![child]);
    let end = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(status) = children.0[0].try_wait().unwrap() {
            assert_eq!(
                status.code(),
                Some(1),
                "{}",
                fs::read_to_string(&errors).unwrap()
            );
            break;
        }
        assert!(Instant::now() < end, "missing target exceeded setup bound");
        std::thread::sleep(Duration::from_millis(10));
    }
    let mut output = Vec::new();
    children.0[0]
        .stdout
        .take()
        .unwrap()
        .read_to_end(&mut output)
        .unwrap();
    assert!(output.is_empty());
}
