//! Explicit opt-in integration check using only a synthetic null sink.
use logilux::{dsp::VoiceConfig, voice::VoiceJob};
use std::{
    io::{Read, Write},
    process::{Command, Stdio},
    time::{Duration, Instant},
};
fn pactl(args: &[&str]) -> String {
    let result = Command::new("pactl").args(args).output().unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    String::from_utf8(result.stdout).unwrap().trim().into()
}
struct Resources {
    module: String,
    children: Vec<std::process::Child>,
}
struct Server {
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    worker: Option<std::thread::JoinHandle<()>>,
}
impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, std::sync::atomic::Ordering::Relaxed);
        if let Some(worker) = self.worker.take() {
            worker.join().unwrap();
        }
    }
}
struct Daemon {
    child: std::process::Child,
    state: std::path::PathBuf,
}
impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = logilux::voice::recover_orphans(&self.state);
    }
}
#[test]
#[ignore = "requires running PipeWire; captures synthetic null-sink audio only"]
fn daemon_crash_kills_capture_and_restart_cleans_owned_export() {
    use logilux::{
        client::Client,
        model::{DeviceSettings, Profile},
        protocol::{Request, Response},
    };
    use std::os::unix::fs::PermissionsExt;
    let previous = pactl(&["get-default-source"]);
    let name = format!("logilux_synthetic_{}", uuid::Uuid::new_v4().simple());
    let module = pactl(&[
        "load-module",
        "module-null-sink",
        &format!("sink_name={name}"),
        "rate=48000",
        "channels=1",
        "channel_map=mono",
        "sink_properties=priority.session=0",
    ]);
    let _null = Resources {
        module,
        children: vec![],
    };
    let t = tempfile::Builder::new()
        .permissions(std::fs::Permissions::from_mode(0o700))
        .tempdir()
        .unwrap();
    let spawn = || {
        Command::new(env!("CARGO_BIN_EXE_logilux"))
            .arg("daemon")
            .arg("--state-dir")
            .arg(t.path())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap()
    };
    let mut daemon = Daemon {
        child: spawn(),
        state: t.path().into(),
    };
    let client = Client::new(t.path());
    let ready = || {
        let end = Instant::now() + Duration::from_secs(6);
        while client.request(Request::Snapshot).is_err() {
            assert!(Instant::now() < end);
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    ready();
    let mut profile = Profile::new("Crash test").unwrap();
    profile
        .devices
        .insert("test".into(), DeviceSettings::default());
    client
        .request(Request::SaveProfile {
            profile: profile.clone(),
            expected_revision: 0,
        })
        .unwrap();
    let Response::Snapshot(started) = client
        .request(Request::StartMicrophone {
            source: format!("{name}.monitor"),
            profile_id: profile.id,
            device_id: "test".into(),
        })
        .unwrap()
    else {
        panic!("start")
    };
    let children =
        std::fs::read_to_string(format!("/proc/{0}/task/{0}/children", daemon.child.id())).unwrap();
    let capture = children
        .split_whitespace()
        .map(str::to_owned)
        .find(|pid| {
            std::fs::read_to_string(format!("/proc/{pid}/comm"))
                .is_ok_and(|name| name.trim() == "pw-cat")
        })
        .expect("capture child");
    daemon.child.kill().unwrap();
    daemon.child.wait().unwrap();
    let end = Instant::now() + Duration::from_secs(2);
    loop {
        let status = std::fs::read_to_string(format!("/proc/{capture}/status")).unwrap_or_default();
        if status.is_empty()
            || status
                .lines()
                .any(|line| line.starts_with("State:") && line.contains("Z (zombie)"))
        {
            break;
        }
        assert!(Instant::now() < end, "capture survived daemon death");
        std::thread::sleep(Duration::from_millis(20));
    }
    daemon.child = spawn();
    ready();
    assert!(
        !logilux::audio::sources()
            .unwrap()
            .iter()
            .any(|s| s.name == started.voice.output)
    );
    assert!(
        !std::fs::read_dir(t.path()).unwrap().any(|e| e
            .unwrap()
            .file_name()
            .to_string_lossy()
            .ends_with(".fifo"))
    );
    assert_eq!(pactl(&["get-default-source"]), previous);
}
#[test]
#[ignore = "requires running PipeWire; captures synthetic null-sink audio only"]
fn deleting_the_processing_profile_stops_capture_even_when_another_is_active() {
    use logilux::{
        client::Client,
        model::{DeviceSettings, Profile},
        protocol::{Request, Response},
        service::Service,
    };
    use std::{
        os::unix::fs::PermissionsExt,
        sync::{Arc, atomic::AtomicBool},
    };
    let name = format!("logilux_synthetic_{}", uuid::Uuid::new_v4().simple());
    let module = pactl(&[
        "load-module",
        "module-null-sink",
        &format!("sink_name={name}"),
        "rate=48000",
        "channels=1",
        "channel_map=mono",
        "sink_properties=priority.session=0",
    ]);
    let _null = Resources {
        module,
        children: vec![],
    };
    let t = tempfile::Builder::new()
        .permissions(std::fs::Permissions::from_mode(0o700))
        .tempdir()
        .unwrap();
    let service = Service::bind(t.path()).unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    let _server = Server {
        stop,
        worker: Some(std::thread::spawn(move || service.run_until(flag).unwrap())),
    };
    let client = Client::new(t.path());
    let a = Profile::new("A active").unwrap();
    let mut b = Profile::new("B microphone").unwrap();
    b.devices.insert("test".into(), DeviceSettings::default());
    for profile in [a.clone(), b.clone()] {
        client
            .request(Request::SaveProfile {
                profile,
                expected_revision: 0,
            })
            .unwrap();
    }
    client.request(Request::SelectProfile { id: a.id }).unwrap();
    let Response::Snapshot(started) = client
        .request(Request::StartMicrophone {
            source: format!("{name}.monitor"),
            profile_id: b.id,
            device_id: "test".into(),
        })
        .unwrap()
    else {
        panic!("start")
    };
    let output = started.voice.output;
    assert!(!output.is_empty());
    let Response::Snapshot(stopped) = client.request(Request::DeleteProfile { id: b.id }).unwrap()
    else {
        panic!("delete")
    };
    assert_eq!(stopped.selected, Some(a.id));
    assert_eq!(stopped.voice.phase, "Stopped");
    assert!(stopped.voice.error.is_none());
    assert!(
        !logilux::audio::sources()
            .unwrap()
            .iter()
            .any(|s| s.name == output)
    );
}
impl Drop for Resources {
    fn drop(&mut self) {
        for child in &mut self.children {
            let _ = child.kill();
            let _ = child.wait();
        }
        let _ = Command::new("pactl")
            .args(["unload-module", &self.module])
            .output();
    }
}
#[test]
#[ignore = "requires running PipeWire; captures synthetic null-sink audio only"]
fn synthetic_pcm_reaches_processed_microphone_and_stop_removes_it() {
    for (character, expected_hz) in [
        (logilux::dsp::character::CharacterVoice::Off, 1000.),
        (logilux::dsp::character::CharacterVoice::Giant, 667.4199),
    ] {
        let previous = pactl(&["get-default-source"]);
        let unique = uuid::Uuid::new_v4().simple().to_string();
        let name = format!("logilux_synthetic_{unique}");
        let module = pactl(&[
            "load-module",
            "module-null-sink",
            &format!("sink_name={name}"),
            "rate=48000",
            "channels=1",
            "channel_map=mono",
            "sink_properties=priority.session=0",
        ]);
        let mut resources = Resources {
            module,
            children: vec![],
        };
        let t = tempfile::Builder::new()
            .permissions({
                use std::os::unix::fs::PermissionsExt;
                std::fs::Permissions::from_mode(0o700)
            })
            .tempdir()
            .unwrap();
        let source = format!("{name}.monitor");
        let deadline = Instant::now() + Duration::from_secs(3);
        while !logilux::audio::sources()
            .unwrap()
            .iter()
            .any(|s| s.name == source)
        {
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(20));
        }
        let config = VoiceConfig {
            character,
            blue_voice: Some(logilux::dsp::bluevoice::presets()[0].settings.clone()),
            high_pass: logilux::dsp::HighPassConfig {
                enabled: true,
                cutoff_hz: 70.,
            },
            ..Default::default()
        };
        let job = VoiceJob::start(t.path(), &source, &config).unwrap();
        let output = job.status().output;
        let mut record = Command::new("pw-cat")
            .args([
                "--record",
                "--raw",
                "--rate",
                "48000",
                "--channels",
                "1",
                "--format",
                "f32",
                "--sample-count",
                "48000",
                "--target",
                &output,
                "--properties",
                "{\"node.dont-fallback\":true,\"node.dont-reconnect\":true}",
                "-",
            ])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut reader = record.stdout.take().unwrap();
        let mut play = Command::new("pw-cat")
            .args([
                "--playback",
                "--raw",
                "--rate",
                "48000",
                "--channels",
                "1",
                "--format",
                "f32",
                "--target",
                &name,
                "--properties",
                "{\"node.dont-fallback\":true,\"node.dont-reconnect\":true}",
                "-",
            ])
            .stdin(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let mut writer = play.stdin.take().unwrap();
        resources.children.extend([record, play]);
        let send = std::thread::spawn(move || {
            let block: Vec<u8> = (0..48000 * 3)
                .flat_map(|i| {
                    (0.8f32 * (i as f32 * std::f32::consts::TAU * 1000. / 48000.).sin())
                        .to_le_bytes()
                })
                .collect();
            let _ = writer.write_all(&block);
        });
        let receive = std::thread::spawn(move || {
            let mut bytes = Vec::new();
            reader.read_to_end(&mut bytes).unwrap();
            bytes
        });
        let deadline = Instant::now() + Duration::from_secs(8);
        while !resources.children[0].try_wait().unwrap().is_some() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        let _ = resources.children[0].kill();
        let _ = resources.children[0].wait();
        let bytes = receive.join().unwrap();
        let live = job.status();
        let finished = job.stop();
        for child in &mut resources.children {
            let _ = child.kill();
            let _ = child.wait();
        }
        send.join().unwrap();
        assert!(live.frames > 0, "{live:?}");
        assert!(finished.error.is_none(), "{finished:?}");
        assert!(
            bytes.len() >= 48000 * 4,
            "Only {} captured bytes",
            bytes.len()
        );
        let samples: Vec<_> = bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| f32::from_le_bytes(*b))
            .collect();
        assert!(samples.iter().all(|v| v.is_finite() && v.abs() <= 1.));
        assert!(
            samples.iter().any(|v| v.abs() > 0.01),
            "No synthetic audio reached exported microphone"
        );
        let steady = &samples[samples.len() - 24000..];
        let magnitude = |hz: f64| {
            let (real, imag) = steady
                .iter()
                .enumerate()
                .fold((0., 0.), |(r, im), (i, sample)| {
                    let phase = std::f64::consts::TAU * hz * i as f64 / 48000.;
                    (
                        r + f64::from(*sample) * phase.cos(),
                        im + f64::from(*sample) * phase.sin(),
                    )
                });
            real.hypot(imag) / steady.len() as f64
        };
        let expected_magnitude = magnitude(expected_hz);
        assert!(
            expected_magnitude > 0.003,
            "{character:?}: missing {expected_hz}Hz in actual virtual microphone ({expected_magnitude})"
        );
        if character == logilux::dsp::character::CharacterVoice::Giant {
            assert!(
                expected_magnitude > magnitude(1000.) * 4.,
                "unshifted input dominates the virtual microphone"
            );
        }
        println!(
            "Actual virtual route {character:?}: {expected_hz:.2}Hz magnitude={expected_magnitude:.5}, original1000Hz={:.5}",
            magnitude(1000.)
        );
        assert!(
            !logilux::audio::sources()
                .unwrap()
                .iter()
                .any(|s| s.name == output),
            "Exported source leaked"
        );
        assert!(
            std::fs::read_dir(t.path()).unwrap().next().is_none(),
            "FIFO leaked"
        );
        assert_eq!(
            pactl(&["get-default-source"]),
            previous,
            "Default microphone changed"
        );
        println!(
            "Synthetic route passed: {} bytes, {} processed frames; resources removed.",
            bytes.len(),
            live.frames
        );
    }
}

#[test]
#[ignore = "requires running PipeWire; captures synthetic null-sink audio only"]
fn restart_keeps_one_consumer_and_rejects_bad_replacements() {
    use logilux::dsp::character::CharacterVoice;
    use std::{fs::File, os::unix::fs::PermissionsExt};
    let previous = pactl(&["get-default-source"]);
    let t = tempfile::Builder::new()
        .permissions(std::fs::Permissions::from_mode(0o700))
        .tempdir()
        .unwrap();
    let mut resources = Vec::new();
    let mut names = Vec::new();
    let mut writers = Vec::new();
    for hz in [1000., 800.] {
        let name = format!("logilux_restart_{}", uuid::Uuid::new_v4().simple());
        let module = pactl(&[
            "load-module",
            "module-null-sink",
            &format!("sink_name={name}"),
            "rate=48000",
            "channels=1",
            "channel_map=mono",
            "sink_properties=priority.session=0",
        ]);
        let mut play = Command::new("pw-cat")
            .args([
                "--playback",
                "--raw",
                "--rate",
                "48000",
                "--channels",
                "1",
                "--format",
                "f32",
                "--target",
                &name,
                "--properties",
                "{\"node.dont-fallback\":true,\"node.dont-reconnect\":true}",
                "-",
            ])
            .stdin(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let mut writer = play.stdin.take().unwrap();
        writers.push(std::thread::spawn(move || {
            let data: Vec<u8> = (0..48000 * 12)
                .flat_map(|i| {
                    (0.3f32 * (i as f32 * std::f32::consts::TAU * hz / 48000.).sin()).to_le_bytes()
                })
                .collect();
            let _ = writer.write_all(&data);
        }));
        resources.push(Resources {
            module,
            children: vec![play],
        });
        names.push(format!("{name}.monitor"));
    }
    let config = VoiceConfig {
        gate_db: -80.,
        threshold_db: 0.,
        ratio: 1.,
        ..Default::default()
    };
    let mut job = VoiceJob::start(t.path(), &names[0], &config).unwrap();
    let output = job.status().output;
    let output_node = || -> u64 {
        serde_json::from_str::<serde_json::Value>(&pactl(&["--format=json", "list", "sources"]))
            .unwrap()
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["name"] == output)
            .unwrap()["index"]
            .as_u64()
            .unwrap()
    };
    let identity = output_node();
    let captured = t.path().join("consumer.f32");
    let file = File::create(&captured).unwrap();
    let consumer = Command::new("pw-cat")
        .args([
            "--record",
            "--raw",
            "--rate",
            "48000",
            "--channels",
            "1",
            "--format",
            "f32",
            "--target",
            &output,
            "--properties",
            "{\"node.dont-fallback\":true,\"node.dont-reconnect\":true}",
            "-",
        ])
        .stdout(Stdio::from(file))
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    resources[0].children.push(consumer);
    fn wait_segment(path: &std::path::Path, start: u64, hz: f32, rejected_hz: f32) {
        let deadline = Instant::now() + Duration::from_secs(4);
        while std::fs::metadata(path).unwrap().len() < start + 48000 * 4 * 3 / 2 {
            assert!(Instant::now() < deadline, "consumer stopped receiving PCM");
            std::thread::sleep(Duration::from_millis(20));
        }
        let bytes = std::fs::read(path).unwrap();
        let length = bytes.len() / 4 * 4;
        let samples: Vec<_> = bytes[length - 48000 * 4..length]
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| f32::from_le_bytes(*b))
            .collect();
        assert!(samples.iter().all(|v| v.is_finite() && v.abs() <= 1.));
        let magnitude = |hz: f32| {
            let (mut re, mut im) = (0f64, 0f64);
            for (i, sample) in samples.iter().enumerate() {
                let phase = i as f64 * std::f64::consts::TAU * hz as f64 / 48000.;
                re += *sample as f64 * phase.cos();
                im += *sample as f64 * phase.sin();
            }
            (re * re + im * im).sqrt() * 2. / samples.len() as f64
        };
        let (actual, rejected) = (magnitude(hz), magnitude(rejected_hz));
        assert!(
            actual > 0.02 && actual > rejected * 4.,
            "expected {hz}Hz ({actual}), rejected {rejected_hz}Hz ({rejected})"
        );
        eprintln!(
            "same consumer: {hz}Hz magnitude {actual:.5}; rejected {rejected_hz}Hz {rejected:.5}"
        );
    }
    wait_segment(&captured, 0, 1000., 667.4199);
    let before = job.status();
    assert!(job.restart("missing-logilux-test-input", &config).is_err());
    let invalid = VoiceConfig {
        ratio: f32::NAN,
        ..config.clone()
    };
    assert!(job.restart(&names[0], &invalid).is_err());
    assert_eq!(job.status().input, before.input);
    assert_eq!(job.status().output, output);
    assert_eq!(output_node(), identity);
    let shifted = VoiceConfig {
        character: CharacterVoice::Giant,
        ..config
    };
    let offset = std::fs::metadata(&captured).unwrap().len();
    job.restart(&names[0], &shifted).unwrap();
    assert_eq!(job.status().output, output);
    assert_eq!(output_node(), identity);
    wait_segment(&captured, offset, 667.4199, 1000.);
    assert!(resources[0].children[1].try_wait().unwrap().is_none());
    let offset = std::fs::metadata(&captured).unwrap().len();
    job.restart(&names[1], &shifted).unwrap();
    assert_eq!(job.status().input, names[1]);
    assert_eq!(output_node(), identity);
    wait_segment(&captured, offset, 533.9359, 800.);
    assert!(resources[0].children[1].try_wait().unwrap().is_none());
    assert!(job.stop().error.is_none());
    assert!(
        !logilux::audio::sources()
            .unwrap()
            .iter()
            .any(|s| s.name == output)
    );
    assert!(
        !std::fs::read_dir(t.path()).unwrap().any(|e| e
            .unwrap()
            .path()
            .extension()
            .is_some_and(|x| x == "fifo"))
    );
    drop(resources);
    for writer in writers {
        writer.join().unwrap();
    }
    assert_eq!(pactl(&["get-default-source"]), previous);
}
