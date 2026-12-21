//! Explicit opt-in checks against tests/private_audio.py's owned servers only.
use logilux::{
    audio,
    dsp::VoiceConfig,
    playback::{PlaybackJob, PlaybackOwner},
    voice::VoiceJob,
};
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::Path,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};
struct Children(Vec<Child>);
impl Drop for Children {
    fn drop(&mut self) {
        for child in &mut self.0 {
            if child.try_wait().ok().flatten().is_none() {
                let _ = child.kill();
            }
            let _ = child.wait();
        }
    }
}
fn pactl(arguments: &[&str]) -> Vec<u8> {
    let result = Command::new("pactl")
        .args(arguments)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    result.stdout
}
fn private_root() -> tempfile::TempDir {
    assert_eq!(std::env::var("LOGILUX_PRIVATE_AUDIO").as_deref(), Ok("1"));
    let runtime = std::env::var("XDG_RUNTIME_DIR").unwrap();
    assert!(runtime.starts_with("/tmp/logilux-audio-qa-"));
    let dump = Command::new("pw-dump").output().unwrap();
    assert!(dump.status.success());
    let nodes: Vec<serde_json::Value> = serde_json::from_slice(&dump.stdout).unwrap();
    assert!(
        !nodes
            .iter()
            .any(|n| n["type"] == "PipeWire:Interface:Device")
    );
    tempfile::Builder::new()
        .permissions(fs::Permissions::from_mode(0o700))
        .tempdir_in(runtime)
        .unwrap()
}
fn owner() -> PlaybackOwner {
    PlaybackOwner {
        profile_id: uuid::Uuid::new_v4(),
        device_id: "synthetic-headset".into(),
        revision: 1,
    }
}
fn helper_path() -> std::path::PathBuf {
    std::env::var_os("LOGILUX_QA_PLAYBACK_HELPER")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| env!("CARGO_BIN_EXE_logilux-audio").into())
}
fn start_job(
    root: &Path,
    selected: &str,
    gains: [f32; 10],
    owner: PlaybackOwner,
) -> logilux::error::Result<PlaybackJob> {
    PlaybackJob::start_with_helper(root, selected, gains, owner, &helper_path())
}
#[test]
#[ignore = "requires tests/private_audio.py; owned synthetic output only"]
fn a_prevalidated_target_is_not_resolved_again_by_name_after_replacement() {
    let root = private_root();
    let mut stale = logilux::playback::target::OutputTarget::from_pactl(
        &pactl(&["--format=json", "list", "sinks"]),
        "logilux_qa_baseline",
    )
    .unwrap();
    stale.serial += 1000000;
    let result =
        PlaybackJob::start_with_target(root.path(), stale, [0.; 10], owner(), &helper_path());
    match result {
        Err(error) => assert!(error.to_string().contains("replaced"), "{error}"),
        Ok(mut job) => {
            assert!(job.stop().error.is_none());
            panic!("a name lookup discarded the prevalidated target identity");
        }
    }
    assert!(
        !audio::sinks()
            .unwrap()
            .iter()
            .any(|sink| sink.name.starts_with("logilux_headphones_"))
    );
}
fn state(root: &Path, name: &str) -> std::path::PathBuf {
    let path = root.join(name);
    fs::create_dir(&path).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
    path
}
fn length(path: &Path) -> u64 {
    fs::metadata(path).map(|m| m.len()).unwrap_or(0)
}
fn wait_audio(path: &Path, after: u64, left: f64, right: f64, job: &PlaybackJob) {
    let end = Instant::now() + Duration::from_secs(4);
    let mut last = (0., 0.);
    loop {
        let count = length(path);
        assert!(
            count < 8 * 1024 * 1024,
            "capture exceeded bounded test input"
        );
        if count >= after + 48000 * 8 {
            let bytes = fs::read(path).unwrap();
            let frames = bytes.as_chunks::<8>().0;
            if frames.len() >= 12000 {
                let steady = &frames[frames.len() - 12000..];
                let amplitude = |channel: usize, hz: f64| {
                    let (mut real, mut imag) = (0f64, 0f64);
                    for (i, frame) in steady.iter().enumerate() {
                        let sample = f32::from_le_bytes(
                            frame[channel * 4..channel * 4 + 4].try_into().unwrap(),
                        );
                        assert!(sample.is_finite() && sample.abs() <= 1.);
                        let phase = std::f64::consts::TAU * hz * i as f64 / 48000.;
                        real += f64::from(sample) * phase.cos();
                        imag += f64::from(sample) * phase.sin();
                    }
                    real.hypot(imag) * 2. / steady.len() as f64
                };
                last = (amplitude(0, 500.), amplitude(1, 2000.));
                if (last.0 - left).abs() < left * 0.15 && (last.1 - right).abs() < right * 0.2 {
                    assert!(amplitude(0, 2000.) < 0.003);
                    assert!(amplitude(1, 500.) < 0.003);
                    println!(
                        "Actual private consumer L500={:.5}, R2000={:.5}",
                        last.0, last.1
                    );
                    return;
                }
            }
        }
        let status = job.status();
        assert_eq!(status.phase, "Running", "{status:?}");
        assert!(
            Instant::now() < end,
            "no expected processed audio: L/R={last:?}, bytes={count}, status={:?}",
            job.status()
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}
#[test]
#[ignore = "requires tests/private_audio.py and parec; synthetic PCM and virtual outputs only"]
fn processed_stereo_updates_keep_export_and_microphone_then_stop_to_silence() {
    let root = private_root();
    let playback = state(root.path(), "playback");
    let microphone = state(root.path(), "microphone");
    let mic = VoiceJob::start_with_helper(
        &microphone,
        "logilux_qa_baseline.monitor",
        &VoiceConfig::default(),
        std::path::Path::new(env!("CARGO_BIN_EXE_logilux-audio")),
    )
    .unwrap();
    let mic_output = mic.status().output;
    let default_output = pactl(&["get-default-sink"]);
    assert_eq!(default_output, b"logilux_qa_baseline\n");
    let mut job = start_job(&playback, "logilux_qa_baseline", [0.; 10], owner()).unwrap();
    let output = job.status().output;
    let sinks: Vec<serde_json::Value> =
        serde_json::from_slice(&pactl(&["--format=json", "list", "sinks"])).unwrap();
    let exported = sinks.iter().find(|row| row["name"] == output).unwrap();
    let export_index = exported["index"].clone();
    let captured = root.path().join("consumer.f32");
    let file = fs::File::create(&captured).unwrap();
    let consumer = Command::new("parec")
        .args([
            "--raw",
            "--format=float32le",
            "--rate=48000",
            "--channels=2",
            "--no-remix",
            "--no-remap",
            "--latency-msec=10",
            "--device=logilux_qa_baseline.monitor",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::from(file))
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut children = Children(vec![consumer]);
    let tone = root.path().join("tone.f32");
    let bytes: Vec<u8> = (0..48000 * 8)
        .flat_map(|i| {
            [500f32, 2000.].into_iter().flat_map(move |hz| {
                (0.08 * (std::f32::consts::TAU * hz * i as f32 / 48000.).sin()).to_le_bytes()
            })
        })
        .collect();
    fs::write(&tone, bytes).unwrap();
    // Pulse raw input works on the oldest accepted client version. This is
    // only the synthetic producer; the app's transport remains native/PID-proven.
    let producer = Command::new("pacat")
        .args([
            "--playback",
            "--raw",
            "--format=float32le",
            "--rate=48000",
            "--channels=2",
            "--channel-map=front-left,front-right",
            "--latency-msec=10",
            "--property=node.dont-fallback=true",
            "--property=node.dont-reconnect=true",
            "--property=node.dont-move=true",
            "--property=node.follow-default-target=false",
            "--device",
            &output,
        ])
        .arg(&tone)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    children.0.push(producer);
    wait_audio(&captured, 0, 0.08, 0.08, &job);
    assert_eq!(pactl(&["get-default-sink"]), default_output);
    let start = length(&captured);
    let mut gains = [0.; 10];
    gains[4] = 6.;
    gains[6] = -6.;
    job.update(gains, 2).unwrap();
    wait_audio(&captured, start, 0.16, 0.04, &job);
    let start = length(&captured);
    job.update([0.; 10], 3).unwrap();
    wait_audio(&captured, start, 0.08, 0.08, &job);
    assert!(job.update([f32::NAN; 10], 4).is_err());
    assert!(job.update([6.; 10], 2).is_err());
    assert_eq!(job.status().owner.unwrap().revision, 3);
    assert_eq!(job.status().output, output);
    let sinks: Vec<serde_json::Value> =
        serde_json::from_slice(&pactl(&["--format=json", "list", "sinks"])).unwrap();
    assert_eq!(
        sinks.iter().find(|row| row["name"] == output).unwrap()["index"],
        export_index
    );
    assert!(
        audio::sources()
            .unwrap()
            .iter()
            .any(|source| source.name == mic_output)
    );
    assert!(mic.status().frames > 0, "{:?}", mic.status());
    let owned_child = child_pid(&output);
    let before = Instant::now();
    let stopped = job.stop();
    assert!(before.elapsed() < Duration::from_secs(1));
    assert!(stopped.error.is_none(), "{stopped:?}");
    assert_eq!(pactl(&["get-default-sink"]), default_output);
    assert!(
        !Path::new(&format!("/proc/{owned_child}")).exists(),
        "playback helper survived Stop"
    );
    let remaining: Vec<serde_json::Value> =
        serde_json::from_slice(&pactl(&["--format=json", "list", "sink-inputs"])).unwrap();
    assert!(
        remaining.is_empty(),
        "synthetic producer fell back after export removal: {remaining:?}"
    );
    let start = length(&captured);
    let end = Instant::now() + Duration::from_secs(2);
    while length(&captured) < start + 48000 * 8 / 2 {
        assert!(Instant::now() < end);
        std::thread::sleep(Duration::from_millis(20));
    }
    let bytes = fs::read(&captured).unwrap();
    let frames = bytes.as_chunks::<8>().0;
    let tail = &frames[frames.len() - 12000..];
    assert!(
        tail.iter()
            .flat_map(|frame| frame.as_chunks::<4>().0)
            .all(|sample| f32::from_le_bytes(*sample).abs() < 0.00001),
        "output was not silent after Stop"
    );
    assert!(
        audio::sources()
            .unwrap()
            .iter()
            .any(|source| source.name == mic_output)
    );
    assert!(
        !audio::sinks()
            .unwrap()
            .iter()
            .any(|sink| sink.name == output)
    );
    assert_eq!(job.stop().phase, "Stopped");
    assert!(!fs::read_dir(&playback).unwrap().any(|entry| {
        entry
            .unwrap()
            .path()
            .extension()
            .is_some_and(|ext| ext == "fifo" || ext == "owner")
    }));
    let stopped = mic.stop();
    assert!(stopped.error.is_none(), "{stopped:?}");
}

#[test]
#[ignore = "requires tests/private_audio.py; private virtual outputs only"]
fn target_replacement_stops_job_without_falling_back_to_an_alternate() {
    check_output_replacement(false);
}

#[test]
#[ignore = "requires tests/private_audio.py --wireplumber-eq-leases and the built LADSPA module"]
fn direct_eq_stops_on_output_replacement_and_allows_explicit_retry() {
    assert_eq!(
        std::env::var("LOGILUX_PRIVATE_EQ_LEASES").as_deref(),
        Ok("1")
    );
    check_output_replacement(true);
}

fn check_output_replacement(direct: bool) {
    let root = private_root();
    let target = pactl(&[
        "load-module",
        "module-null-sink",
        "sink_name=logilux_qa_target",
        "rate=48000",
        "channels=2",
        "sink_properties=priority.session=0",
    ]);
    let alternate = pactl(&[
        "load-module",
        "module-null-sink",
        "sink_name=logilux_qa_alternate",
        "rate=48000",
        "channels=2",
        "sink_properties=priority.session=0",
    ]);
    let start = || {
        let target = logilux::playback::target::OutputTarget::from_pactl(
            &pactl(&["--format=json", "list", "sinks"]),
            "logilux_qa_target",
        )
        .unwrap();
        PlaybackJob::start_with_target(root.path(), target, [0.; 10], owner(), &helper_path())
            .unwrap()
    };
    let mut job = start();
    assert_eq!(job.status().in_place, direct);
    let output = job.status().output;
    pactl(&[
        "unload-module",
        std::str::from_utf8(&target).unwrap().trim(),
    ]);
    let replacement = pactl(&[
        "load-module",
        "module-null-sink",
        "sink_name=logilux_qa_target",
        "rate=48000",
        "channels=2",
        "sink_properties=priority.session=0",
    ]);
    let end = Instant::now() + Duration::from_secs(2);
    loop {
        let streams: Vec<serde_json::Value> =
            serde_json::from_slice(&pactl(&["--format=json", "list", "sink-inputs"])).unwrap();
        for stream in streams
            .iter()
            .filter(|row| row["properties"]["node.name"] == format!("{output}_playback"))
        {
            assert_eq!(
                stream["sink"].as_u64(),
                Some(u64::from(u32::MAX)),
                "owned stream fell back: {stream}"
            );
        }
        if job.is_finished() {
            break;
        }
        assert!(Instant::now() < end, "{:?}", job.status());
        std::thread::sleep(Duration::from_millis(15));
    }
    let stopped = job.stop();
    assert_eq!(stopped.phase, "Stopped", "{stopped:?}");
    assert!(stopped.error.is_some());
    if direct {
        let dump = Command::new("pw-dump").output().unwrap();
        assert!(dump.status.success());
        let registry: Vec<serde_json::Value> = serde_json::from_slice(&dump.stdout).unwrap();
        assert!(!registry.iter().any(|entry| {
            entry["info"]["props"]["logilux.eq.sink"].as_str() == Some(output.as_str())
        }));
    } else {
        assert!(
            !audio::sinks()
                .unwrap()
                .iter()
                .any(|sink| sink.name == output)
        );
    }
    let mut restarted = start();
    let running = restarted.status();
    assert_eq!(running.phase, "Running");
    assert_eq!(running.in_place, direct);
    assert_ne!(running.target, stopped.target);
    assert_eq!(restarted.stop().phase, "Stopped");
    for id in [&replacement, &alternate] {
        pactl(&["unload-module", std::str::from_utf8(id).unwrap().trim()]);
    }
}
struct PausedPulse(i32);
impl PausedPulse {
    fn new() -> Self {
        let pid: i32 = std::env::var("LOGILUX_PRIVATE_PULSE_PID")
            .unwrap()
            .parse()
            .unwrap();
        let runtime = std::env::var("XDG_RUNTIME_DIR").unwrap();
        let environment = fs::read(format!("/proc/{pid}/environ")).unwrap();
        assert!(
            environment
                .split(|&b| b == 0)
                .any(|entry| entry == format!("XDG_RUNTIME_DIR={runtime}").as_bytes())
        );
        assert_eq!(
            fs::read_link(format!("/proc/{pid}/exe")).unwrap(),
            fs::canonicalize("/usr/bin/pipewire-pulse").unwrap()
        );
        let argv = fs::read(format!("/proc/{pid}/cmdline")).unwrap();
        assert_eq!(
            argv.split(|&byte| byte == 0).next(),
            Some(b"pipewire-pulse".as_slice())
        );
        assert_eq!(unsafe { libc::kill(pid, libc::SIGSTOP) }, 0);
        Self(pid)
    }
}
impl Drop for PausedPulse {
    fn drop(&mut self) {
        assert_eq!(unsafe { libc::kill(self.0, libc::SIGCONT) }, 0);
    }
}
fn child_pid(output: &str) -> u32 {
    let streams: Vec<serde_json::Value> =
        serde_json::from_slice(&pactl(&["--format=json", "list", "sink-inputs"])).unwrap();
    let client = streams
        .iter()
        .find(|row| row["properties"]["node.name"] == format!("{output}_playback"))
        .unwrap()["client"]
        .clone();
    let client = client
        .as_u64()
        .or_else(|| client.as_str().and_then(|value| value.parse().ok()))
        .unwrap();
    let clients: Vec<serde_json::Value> =
        serde_json::from_slice(&pactl(&["--format=json", "list", "clients"])).unwrap();
    clients
        .iter()
        .find(|row| row["index"].as_u64() == Some(client))
        .unwrap()["properties"]["pipewire.sec.pid"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap()
}
#[test]
#[ignore = "requires tests/private_audio.py; pauses only its owned Pulse process"]
fn blocked_audio_server_keeps_recovery_records_without_delaying_worker_stop() {
    let root = private_root();
    let mut job = start_job(root.path(), "logilux_qa_baseline", [0.; 10], owner()).unwrap();
    let output = job.status().output;
    let child = child_pid(&output);
    let pause = PausedPulse::new();
    let start = Instant::now();
    let stopped = job.stop();
    assert!(
        start.elapsed() < Duration::from_secs(1),
        "Stop took {:?}",
        start.elapsed()
    );
    assert_eq!(stopped.phase, "Failed");
    assert!(stopped.error.is_some());
    assert!(!Path::new(&format!("/proc/{child}")).exists());
    assert!(fs::read_dir(root.path()).unwrap().any(|entry| {
        entry
            .unwrap()
            .path()
            .extension()
            .is_some_and(|ext| ext == "owner")
    }));
    drop(pause);
    logilux::playback::recover_orphans(root.path()).unwrap();
    assert!(
        !audio::sinks()
            .unwrap()
            .iter()
            .any(|sink| sink.name == output)
    );
    assert!(!fs::read_dir(root.path()).unwrap().any(|entry| {
        entry
            .unwrap()
            .path()
            .extension()
            .is_some_and(|ext| ext == "fifo" || ext == "owner")
    }));
}

#[test]
#[ignore = "requires tests/private_audio.py; pauses only its owned Pulse process"]
fn playback_reports_monitor_error_while_cleanup_is_still_running() {
    let root = private_root();
    let mut job = start_job(root.path(), "logilux_qa_baseline", [0.; 10], owner()).unwrap();
    let pause = PausedPulse::new();
    let deadline = Instant::now() + Duration::from_secs(3);
    let during_cleanup = loop {
        let status = job.status();
        if status.phase == "Stopping" {
            break status;
        }
        assert_eq!(status.phase, "Running", "{status:?}");
        assert!(Instant::now() < deadline, "{status:?}");
        std::thread::sleep(Duration::from_millis(5));
    };
    drop(pause);
    let stopped = job.stop();
    assert_eq!(stopped.phase, "Stopped", "{stopped:?}");
    assert!(
        !audio::sinks()
            .unwrap()
            .iter()
            .any(|sink| sink.name == stopped.output)
    );
    assert_eq!(
        during_cleanup.error.as_deref(),
        Some("Playback output check timed out")
    );
    assert!(
        stopped
            .error
            .unwrap()
            .contains("Playback output check timed out")
    );
}

#[test]
#[ignore = "requires tests/private_audio.py; delays one private playback inventory at a time"]
fn playback_survives_single_monitor_timeouts_on_the_same_export() {
    let private = private_root();
    if let Some(directory) = std::env::var_os("LOGILUX_QA_MONITOR_STATE") {
        let directory = std::path::PathBuf::from(directory);
        assert!(directory.starts_with(std::env::var("XDG_RUNTIME_DIR").unwrap()));
        let mut gains = [0.; 10];
        gains[5] = 6.;
        let mut job = start_job(private.path(), "logilux_qa_baseline", gains, owner()).unwrap();
        let initial = job.status();
        let helper = child_pid(&initial.output);
        let tone = directory.join("tone.f32");
        let period: Vec<_> = (0..48)
            .flat_map(|sample| {
                let value = 0.08 * (std::f32::consts::TAU * sample as f32 / 48.).sin();
                [value.to_le_bytes(); 2].into_iter().flatten()
            })
            .collect();
        fs::write(&tone, period.repeat(8000)).unwrap();
        let player = Command::new("pacat")
            .args([
                "--playback",
                "--raw",
                "--format=float32le",
                "--rate=48000",
                "--channels=2",
                "--channel-map=front-left,front-right",
                "--device",
                &initial.output,
            ])
            .arg(tone)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let _player = Children(vec![player]);
        let wait_for = |condition: &dyn Fn(&logilux::playback::PlaybackStatus) -> bool| {
            let deadline = Instant::now() + Duration::from_secs(3);
            loop {
                let status = job.status();
                assert_eq!(status.phase, "Running", "{status:?}");
                assert_eq!(status.output, initial.output);
                assert_eq!(status.owner, initial.owner);
                assert_eq!(status.gains, gains);
                if condition(&status) {
                    break status;
                }
                assert!(Instant::now() < deadline, "{status:?}");
                std::thread::sleep(Duration::from_millis(10));
            }
        };
        wait_for(&|status| status.peak > 0.12);
        for marker in ["first", "second"] {
            let delayed = directory.join("delayed");
            let checked = directory.join("checked");
            fs::write(directory.join("delay-once"), marker).unwrap();
            let active =
                wait_for(&|_| fs::read_to_string(&delayed).is_ok_and(|value| value == marker));
            wait_for(&|status| {
                fs::read_to_string(&checked).is_ok_and(|value| value == marker)
                    && status.frames >= active.frames + 24000
                    && status.peak > 0.12
            });
        }
        // A responsive server can take longer than the ordinary polling
        // interval to enumerate streams. Consecutive slow replies must not
        // cause a false disconnect, and PCM should keep flowing throughout.
        let slow_marker = directory.join("slow-inventory");
        let slow_checks = directory.join("slow-checked");
        fs::write(&slow_marker, "slow").unwrap();
        let started = wait_for(&|_| slow_checks.is_file());
        wait_for(&|status| {
            fs::read_to_string(&slow_checks).is_ok_and(|text| text.lines().count() >= 3)
                && status.frames >= started.frames + 48000
                && status.peak > 0.12
        });
        fs::remove_file(slow_marker).unwrap();
        assert_eq!(child_pid(&initial.output), helper);
        assert_eq!(job.stop().phase, "Stopped");
        return;
    }

    let original = std::env::var_os("PATH").unwrap();
    let real = std::env::split_paths(&original)
        .map(|path| path.join("pactl"))
        .find(|path| path.is_file())
        .unwrap();
    let bin = state(private.path(), "bin");
    let wrapper = bin.join("pactl");
    fs::write(
        &wrapper,
        r#"#!/bin/sh
if [ "$1" = --format=json ] && [ "$2" = list ]; then
  case "$3" in
    sink-inputs)
      if [ -f "$LOGILUX_QA_MONITOR_STATE/delay-once" ]; then
        mv "$LOGILUX_QA_MONITOR_STATE/delay-once" "$LOGILUX_QA_MONITOR_STATE/delayed"
        exec sleep 60
      fi
      if [ -f "$LOGILUX_QA_MONITOR_STATE/slow-inventory" ]; then
        sleep 0.65
        "$LOGILUX_REAL_PACTL" "$@" || exit
        echo checked >> "$LOGILUX_QA_MONITOR_STATE/slow-checked"
        exit
      fi ;;
    clients)
      if [ -f "$LOGILUX_QA_MONITOR_STATE/delayed" ]; then
        "$LOGILUX_REAL_PACTL" "$@" || exit
        cp "$LOGILUX_QA_MONITOR_STATE/delayed" "$LOGILUX_QA_MONITOR_STATE/checked"
        exit
      fi ;;
  esac
fi
exec "$LOGILUX_REAL_PACTL" "$@"
"#,
    )
    .unwrap();
    fs::set_permissions(&wrapper, fs::Permissions::from_mode(0o700)).unwrap();
    let path =
        std::env::join_paths(std::iter::once(bin).chain(std::env::split_paths(&original))).unwrap();
    let child = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "playback_survives_single_monitor_timeouts_on_the_same_export",
            "--ignored",
            "--nocapture",
        ])
        .env("PATH", path)
        .env("LOGILUX_REAL_PACTL", real)
        .env("LOGILUX_QA_MONITOR_STATE", private.path())
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(
        child.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&child.stdout),
        String::from_utf8_lossy(&child.stderr)
    );
}

#[test]
#[ignore = "requires tests/private_audio.py; fault tools affect only the test child"]
fn startup_faults_share_one_deadline_and_preserve_unconfirmed_cleanup() {
    if let Ok(mode) = std::env::var("LOGILUX_PLAYBACK_START_FAULT") {
        let root = std::path::PathBuf::from(std::env::var("LOGILUX_FAULT_STATE").unwrap());
        assert!(root.starts_with(std::env::var("XDG_RUNTIME_DIR").unwrap()));
        let start = Instant::now();
        let result = start_job(&root, "logilux_qa_baseline", [0.; 10], owner());
        let receipt = serde_json::json!({"mode":mode,"elapsed":start.elapsed().as_secs_f64(),"success":result.is_ok(),"error":result.err().map(|error|error.to_string()),"records":fs::read_dir(&root).unwrap().filter(|entry|entry.as_ref().unwrap().path().extension().is_some_and(|ext|ext=="owner")).count()});
        fs::write(
            std::env::var("LOGILUX_FAULT_RECEIPT").unwrap(),
            serde_json::to_vec(&receipt).unwrap(),
        )
        .unwrap();
        return;
    }
    let root = private_root();
    let original = std::env::var_os("PATH").unwrap();
    let real = std::env::split_paths(&original)
        .map(|path| path.join("pactl"))
        .find(|path| path.is_file())
        .unwrap();
    for mode in [
        "lost-ack",
        "stalled-load",
        "stalled-child",
        "missing-helper",
        "mismatched-helper",
        "stalled-cleanup",
    ] {
        if std::env::var("LOGILUX_QA_START_ONLY").is_ok_and(|only| only != mode) {
            continue;
        }
        let directory = state(root.path(), mode);
        let owned = state(&directory, "state");
        let bin = state(&directory, "bin");
        let script = bin.join("pactl");
        fs::write(
            &script,
            r#"#!/bin/sh
if [ "$1" = load-module ]; then
  "$LOGILUX_REAL_PACTL" "$@" || exit
  case "$LOGILUX_PLAYBACK_START_FAULT" in
    lost-ack|stalled-cleanup) printf 'invalid-ack\n'; exit 0 ;;
    stalled-load) sleep 60; exit 0 ;;
  esac
  exit 0
fi
if [ "$1" = unload-module ] && [ "$LOGILUX_PLAYBACK_START_FAULT" = stalled-cleanup ]; then
  sleep 60; exit 0
fi
exec "$LOGILUX_REAL_PACTL" "$@"
"#,
        )
        .unwrap();
        fs::set_permissions(&script, fs::Permissions::from_mode(0o700)).unwrap();
        if mode == "stalled-child" || mode == "mismatched-helper" {
            let script = bin.join("logilux-audio");
            let body = if mode == "mismatched-helper" {
                "#!/bin/sh\nprintf 'READY 0.0.0 1\n'\nexec /bin/sleep 60\n"
            } else {
                "#!/bin/sh\nexec /bin/sleep 60\n"
            };
            fs::write(&script, body).unwrap();
            fs::set_permissions(&script, fs::Permissions::from_mode(0o700)).unwrap();
        }
        let mut path = vec![bin.clone()];
        path.extend(std::env::split_paths(&original));
        let receipt = directory.join("receipt.json");
        let log = fs::File::create(directory.join("child.log")).unwrap();
        let helper = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "startup_faults_share_one_deadline_and_preserve_unconfirmed_cleanup",
                "--ignored",
                "--nocapture",
            ])
            .env("PATH", std::env::join_paths(path).unwrap())
            .env("LOGILUX_REAL_PACTL", &real)
            .env("LOGILUX_PLAYBACK_START_FAULT", mode)
            .env(
                "LOGILUX_QA_PLAYBACK_HELPER",
                if matches!(
                    mode,
                    "stalled-child" | "mismatched-helper" | "missing-helper"
                ) {
                    bin.join("logilux-audio")
                } else {
                    helper_path()
                },
            )
            .env("LOGILUX_FAULT_STATE", &owned)
            .env("LOGILUX_FAULT_RECEIPT", &receipt)
            .stdin(Stdio::null())
            .stdout(Stdio::from(log.try_clone().unwrap()))
            .stderr(Stdio::from(log))
            .spawn()
            .unwrap();
        let mut children = Children(vec![helper]);
        let end = Instant::now() + Duration::from_secs(7);
        loop {
            if let Some(status) = children.0[0].try_wait().unwrap() {
                assert!(
                    status.success(),
                    "{}",
                    fs::read_to_string(directory.join("child.log")).unwrap()
                );
                break;
            }
            assert!(Instant::now() < end, "fault helper did not exit");
            std::thread::sleep(Duration::from_millis(10));
        }
        let receipt: serde_json::Value =
            serde_json::from_slice(&fs::read(receipt).unwrap()).unwrap();
        assert_eq!(receipt["success"], false);
        assert!(receipt["error"].as_str().is_some());
        assert!(
            receipt["elapsed"].as_f64().unwrap() < 5.,
            "startup exceeded5s: {receipt}"
        );
        assert_eq!(
            receipt["records"],
            if mode == "stalled-cleanup" { 1 } else { 0 },
            "{receipt}"
        );
        println!("Actual startup fault: {receipt}");
        logilux::playback::recover_orphans(&owned).unwrap();
        assert!(!fs::read_dir(&owned).unwrap().any(|entry| {
            entry
                .unwrap()
                .path()
                .extension()
                .is_some_and(|ext| ext == "owner" || ext == "fifo")
        }));
    }
}

#[test]
#[ignore = "requires tests/private_audio.py; kills only an owned helper process"]
fn process_crash_stops_playback_and_next_start_recovers_only_its_state() {
    if let Ok(root) = std::env::var("LOGILUX_CRASH_HELPER_STATE") {
        let _private = private_root();
        let root = std::path::PathBuf::from(root);
        assert!(root.starts_with(std::env::var("XDG_RUNTIME_DIR").unwrap()));
        let job = start_job(&root, "logilux_qa_baseline", [0.; 10], owner()).unwrap();
        let output = job.status().output;
        let receipt = serde_json::json!({"pid":child_pid(&output),"output":output});
        let ready = std::path::PathBuf::from(std::env::var("LOGILUX_CRASH_READY").unwrap());
        let pending = ready.with_extension("pending");
        fs::write(&pending, serde_json::to_vec(&receipt).unwrap()).unwrap();
        fs::rename(pending, ready).unwrap();
        loop {
            std::thread::park_timeout(Duration::from_secs(1));
        }
    }
    let root = private_root();
    let crashed = state(root.path(), "crashed");
    let other = state(root.path(), "other");
    let mut other = start_job(&other, "logilux_qa_baseline", [0.; 10], owner()).unwrap();
    let other_output = other.status().output;
    let ready = root.path().join("ready.json");
    let log = root.path().join("helper.log");
    let file = fs::File::create(&log).unwrap();
    let helper = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "process_crash_stops_playback_and_next_start_recovers_only_its_state",
            "--ignored",
            "--nocapture",
        ])
        .env("LOGILUX_CRASH_HELPER_STATE", &crashed)
        .env("LOGILUX_CRASH_READY", &ready)
        .stdin(Stdio::null())
        .stdout(Stdio::from(file.try_clone().unwrap()))
        .stderr(Stdio::from(file))
        .spawn()
        .unwrap();
    let mut children = Children(vec![helper]);
    let end = Instant::now() + Duration::from_secs(6);
    while !ready.exists() {
        assert!(
            children.0[0].try_wait().unwrap().is_none(),
            "{}",
            fs::read_to_string(&log).unwrap()
        );
        assert!(Instant::now() < end, "helper didn't reach readiness");
        std::thread::sleep(Duration::from_millis(10));
    }
    let receipt: serde_json::Value = serde_json::from_slice(&fs::read(&ready).unwrap()).unwrap();
    let pid = receipt["pid"].as_u64().unwrap();
    let output = receipt["output"].as_str().unwrap();
    children.0[0].kill().unwrap();
    children.0[0].wait().unwrap();
    let end = Instant::now() + Duration::from_secs(1);
    loop {
        let status = fs::read_to_string(format!("/proc/{pid}/stat")).unwrap_or_default();
        if status.is_empty()
            || status
                .rsplit_once(") ")
                .is_some_and(|(_, tail)| tail.starts_with('Z'))
        {
            break;
        }
        assert!(
            Instant::now() < end,
            "owned playback child survived process death: {status}"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(
        audio::sinks()
            .unwrap()
            .iter()
            .any(|sink| sink.name == output),
        "crash unexpectedly removed the export before recovery boundary"
    );
    assert!(fs::read_dir(&crashed).unwrap().any(|entry| {
        entry
            .unwrap()
            .path()
            .extension()
            .is_some_and(|ext| ext == "owner")
    }));
    logilux::playback::recover_orphans(&crashed).unwrap();
    logilux::playback::recover_orphans(&crashed).unwrap();
    assert!(
        !audio::sinks()
            .unwrap()
            .iter()
            .any(|sink| sink.name == output)
    );
    assert!(!fs::read_dir(&crashed).unwrap().any(|entry| {
        entry
            .unwrap()
            .path()
            .extension()
            .is_some_and(|ext| ext == "fifo" || ext == "owner")
    }));
    assert_eq!(other.status().phase, "Running");
    assert!(
        audio::sinks()
            .unwrap()
            .iter()
            .any(|sink| sink.name == other_output)
    );
    assert!(other.stop().error.is_none());
}

#[test]
#[ignore = "requires tests/private_audio.py; pauses only this job's playback child"]
fn blocked_playback_child_is_reaped_without_stranding_export() {
    let root = private_root();
    let mut job = start_job(root.path(), "logilux_qa_baseline", [0.; 10], owner()).unwrap();
    let output = job.status().output;
    let child = child_pid(&output);
    let status = fs::read_to_string(format!("/proc/{child}/stat")).unwrap();
    let parent: u32 = status
        .rsplit_once(") ")
        .unwrap()
        .1
        .split_whitespace()
        .nth(1)
        .unwrap()
        .parse()
        .unwrap();
    assert_eq!(parent, std::process::id());
    assert_eq!(
        fs::read_link(format!("/proc/{child}/exe")).unwrap(),
        fs::canonicalize(helper_path()).unwrap()
    );
    let argv = fs::read(format!("/proc/{child}/cmdline")).unwrap();
    assert!(
        argv.windows(output.len())
            .any(|bytes| bytes == output.as_bytes())
    );
    assert_eq!(unsafe { libc::kill(child as i32, libc::SIGSTOP) }, 0);
    let producer = Command::new("pacat")
        .args([
            "--playback",
            "--raw",
            "--format=float32le",
            "--rate=48000",
            "--channels=2",
            "--property=node.dont-fallback=true",
            "--property=node.dont-reconnect=true",
            "--property=node.dont-move=true",
            "--property=node.follow-default-target=false",
            "--device",
            &output,
            "/dev/zero",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let _children = Children(vec![producer]);
    let end = Instant::now() + Duration::from_secs(2);
    loop {
        let before = job.status();
        assert_eq!(before.phase, "Running", "{before:?}");
        std::thread::sleep(Duration::from_millis(100));
        if before.frames > 0 && job.status().frames == before.frames {
            break;
        }
        assert!(
            Instant::now() < end,
            "playback never reached blocked output: {:?}",
            job.status()
        );
    }
    let start = Instant::now();
    let stopped = job.stop();
    assert!(start.elapsed() < Duration::from_secs(1));
    assert_eq!(stopped.phase, "Stopped");
    assert!(stopped.error.is_none(), "{stopped:?}");
    assert!(!Path::new(&format!("/proc/{child}")).exists());
    assert!(
        !audio::sinks()
            .unwrap()
            .iter()
            .any(|sink| sink.name == output)
    );
    assert!(!fs::read_dir(root.path()).unwrap().any(|entry| {
        entry
            .unwrap()
            .path()
            .extension()
            .is_some_and(|ext| ext == "fifo" || ext == "owner")
    }));
}
