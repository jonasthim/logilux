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
fn private_audio() {
    assert_eq!(std::env::var("LOGILUX_PRIVATE_AUDIO").as_deref(), Ok("1"));
    let runtime = std::env::var("XDG_RUNTIME_DIR").unwrap();
    assert!(runtime.starts_with("/tmp/logilux-audio-qa-"));
    let graph = Command::new("pw-dump").output().unwrap();
    assert!(graph.status.success());
    let rows: Vec<serde_json::Value> = serde_json::from_slice(&graph.stdout).unwrap();
    assert!(
        !rows
            .iter()
            .any(|r| r["type"] == "PipeWire:Interface:Device")
    );
}
fn raw_player(target: &str) -> Command {
    let mut command = Command::new("pacat");
    command
        .args([
            "--playback",
            "--raw",
            "--format=float32le",
            "--rate=48000",
            "--channels=1",
            "--latency-msec=10",
            "--device",
            target,
            "--property=node.dont-fallback=true",
            "--property=node.dont-reconnect=true",
        ])
        .stdin(Stdio::piped())
        .stderr(Stdio::null());
    command
}
fn raw_recorder(target: &str) -> Command {
    let mut command = Command::new("parec");
    command
        .args([
            "--raw",
            "--format=float32le",
            "--rate=48000",
            "--channels=1",
            "--latency-msec=10",
            "--device",
            target,
            "--property=node.dont-fallback=true",
            "--property=node.dont-reconnect=true",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    command
}
fn native_child(daemon: u32, mode: &str) -> String {
    let expected = std::fs::canonicalize(env!("CARGO_BIN_EXE_logilux-audio")).unwrap();
    let mut ids = std::collections::BTreeSet::new();
    for task in std::fs::read_dir(format!("/proc/{daemon}/task")).unwrap() {
        let task = task.unwrap();
        let children = std::fs::read_to_string(task.path().join("children")).unwrap_or_default();
        ids.extend(children.split_whitespace().map(str::to_owned));
    }
    let mut matching = ids.into_iter().filter(|pid| {
        std::fs::read_link(format!("/proc/{pid}/exe")).is_ok_and(|exe| exe == expected)
            && std::fs::read(format!("/proc/{pid}/cmdline"))
                .is_ok_and(|args| args.split(|b| *b == 0).nth(1) == Some(mode.as_bytes()))
    });
    let result = matching
        .next()
        .unwrap_or_else(|| panic!("owned native {mode} child"));
    assert!(
        matching.next().is_none(),
        "ambiguous native {mode} children"
    );
    result
}
fn capture_child(daemon: u32) -> String {
    native_child(daemon, "capture")
}

fn source_identity(name: &str, pid: &str) -> (u64, u64) {
    let output = Command::new("pw-dump").output().unwrap();
    assert!(output.status.success());
    let rows: Vec<serde_json::Value> = serde_json::from_slice(&output.stdout).unwrap();
    let number = |v: &serde_json::Value| v.as_u64().or_else(|| v.as_str()?.parse().ok()).unwrap();
    let node = rows
        .iter()
        .find(|r| r["type"] == "PipeWire:Interface:Node" && r["info"]["props"]["node.name"] == name)
        .unwrap();
    let client = rows
        .iter()
        .find(|r| {
            r["type"] == "PipeWire:Interface:Client"
                && number(&r["id"]) == number(&node["info"]["props"]["client.id"])
        })
        .unwrap();
    assert_eq!(
        number(&client["info"]["props"]["pipewire.sec.pid"]),
        pid.parse::<u64>().unwrap()
    );
    (
        number(&node["id"]),
        number(&node["info"]["props"]["object.serial"]),
    )
}
fn source_absent(name: &str) {
    let end = Instant::now() + Duration::from_secs(1);
    loop {
        let graph = Command::new("pw-dump").output().unwrap();
        assert!(graph.status.success());
        let rows: Vec<serde_json::Value> = serde_json::from_slice(&graph.stdout).unwrap();
        if !rows.iter().any(|r| {
            r["type"] == "PipeWire:Interface:Node" && r["info"]["props"]["node.name"] == name
        }) {
            return;
        }
        assert!(
            Instant::now() < end,
            "native microphone source survived its owner"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

struct Resources {
    module: Option<String>,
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
#[test]
#[ignore = "requires tests/private_audio.py --wireplumber-eq-leases and the built LADSPA module"]
fn service_applies_saved_microphone_profiles_on_the_original_input() {
    for (graph_rate, source_rate) in [
        (16000, 16000),
        (22050, 22050),
        (24000, 24000),
        (32000, 32000),
        (44100, 44100),
        (48000, 48000),
        (88200, 88200),
        (96000, 96000),
        (176400, 176400),
        (192000, 192000),
        (48000, 96000),
    ] {
        let _clock = PrivateGraphRate::set(graph_rate);
        for channels in [1, 2] {
            verify_microphone_service_route(MicrophoneRoute::Direct, source_rate, channels);
        }
    }
    let _clock = PrivateGraphRate::set(12000);
    verify_microphone_service_route(MicrophoneRoute::VirtualUnsupportedClock, 48000, 1);
}

struct PrivateGraphRate;

impl PrivateGraphRate {
    fn set(rate: u32) -> Self {
        private_audio();
        assert!(Self::write(rate));
        Self
    }

    fn write(rate: u32) -> bool {
        Command::new("pw-metadata")
            .args(["-n", "settings", "0", "clock.force-rate", &rate.to_string()])
            .output()
            .is_ok_and(|output| output.status.success())
    }
}

impl Drop for PrivateGraphRate {
    fn drop(&mut self) {
        let reset = Self::write(0);
        if !std::thread::panicking() {
            assert!(reset, "private clock could not be restored");
        }
    }
}

#[test]
#[ignore = "requires tests/private_audio.py without the direct audio component"]
fn service_explains_virtual_microphone_when_direct_policy_is_missing() {
    verify_microphone_service_route(MicrophoneRoute::VirtualWithoutPolicy, 48000, 1);
}

#[derive(Clone, Copy)]
enum MicrophoneRoute {
    Direct,
    VirtualWithoutPolicy,
    VirtualUnsupportedClock,
}

fn private_server_supports_direct_microphone() -> bool {
    let graph = Command::new("pw-dump").output().unwrap();
    assert!(graph.status.success());
    let objects: Vec<serde_json::Value> = serde_json::from_slice(&graph.stdout).unwrap();
    let core = objects
        .iter()
        .find(|object| object["type"] == "PipeWire:Interface:Core")
        .expect("private PipeWire core");
    let version = core["info"]["version"].as_str().expect("server version");
    let version: Vec<u32> = version
        .split('-')
        .next()
        .unwrap()
        .split('.')
        .map(|part| part.parse().expect("numeric server version"))
        .collect();
    matches!(version.as_slice(), [1, minor, _] if *minor >= 6)
}

fn verify_microphone_service_route(route: MicrophoneRoute, rate: u32, channels: u8) {
    let direct = matches!(route, MicrophoneRoute::Direct);
    let policy_missing = matches!(route, MicrophoneRoute::VirtualWithoutPolicy);
    assert_eq!(
        std::env::var("LOGILUX_PRIVATE_EQ_LEASES").as_deref() == Ok("1"),
        !policy_missing
    );
    private_audio();
    // The component can supply its own readback on early PipeWire 1.6.
    let suggest_policy_setup = policy_missing && private_server_supports_direct_microphone();
    use logilux::{
        client::Client,
        model::{DeviceSettings, Profile},
        protocol::{Request, Response},
    };
    use std::os::unix::fs::PermissionsExt;

    let runtime = std::env::var("XDG_RUNTIME_DIR").unwrap();
    let fifo = format!("{runtime}/service-microphone.fifo");
    let source = "logilux_service_input_fixture";
    let module = pactl(&[
        "load-module",
        "module-pipe-source",
        &format!("source_name={source}"),
        &format!("file={fifo}"),
        &format!("rate={rate}"),
        &format!("channels={channels}"),
        if channels == 1 {
            "channel_map=mono"
        } else {
            "channel_map=front-left,front-right"
        },
        "source_properties=priority.session=-200 media.class=Audio/Source",
    ]);
    let verify_live = direct && matches!((rate, channels), (44100, 1) | (48000, 2));
    let mut writer = if verify_live {
        let mut command = Command::new("python3");
        command.args([
            "-c",
            r#"
import random, struct, sys
rate, channels = map(int, sys.argv[2:])
noise = random.Random(21)
block = b''.join(struct.pack('<h', noise.randint(-650, 650)) * channels for _ in range(rate * 2))
with open(sys.argv[1], 'wb', buffering=0) as out:
    while True:
        out.write(block)
"#,
            &fifo,
            &rate.to_string(),
            &channels.to_string(),
        ]);
        command
    } else {
        let mut command = Command::new("dd");
        command.arg("if=/dev/zero").arg(format!("of={fifo}"));
        command
    };
    let _audio = Resources {
        module: Some(module),
        children: vec![
            writer
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .unwrap(),
        ],
    };
    let source_names = || {
        let rows: Vec<serde_json::Value> =
            serde_json::from_str(&pactl(&["--format=json", "list", "sources"])).unwrap();
        let mut names: Vec<_> = rows
            .iter()
            .map(|row| row["name"].as_str().unwrap().to_owned())
            .collect();
        names.sort();
        names
    };
    let before = source_names();
    assert!(before.iter().any(|name| name == source));
    let sources: Vec<serde_json::Value> =
        serde_json::from_str(&pactl(&["--format=json", "list", "sources"])).unwrap();
    let selected = sources.iter().find(|row| row["name"] == source).unwrap();
    assert!(
        selected["sample_specification"]
            .as_str()
            .unwrap()
            .ends_with(&format!(" {rate}Hz"))
    );

    let state = tempfile::Builder::new()
        .permissions(std::fs::Permissions::from_mode(0o700))
        .tempdir()
        .unwrap();
    let daemon = Daemon {
        child: Command::new(env!("CARGO_BIN_EXE_logilux"))
            .args(["daemon", "--state-dir"])
            .arg(state.path())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap(),
        state: state.path().into(),
    };
    let client = Client::new(state.path());
    let deadline = Instant::now() + Duration::from_secs(5);
    while client.request(Request::Snapshot).is_err() {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(20));
    }
    let device_id = "synthetic";
    let mut original = Profile::new("Original microphone").unwrap();
    let mut bypassed = DeviceSettings::default();
    bypassed.voice.bypass = true;
    bypassed.voice.character = logilux::dsp::character::CharacterVoice::Giant;
    original.devices.insert(device_id.into(), bypassed);
    let mut edited = Profile::new("Edited microphone").unwrap();
    let mut settings = DeviceSettings::default();
    settings.voice.character = logilux::dsp::character::CharacterVoice::Robot;
    edited.devices.insert(device_id.into(), settings);
    for profile in [&original, &edited] {
        client
            .request(Request::SaveProfile {
                profile: profile.clone(),
                expected_revision: 0,
            })
            .unwrap();
    }
    let status = |response| match response {
        Response::Snapshot(snapshot) => snapshot.voice,
        Response::MicrophoneRestarted(status) | Response::MicrophoneStatus(status) => status,
        _ => panic!("expected microphone status"),
    };
    // WirePlumber 0.4 can prefer the monitor over the low-priority source.
    let default_before = (!direct).then(|| pactl(&["get-default-source"]));
    let active = status(
        client
            .request(Request::StartMicrophone {
                source: source.into(),
                profile_id: original.id,
                device_id: device_id.into(),
                expected_revision: 1,
            })
            .unwrap(),
    );
    assert_eq!(
        active.in_place, direct,
        "{rate} Hz, {channels} channels: {active:?}"
    );
    assert!(active.effects_bypassed);
    assert_eq!(
        active.applied_character,
        Some(logilux::dsp::character::CharacterVoice::Off)
    );
    assert_eq!(active.started_without_direct_policy, suggest_policy_setup);
    let active_settings = active.settings.as_ref().unwrap();
    assert_eq!(active_settings.profile_id, original.id);
    assert_eq!(active_settings.device_id, device_id);
    assert!(!active_settings.update_pending);

    let mut pending_profile = original.clone();
    pending_profile.revision = 1;
    pending_profile
        .devices
        .get_mut(device_id)
        .unwrap()
        .voice
        .bypass = false;
    let pending = status(
        client
            .request(Request::SaveProfile {
                profile: pending_profile,
                expected_revision: 1,
            })
            .unwrap(),
    );
    assert!(pending.effects_bypassed);
    assert_eq!(pending.applied_character, active.applied_character);
    assert!(pending.settings.unwrap().update_pending);
    let reopened = status(
        Client::new(state.path())
            .request(Request::Snapshot)
            .unwrap(),
    );
    assert!(reopened.settings.unwrap().update_pending);
    if let Some(default_before) = default_before {
        assert!(active.output.starts_with("logilux_microphone_"));
        assert!(source_names().contains(&active.output));
        let policy_update = Instant::now() + Duration::from_millis(500);
        while Instant::now() < policy_update {
            assert_eq!(
                pactl(&["get-default-source"]),
                default_before,
                "the optional Logilux input must not win automatic default selection"
            );
            std::thread::sleep(Duration::from_millis(25));
        }
        let stopped = status(client.request(Request::StopMicrophone).unwrap());
        assert_eq!(stopped.phase, "Stopped");
        assert_eq!(stopped.started_without_direct_policy, suggest_policy_setup);
        assert!(stopped.error.is_none());
        assert!(stopped.settings.is_none());
        assert_eq!(source_names(), before);
        assert_eq!(pactl(&["get-default-source"]), default_before);
        return;
    }
    assert_eq!(active.phase, "Waiting for audio");
    assert_eq!(active.output, source);
    assert_eq!(source_names(), before);
    let lease = native_child(daemon.child.id(), "start-mic");
    let updated = status(
        client
            .request(Request::RestartMicrophone {
                source: source.into(),
                profile_id: edited.id,
                device_id: device_id.into(),
                expected_revision: 1,
            })
            .unwrap(),
    );
    assert_eq!(updated.phase, "Waiting for audio");
    assert!(updated.in_place);
    assert!(!updated.effects_bypassed);
    assert_eq!(
        updated.applied_character,
        Some(logilux::dsp::character::CharacterVoice::Robot)
    );
    let active_settings = updated.settings.as_ref().unwrap();
    assert_eq!(active_settings.profile_id, edited.id);
    assert!(!active_settings.update_pending);
    assert_eq!(updated.output, source);
    assert_eq!(native_child(daemon.child.id(), "start-mic"), lease);
    assert_eq!(source_names(), before);

    let wait_for_phase = |expected| {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let current = status(client.request(Request::Snapshot).unwrap());
            if current.phase == expected {
                assert_eq!(current.output, source);
                assert_eq!(current.applied_character, updated.applied_character);
                assert_eq!(native_child(daemon.child.id(), "start-mic"), lease);
                return;
            }
            assert!(
                current.error.is_none() && Instant::now() < deadline,
                "{current:?}"
            );
            std::thread::sleep(Duration::from_millis(25));
        }
    };
    {
        let _recorder = Resources {
            module: None,
            children: vec![
                Command::new("parec")
                    .args(["--raw", "--device", source])
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
                    .unwrap(),
            ],
        };
        wait_for_phase("Processing");
    }
    wait_for_phase("Waiting for audio");
    assert!(
        client
            .request(Request::RestartMicrophone {
                source: "missing-microphone".into(),
                profile_id: original.id,
                device_id: device_id.into(),
                expected_revision: 2,
            })
            .is_err()
    );
    let current = status(client.request(Request::Snapshot).unwrap());
    assert_eq!(current.output, source);
    assert!(!current.effects_bypassed);
    assert_eq!(current.applied_character, updated.applied_character);
    if verify_live {
        verify_cleanup_live_edits(&client, source, device_id, &lease, daemon.child.id());
    }
    let mut profile = Profile::new("Microphone effects off").unwrap();
    let mut cleanup = logilux::dsp::bluevoice::presets()[0].settings.clone();
    cleanup.high_pass_filter.enabled = false;
    cleanup.multi_band_eq.enabled = false;
    cleanup.noise_reduction.enabled = false;
    cleanup.gating_compressor.noise_gate_enabled = false;
    cleanup.gating_compressor.compressor_enabled = false;
    cleanup.de_popper.enabled = false;
    cleanup.de_esser.enabled = false;
    cleanup.hard_limiter.enabled = false;
    let mut settings = DeviceSettings::default();
    settings.voice.blue_voice = Some(cleanup);
    profile.devices.insert(device_id.into(), settings);
    client
        .request(Request::SaveProfile {
            profile: profile.clone(),
            expected_revision: 0,
        })
        .unwrap();
    let dry = status(
        client
            .request(Request::RestartMicrophone {
                source: source.into(),
                profile_id: profile.id,
                device_id: device_id.into(),
                expected_revision: 1,
            })
            .unwrap(),
    );
    assert!(dry.effects_bypassed, "{dry:?}");
    assert_eq!(
        dry.applied_character,
        Some(logilux::dsp::character::CharacterVoice::Off)
    );
    assert!(dry.in_place);
    assert_eq!(dry.output, source);
    assert_eq!(native_child(daemon.child.id(), "start-mic"), lease);
    let stopped = status(
        client
            .request(Request::DeleteProfile { id: profile.id })
            .unwrap(),
    );
    assert_eq!(stopped.phase, "Stopped");
    assert!(stopped.error.is_none());
    assert!(stopped.applied_character.is_none());
    assert!(!std::path::Path::new(&format!("/proc/{lease}")).exists());
    assert_eq!(source_names(), before);
}

fn verify_cleanup_live_edits(
    client: &logilux::client::Client,
    source: &str,
    device_id: &str,
    lease: &str,
    daemon: u32,
) {
    use logilux::{
        model::{DeviceSettings, Profile},
        protocol::{Request, Response},
    };
    let mut profile = Profile::new("Live microphone cleanup").unwrap();
    let mut cleanup = logilux::dsp::bluevoice::presets()[0].settings.clone();
    cleanup.high_pass_filter.enabled = false;
    cleanup.multi_band_eq.enabled = false;
    cleanup.noise_reduction.enabled = true;
    cleanup.noise_reduction.max_attenuation = -10.;
    cleanup.noise_reduction.sensitivity = 15.;
    cleanup.gating_compressor.noise_gate_enabled = false;
    cleanup.gating_compressor.compressor_enabled = false;
    cleanup.de_popper.enabled = false;
    cleanup.de_esser.enabled = false;
    cleanup.hard_limiter.enabled = false;
    let mut settings = DeviceSettings::default();
    settings.voice.blue_voice = Some(cleanup);
    profile.devices.insert(device_id.into(), settings);
    let save = |profile: &Profile, revision| {
        client
            .request(Request::SaveProfile {
                profile: profile.clone(),
                expected_revision: revision,
            })
            .unwrap();
    };
    let profile_id = profile.id;
    let restart = |revision| {
        let Response::MicrophoneRestarted(status) = client
            .request(Request::RestartMicrophone {
                source: source.into(),
                profile_id,
                device_id: device_id.into(),
                expected_revision: revision,
            })
            .unwrap()
        else {
            panic!("expected microphone restart")
        };
        assert!(status.in_place && status.error.is_none(), "{status:?}");
        assert_eq!(status.output, source);
        assert_eq!(native_child(daemon, "start-mic"), lease);
        status
    };
    save(&profile, 0);
    restart(1);
    let recording = tempfile::NamedTempFile::new().unwrap();
    let mut capture = raw_recorder(source);
    let mut recorder = Resources {
        module: None,
        children: vec![capture.stdout(recording.reopen().unwrap()).spawn().unwrap()],
    };
    std::thread::sleep(Duration::from_secs(2));
    let before = recording.as_file().metadata().unwrap().len() as usize / 4;
    assert!(before > 48000, "recording did not receive enough audio");
    profile.revision = 1;
    profile
        .devices
        .get_mut(device_id)
        .unwrap()
        .voice
        .blue_voice
        .as_mut()
        .unwrap()
        .noise_reduction
        .max_attenuation = -20.;
    save(&profile, 1);
    restart(2);
    let after = recording.as_file().metadata().unwrap().len() as usize / 4;
    std::thread::sleep(Duration::from_secs(1));
    recorder.children[0].kill().unwrap();
    recorder.children[0].wait().unwrap();
    let bytes = std::fs::read(recording.path()).unwrap();
    let pcm = bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|sample| f32::from_le_bytes(*sample))
        .collect::<Vec<_>>();
    let rms = |samples: &[f32]| {
        (samples.iter().map(|x| x * x).sum::<f32>() / samples.len() as f32).sqrt()
    };
    assert!(pcm.len() > after + 24000);
    let baseline = rms(&pcm[before - 24000..before - 4800]);
    let updated = rms(&pcm[after + 4800..after + 24000]);
    let window = &pcm[before - 4800..after + 4800];
    let silence = window.windows(720).any(|samples| rms(samples) < 0.00001);
    eprintln!(
        "live noise attenuation PCM: before={baseline}, after={updated}, update_frames={}, silent_window={silence}",
        after - before
    );
    assert!(baseline > 0.0005 && updated > 0.0001 && updated < baseline * 0.90);
    assert!(!silence, "live noise attenuation discarded buffered audio");

    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let Response::Snapshot(snapshot) = client.request(Request::Snapshot).unwrap() else {
            panic!("expected microphone snapshot");
        };
        assert_eq!(snapshot.voice.output, source);
        assert!(snapshot.voice.error.is_none());
        if snapshot.voice.phase == "Waiting for audio" {
            break;
        }
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(25));
    }
    let next_recording = tempfile::NamedTempFile::new().unwrap();
    let mut capture = raw_recorder(source);
    let mut next = Resources {
        module: None,
        children: vec![
            capture
                .stdout(next_recording.reopen().unwrap())
                .spawn()
                .unwrap(),
        ],
    };
    std::thread::sleep(Duration::from_secs(2));
    let bytes = std::fs::read(next_recording.path()).unwrap();
    let pcm = bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|sample| f32::from_le_bytes(*sample))
        .collect::<Vec<_>>();
    assert!(pcm.len() > 24000);
    let reopened = rms(&pcm[pcm.len() - 24000..]);
    eprintln!("reattached microphone RMS: {reopened}");
    assert!(
        reopened > 0.0001 && reopened < baseline * 0.95,
        "live attenuation was lost when the input reopened"
    );
    assert_eq!(native_child(daemon, "start-mic"), lease);

    // Enable a flat EQ first, then edit its frequency, gain and Q through
    // the same saved-profile route while the second recorder remains open.
    profile.revision = 2;
    let eq = &mut profile
        .devices
        .get_mut(device_id)
        .unwrap()
        .voice
        .blue_voice
        .as_mut()
        .unwrap()
        .multi_band_eq;
    eq.enabled = true;
    eq.low_band_filter.gain = 0.;
    eq.mid_band_filter.gain = 0.;
    eq.high_band_filter.gain = 0.;
    save(&profile, 2);
    restart(3);
    std::thread::sleep(Duration::from_secs(2));
    let before = next_recording.as_file().metadata().unwrap().len() as usize / 4;
    profile.revision = 3;
    let eq = &mut profile
        .devices
        .get_mut(device_id)
        .unwrap()
        .voice
        .blue_voice
        .as_mut()
        .unwrap()
        .multi_band_eq;
    eq.low_band_filter = logilux::dsp::bluevoice::EqBand {
        frequency: 180.,
        gain: 6.,
        q: 1.,
    };
    eq.mid_band_filter = logilux::dsp::bluevoice::EqBand {
        frequency: 1250.,
        gain: 6.,
        q: 0.8,
    };
    eq.high_band_filter = logilux::dsp::bluevoice::EqBand {
        frequency: 6500.,
        gain: 8.,
        q: 0.7,
    };
    save(&profile, 3);
    restart(4);
    let after = next_recording.as_file().metadata().unwrap().len() as usize / 4;
    std::thread::sleep(Duration::from_secs(1));
    next.children[0].kill().unwrap();
    next.children[0].wait().unwrap();
    let bytes = std::fs::read(next_recording.path()).unwrap();
    let pcm = bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|sample| f32::from_le_bytes(*sample))
        .collect::<Vec<_>>();
    assert!(pcm.len() > after + 24000 && before > 24000);
    let baseline = rms(&pcm[before - 24000..before - 4800]);
    let updated = rms(&pcm[after + 4800..after + 24000]);
    let silence = pcm[before - 4800..after + 4800]
        .windows(720)
        .any(|samples| rms(samples) < 0.00001);
    eprintln!(
        "live voice EQ PCM: before={baseline}, after={updated}, update_frames={}, silent_window={silence}",
        after - before
    );
    assert!(baseline > 0.0001 && updated > baseline * 1.35);
    assert!(!silence, "live EQ discarded buffered audio");

    // Exercise the transition between an isolated high-pass and dry input
    // on both the 48 kHz native graph and the 44.1 kHz resampled graph. The
    // latter can replace the effect while retaining the selected source.
    profile.revision = 4;
    let cleanup = profile
        .devices
        .get_mut(device_id)
        .unwrap()
        .voice
        .blue_voice
        .as_mut()
        .unwrap();
    cleanup.noise_reduction.enabled = false;
    cleanup.multi_band_eq.enabled = false;
    cleanup.high_pass_filter.enabled = false;
    cleanup.high_pass_filter.frequency = 250.;
    save(&profile, 4);
    assert!(restart(5).effects_bypassed);
    let recording = tempfile::NamedTempFile::new().unwrap();
    let mut recorder = Resources {
        module: None,
        children: vec![
            raw_recorder(source)
                .stdout(recording.reopen().unwrap())
                .spawn()
                .unwrap(),
        ],
    };
    let observe = || {
        let frames = || recording.as_file().metadata().unwrap().len() as usize / 4;
        let start = frames();
        let deadline = Instant::now() + Duration::from_secs(4);
        loop {
            let end = frames();
            // Measure 1.5 seconds of captured PCM even when graph scheduling
            // shifts the first delivery; a stalled recorder still fails.
            if end >= start + 72000 {
                break end;
            }
            assert!(
                Instant::now() < deadline,
                "retained recorder delivered only {} of 72000 frames",
                end.saturating_sub(start)
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    let mut ends = vec![observe()];
    for (revision, enabled) in [(5, true), (6, false)] {
        profile.revision = revision;
        profile
            .devices
            .get_mut(device_id)
            .unwrap()
            .voice
            .blue_voice
            .as_mut()
            .unwrap()
            .high_pass_filter
            .enabled = enabled;
        save(&profile, revision);
        assert_eq!(restart(revision + 1).effects_bypassed, !enabled);
        ends.push(observe());
    }
    recorder.children[0].kill().unwrap();
    recorder.children[0].wait().unwrap();
    let bytes = std::fs::read(recording.path()).unwrap();
    let pcm = bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|sample| f32::from_le_bytes(*sample))
        .collect::<Vec<_>>();
    // Observe the low-frequency content of the same stationary noise source.
    // Cascaded 120 Hz low-pass poles exclude most energy above the cutoff.
    let low_band_rms = |samples: &[f32]| {
        let coefficient = 1. - (-std::f64::consts::TAU * 120. / 48000.).exp();
        let mut poles = [0.; 3];
        let mut energy = 0.;
        for (frame, sample) in samples.iter().enumerate() {
            let mut value = f64::from(*sample);
            for pole in &mut poles {
                *pole += coefficient * (value - *pole);
                value = *pole;
            }
            if frame >= 4800 {
                energy += value * value;
            }
        }
        (energy / (samples.len() - 4800) as f64).sqrt() as f32
    };
    let mut low_band = Vec::new();
    let mut broadband = Vec::new();
    let mut previous = 0;
    for end in ends {
        assert!(
            end >= previous + 48000 && end <= pcm.len(),
            "retained recorder stopped delivering PCM"
        );
        let steady = &pcm[end - 48000..end];
        assert!(steady.iter().all(|sample| sample.is_finite()));
        assert!(
            steady
                .windows(720)
                .step_by(720)
                .all(|window| rms(window) > 0.0001)
        );
        low_band.push(low_band_rms(steady));
        broadband.push(rms(steady));
        previous = end;
    }
    eprintln!("high-pass low-band RMS dry/wet/restored: {low_band:?}; broadband: {broadband:?}");
    assert!(low_band[1] < low_band[0] * 0.7 && low_band[1] < low_band[2] * 0.7);
    assert!((0.75..=1.25).contains(&(low_band[2] / low_band[0])));
    assert!((0.9..=1.1).contains(&(broadband[2] / broadband[0])));

    // Measure a gain-changing saved edit with the current source, recorder,
    // and lease left active. The gain stages retain their own buffered PCM.
    let verify_gain_edit =
        |profile: &mut Profile,
         revision: u64,
         edit: fn(&mut logilux::dsp::bluevoice::BlueVoiceSettings),
         label: &str,
         expected_gain: std::ops::RangeInclusive<f32>| {
            profile.revision = revision;
            save(profile, revision);
            restart(revision + 1);
            let recording = tempfile::NamedTempFile::new().unwrap();
            let mut recorder = Resources {
                module: None,
                children: vec![
                    raw_recorder(source)
                        .stdout(recording.reopen().unwrap())
                        .spawn()
                        .unwrap(),
                ],
            };
            std::thread::sleep(Duration::from_secs(2));
            let before = recording.as_file().metadata().unwrap().len() as usize / 4;
            profile.revision = revision + 1;
            edit(
                profile
                    .devices
                    .get_mut(device_id)
                    .unwrap()
                    .voice
                    .blue_voice
                    .as_mut()
                    .unwrap(),
            );
            save(profile, revision + 1);
            restart(revision + 2);
            let after = recording.as_file().metadata().unwrap().len() as usize / 4;
            std::thread::sleep(Duration::from_secs(1));
            recorder.children[0].kill().unwrap();
            recorder.children[0].wait().unwrap();
            let bytes = std::fs::read(recording.path()).unwrap();
            let pcm = bytes
                .as_chunks::<4>()
                .0
                .iter()
                .map(|sample| f32::from_le_bytes(*sample))
                .collect::<Vec<_>>();
            assert!(before > 24000 && pcm.len() > after + 24000);
            let baseline = rms(&pcm[before - 24000..before - 4800]);
            let updated = rms(&pcm[after + 4800..after + 24000]);
            // A reset limiter has a 160-frame startup delay at 48 kHz. A shorter
            // window detects the resulting dropout even within surrounding noise.
            let continuous = pcm[before - 4800..after + 4800]
                .windows(64)
                .all(|window| rms(window) > 0.0001);
            eprintln!(
                "live {label} PCM: before={baseline}, after={updated}, update_frames={}, continuous={continuous}",
                after - before
            );
            assert!(expected_gain.contains(&(updated / baseline)), "{label}");
            assert!(continuous, "live {label} discarded buffered audio");
        };

    let limiter = &mut profile
        .devices
        .get_mut(device_id)
        .unwrap()
        .voice
        .blue_voice
        .as_mut()
        .unwrap()
        .hard_limiter;
    limiter.enabled = true;
    limiter.attack = 5.;
    limiter.release = 250.;
    limiter.boost = 0.;
    verify_gain_edit(
        &mut profile,
        7,
        |cleanup| {
            cleanup.hard_limiter.attack = 1.;
            cleanup.hard_limiter.release = 60.;
            cleanup.hard_limiter.boost = 6.;
        },
        "limiter",
        1.8..=2.2,
    );

    let cleanup = profile
        .devices
        .get_mut(device_id)
        .unwrap()
        .voice
        .blue_voice
        .as_mut()
        .unwrap();
    cleanup.hard_limiter.enabled = false;
    let dynamics = &mut cleanup.gating_compressor;
    dynamics.noise_gate_enabled = true;
    dynamics.noise_gate_threshold = -80.;
    dynamics.noise_gate_max_attenuation = 0.;
    dynamics.noise_gate_attack = 5.;
    dynamics.noise_gate_release = 200.;
    dynamics.noise_gate_hold_time = 50.;
    dynamics.compressor_enabled = true;
    dynamics.compressor_threshold = 0.;
    dynamics.compressor_ratio = 1.;
    dynamics.compressor_pre_gain = 0.;
    dynamics.compressor_post_gain = 0.;
    dynamics.compressor_attack = 5.;
    dynamics.compressor_release = 130.;
    verify_gain_edit(
        &mut profile,
        9,
        |cleanup| {
            let dynamics = &mut cleanup.gating_compressor;
            dynamics.noise_gate_threshold = -65.;
            dynamics.noise_gate_max_attenuation = -35.;
            dynamics.noise_gate_attack = 1.;
            dynamics.noise_gate_release = 60.;
            dynamics.noise_gate_hold_time = 100.;
            dynamics.compressor_threshold = -6.;
            dynamics.compressor_ratio = 8.;
            dynamics.compressor_pre_gain = 2.;
            dynamics.compressor_post_gain = 4.;
            dynamics.compressor_attack = 1.;
            dynamics.compressor_release = 60.;
        },
        "gate and compressor",
        1.8..=2.2,
    );

    let cleanup = profile
        .devices
        .get_mut(device_id)
        .unwrap()
        .voice
        .blue_voice
        .as_mut()
        .unwrap();
    cleanup.gating_compressor.noise_gate_enabled = false;
    cleanup.gating_compressor.compressor_enabled = false;
    for (band, frequency) in [
        (&mut cleanup.de_popper, 120.),
        (&mut cleanup.de_esser, 4500.),
    ] {
        band.enabled = true;
        band.frequency = frequency;
        band.width = 1.;
        band.max_attenuation = 0.;
        band.attack = 5.;
        band.release = 80.;
        band.threshold = 0.;
    }
    verify_gain_edit(
        &mut profile,
        11,
        |cleanup| {
            for (band, frequency) in [
                (&mut cleanup.de_popper, 500.),
                (&mut cleanup.de_esser, 8000.),
            ] {
                band.frequency = frequency;
                band.width = 0.25;
                band.max_attenuation = -30.;
                band.attack = 1.;
                band.release = 250.;
                band.threshold = -50.;
            }
        },
        "band cleanup",
        0.30..=0.75,
    );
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
    private_audio();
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
        "sink_properties=priority.session=-300",
    ]);
    let _null = Resources {
        module: Some(module),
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
            source: format!("{name}.monitor").into(),
            profile_id: profile.id,
            device_id: "test".into(),
            expected_revision: 1,
        })
        .unwrap()
    else {
        panic!("start")
    };
    let capture = capture_child(daemon.child.id());
    let source = native_child(daemon.child.id(), "source");
    source_identity(&started.voice.output, &source);
    daemon.child.kill().unwrap();
    daemon.child.wait().unwrap();
    let end = Instant::now() + Duration::from_secs(2);
    for child in [&capture, &source] {
        loop {
            let status =
                std::fs::read_to_string(format!("/proc/{child}/status")).unwrap_or_default();
            if status.is_empty()
                || status
                    .lines()
                    .any(|line| line.starts_with("State:") && line.contains("Z (zombie)"))
            {
                break;
            }
            assert!(Instant::now() < end, "audio helper survived daemon death");
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    source_absent(&started.voice.output);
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
    private_audio();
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
        "sink_properties=priority.session=-300",
    ]);
    let _null = Resources {
        module: Some(module),
        children: vec![],
    };
    let t = tempfile::Builder::new()
        .permissions(std::fs::Permissions::from_mode(0o700))
        .tempdir()
        .unwrap();
    let service =
        Service::bind_with_audio_helper(t.path(), env!("CARGO_BIN_EXE_logilux-audio")).unwrap();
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
            source: format!("{name}.monitor").into(),
            profile_id: b.id,
            device_id: "test".into(),
            expected_revision: 1,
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
        if let Some(module) = &self.module {
            let _ = Command::new("pactl")
                .args(["unload-module", module])
                .output();
        }
    }
}
#[test]
#[ignore = "requires running PipeWire; captures synthetic null-sink audio only"]
fn synthetic_pcm_reaches_processed_microphone_and_stop_removes_it() {
    private_audio();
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
            "sink_properties=priority.session=-300",
        ]);
        let mut resources = Resources {
            module: Some(module),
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
        let state = t.path().to_owned();
        let selected = source.clone();
        let settings = config.clone();
        let job = std::thread::spawn(move || {
            VoiceJob::start_with_helper(
                &state,
                &selected,
                &settings,
                std::path::Path::new(env!("CARGO_BIN_EXE_logilux-audio")),
            )
        })
        .join()
        .unwrap()
        .unwrap();
        let output = job.status().output;
        let mut record = raw_recorder(&output).spawn().unwrap();
        let reader = record.stdout.take().unwrap();
        let mut play = raw_player(&name).spawn().unwrap();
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
            reader.take(2 * 48000 * 4).read_to_end(&mut bytes).unwrap();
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
            bytes.len() == 2 * 48000 * 4,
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
        let onset = samples
            .iter()
            .position(|v| v.abs() > 0.01)
            .expect("No synthetic audio reached exported microphone");
        let steady = samples
            .get(onset + 24000..onset + 48000)
            .expect("Less than one second of microphone audio after onset");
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
        let original = magnitude(1000.);
        println!(
            "Actual virtual route {character:?}: onset={onset} samples, {expected_hz:.2}Hz magnitude={expected_magnitude:.5}, original1000Hz={original:.5}"
        );
        if character == logilux::dsp::character::CharacterVoice::Giant {
            assert!(
                expected_magnitude > original * 4.,
                "Expected shifted tone to dominate: {expected_magnitude:.5} at {expected_hz}Hz, {original:.5} at 1000Hz"
            );
        }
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
    private_audio();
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
            "sink_properties=priority.session=-300",
        ]);
        let mut play = raw_player(&name).spawn().unwrap();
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
            module: Some(module),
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
    let mut job = VoiceJob::start_with_helper(
        t.path(),
        &names[0],
        &config,
        std::path::Path::new(env!("CARGO_BIN_EXE_logilux-audio")),
    )
    .unwrap();
    let output = job.status().output;
    let source_pid = native_child(std::process::id(), "source");
    let native_identity = source_identity(&output, &source_pid);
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
    let consumer = raw_recorder(&output)
        .stdout(Stdio::from(file))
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
    assert_eq!(source_identity(&output, &source_pid), native_identity);
    let shifted = VoiceConfig {
        character: CharacterVoice::Giant,
        ..config
    };
    let offset = std::fs::metadata(&captured).unwrap().len();
    job.restart(&names[0], &shifted).unwrap();
    assert_eq!(job.status().output, output);
    assert_eq!(output_node(), identity);
    assert_eq!(source_identity(&output, &source_pid), native_identity);
    wait_segment(&captured, offset, 667.4199, 1000.);
    assert!(resources[0].children[1].try_wait().unwrap().is_none());
    let offset = std::fs::metadata(&captured).unwrap().len();
    job.restart(&names[1], &shifted).unwrap();
    assert_eq!(job.status().input, names[1]);
    assert_eq!(output_node(), identity);
    assert_eq!(source_identity(&output, &source_pid), native_identity);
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

#[test]
#[ignore = "requires running PipeWire; captures synthetic null-sink audio only"]
fn service_restart_tracks_saved_profile_and_preserves_output_on_rejection() {
    private_audio();
    use logilux::{
        client::Client,
        model::{DeviceSettings, Profile},
        protocol::{Request, Response},
    };
    use std::os::unix::fs::PermissionsExt;
    let previous = pactl(&["get-default-source"]);
    let name = format!("logilux_restart_service_{}", uuid::Uuid::new_v4().simple());
    let module = pactl(&[
        "load-module",
        "module-null-sink",
        &format!("sink_name={name}"),
        "rate=48000",
        "channels=1",
        "channel_map=mono",
        "sink_properties=priority.session=-300",
    ]);
    let _null = Resources {
        module: Some(module),
        children: vec![],
    };
    let t = tempfile::Builder::new()
        .permissions(std::fs::Permissions::from_mode(0o700))
        .tempdir()
        .unwrap();
    let capture_bin = t.path().join("capture-bin");
    std::fs::create_dir(&capture_bin).unwrap();
    let installed = capture_bin.join("logilux");
    std::fs::copy(env!("CARGO_BIN_EXE_logilux"), &installed).unwrap();
    std::fs::set_permissions(&installed, std::fs::Permissions::from_mode(0o700)).unwrap();
    let wrapper = capture_bin.join("logilux-audio");
    std::fs::write(&wrapper, "#!/bin/sh\nif [ \"$1\" = capture ] && [ -e \"$LOGILUX_CAPTURE_FAULT\" ]; then exec sleep 30; fi\nexec \"$LOGILUX_REAL_AUDIO\" \"$@\"\n").unwrap();
    std::fs::set_permissions(&wrapper, std::fs::Permissions::from_mode(0o700)).unwrap();
    let fault = t.path().join("capture-not-ready");
    let mut daemon = Daemon {
        child: Command::new(&installed)
            .env("LOGILUX_CAPTURE_FAULT", &fault)
            .env("LOGILUX_REAL_AUDIO", env!("CARGO_BIN_EXE_logilux-audio"))
            .args(["daemon", "--state-dir"])
            .arg(t.path())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap(),
        state: t.path().into(),
    };
    let client = Client::new(t.path());
    let deadline = Instant::now() + Duration::from_secs(5);
    while client.request(Request::Snapshot).is_err() {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(20));
    }
    let mut a = Profile::new("Original voice").unwrap();
    a.devices
        .insert("synthetic".into(), DeviceSettings::default());
    let mut b = a.clone();
    b.id = uuid::Uuid::new_v4();
    b.name = "Replacement voice".into();
    b.devices.get_mut("synthetic").unwrap().voice.character =
        logilux::dsp::character::CharacterVoice::Robot;
    for profile in [&a, &b] {
        client
            .request(Request::SaveProfile {
                profile: profile.clone(),
                expected_revision: 0,
            })
            .unwrap();
    }
    let source = format!("{name}.monitor");
    assert!(
        client
            .request(Request::RestartMicrophone {
                source: source.clone().into(),
                profile_id: a.id,
                device_id: "synthetic".into(),
                expected_revision: 1,
            })
            .is_err()
    );
    let Response::Snapshot(started) = client
        .request(Request::StartMicrophone {
            source: source.clone().into(),
            profile_id: a.id,
            device_id: "synthetic".into(),
            expected_revision: 1,
        })
        .unwrap()
    else {
        panic!("start")
    };
    assert_eq!(
        started.voice.applied_character,
        Some(logilux::dsp::character::CharacterVoice::Off)
    );
    let output = started.voice.output;
    let old_capture = capture_child(daemon.child.id());
    let Response::MicrophoneRestarted(restarted) = client
        .request(Request::RestartMicrophone {
            source: source.clone().into(),
            profile_id: b.id,
            device_id: "synthetic".into(),
            expected_revision: 1,
        })
        .unwrap()
    else {
        panic!("restart")
    };
    assert_eq!(restarted.output, output);
    assert_eq!(restarted.input, source);
    assert_eq!(
        restarted.applied_character,
        Some(logilux::dsp::character::CharacterVoice::Robot)
    );
    assert!(restarted.error.is_none());
    let deadline = Instant::now() + Duration::from_secs(2);
    while std::path::Path::new(&format!("/proc/{old_capture}")).exists() {
        assert!(Instant::now() < deadline, "old capture not reaped");
        std::thread::sleep(Duration::from_millis(10));
    }
    // A selected source can exist while its new capture fails to produce PCM.
    std::fs::write(&fault, []).unwrap();
    assert!(
        client
            .request(Request::RestartMicrophone {
                source: source.clone().into(),
                profile_id: a.id,
                device_id: "synthetic".into(),
                expected_revision: 1,
            })
            .is_err(),
        "unready capture was committed"
    );
    let Response::Snapshot(kept_live) = client.request(Request::Snapshot).unwrap() else {
        panic!("snapshot after rejected capture")
    };
    assert_eq!(kept_live.voice.output, output);
    assert_eq!(
        kept_live.voice.applied_character,
        restarted.applied_character
    );
    assert!(kept_live.voice.error.is_none());
    assert!(kept_live.voice.frames > restarted.frames);
    std::fs::remove_file(&fault).unwrap();
    for (input, profile_id, device_id) in [
        ("missing-logilux-test-input".into(), b.id, "synthetic"),
        (source.clone(), uuid::Uuid::new_v4(), "synthetic"),
        (source.clone(), b.id, "missing-settings"),
    ] {
        assert!(
            client
                .request(Request::RestartMicrophone {
                    source: input.into(),
                    profile_id,
                    device_id: device_id.into(),
                    expected_revision: 1,
                })
                .is_err()
        );
        let Response::Snapshot(snapshot) = client.request(Request::Snapshot).unwrap() else {
            panic!("snapshot")
        };
        assert_eq!(snapshot.voice.output, output);
        assert_eq!(snapshot.voice.input, source);
        assert!(snapshot.voice.error.is_none());
    }
    // Ownership follows the restarted saved profile, not the original or active selection.
    let Response::Snapshot(kept) = client.request(Request::DeleteProfile { id: a.id }).unwrap()
    else {
        panic!("delete original")
    };
    assert_eq!(kept.voice.output, output);
    assert!(
        logilux::audio::sources()
            .unwrap()
            .iter()
            .any(|s| s.name == output)
    );
    let Response::Snapshot(stopped) = client.request(Request::DeleteProfile { id: b.id }).unwrap()
    else {
        panic!("delete replacement")
    };
    assert_eq!(stopped.voice.phase, "Stopped");
    assert!(stopped.voice.applied_character.is_none());
    assert!(
        !logilux::audio::sources()
            .unwrap()
            .iter()
            .any(|s| s.name == output)
    );
    assert!(
        client
            .request(Request::RestartMicrophone {
                source: source.into(),
                profile_id: b.id,
                device_id: "synthetic".into(),
                expected_revision: 1,
            })
            .is_err()
    );
    client.request(Request::Shutdown).unwrap();
    daemon.child.wait().unwrap();
    assert_eq!(pactl(&["get-default-source"]), previous);
}

struct PausedPulse(i32);
#[test]
#[ignore = "requires tests/private_audio.py; faults only the owned native source"]
fn native_source_loss_fails_the_job_and_backpressure_stop_reaps_both_helpers() {
    use std::os::unix::fs::PermissionsExt;
    private_audio();
    for signal in [libc::SIGKILL, libc::SIGSTOP] {
        let state = tempfile::Builder::new()
            .permissions(std::fs::Permissions::from_mode(0o700))
            .tempdir()
            .unwrap();
        let job = VoiceJob::start_with_helper(
            state.path(),
            "logilux_qa_baseline.monitor",
            &VoiceConfig::default(),
            std::path::Path::new(env!("CARGO_BIN_EXE_logilux-audio")),
        )
        .unwrap();
        let output = job.status().output;
        let capture = capture_child(std::process::id());
        let source = native_child(std::process::id(), "source");
        source_identity(&output, &source);
        let end = Instant::now() + Duration::from_secs(2);
        while job.status().frames == 0 {
            assert!(Instant::now() < end, "{:?}", job.status());
            std::thread::sleep(Duration::from_millis(5));
        }
        if signal == libc::SIGKILL {
            // Observe source death even while the raw-input side has no new
            // data; waiting for the next writer attempt would hide this fault.
            assert_eq!(
                unsafe { libc::kill(capture.parse().unwrap(), libc::SIGSTOP) },
                0
            );
            let end = Instant::now() + Duration::from_secs(1);
            let mut last = job.status().frames;
            let mut stable = 0;
            while stable < 4 {
                assert!(Instant::now() < end, "capture did not become idle");
                assert!(!job.is_finished(), "{:?}", job.status());
                std::thread::sleep(Duration::from_millis(10));
                let frames = job.status().frames;
                if frames == last {
                    stable += 1;
                } else {
                    last = frames;
                    stable = 0;
                }
            }
        }
        // The helper was joined to this job by native PID/node identity above.
        assert_eq!(unsafe { libc::kill(source.parse().unwrap(), signal) }, 0);
        let end = Instant::now() + Duration::from_secs(1);
        if signal == libc::SIGKILL {
            while !job.is_finished() {
                assert!(Instant::now() < end, "source death was not observed");
                std::thread::sleep(Duration::from_millis(5));
            }
        } else {
            let mut last = job.status().frames;
            let mut stable = 0;
            while stable < 4 {
                assert!(Instant::now() < end, "source pipe did not backpressure");
                assert!(!job.is_finished(), "{:?}", job.status());
                std::thread::sleep(Duration::from_millis(10));
                let frames = job.status().frames;
                if frames == last {
                    stable += 1;
                } else {
                    last = frames;
                    stable = 0;
                }
            }
        }
        let started = Instant::now();
        let stopped = job.stop();
        let elapsed = started.elapsed();
        assert!(
            elapsed < Duration::from_secs(1),
            "blocked source Stop: {elapsed:?}"
        );
        assert_eq!(
            stopped.error.is_some(),
            signal == libc::SIGKILL,
            "{stopped:?}"
        );
        assert!(!std::path::Path::new(&format!("/proc/{capture}")).exists());
        assert!(!std::path::Path::new(&format!("/proc/{source}")).exists());
        source_absent(&output);
        println!("Native source signal{signal}: worker Stop {elapsed:?}; both children reaped");
    }
}
impl PausedPulse {
    fn new() -> Self {
        let pid: i32 = std::env::var("LOGILUX_PRIVATE_PULSE_PID")
            .unwrap()
            .parse()
            .unwrap();
        let runtime = std::env::var("XDG_RUNTIME_DIR").unwrap();
        let env = std::fs::read(format!("/proc/{pid}/environ")).unwrap();
        assert!(
            env.split(|b| *b == 0)
                .any(|e| e == format!("XDG_RUNTIME_DIR={runtime}").as_bytes())
        );
        assert_eq!(
            std::fs::read_link(format!("/proc/{pid}/exe")).unwrap(),
            std::fs::canonicalize("/usr/bin/pipewire-pulse").unwrap()
        );
        let args = std::fs::read(format!("/proc/{pid}/cmdline")).unwrap();
        assert_eq!(
            args.split(|b| *b == 0).next(),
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
#[test]
#[ignore = "requires tests/private_audio.py; owned legacy module recovery only"]
fn legacy_export_recovery_does_not_depend_on_optional_source_properties() {
    use std::{
        ffi::CString,
        os::unix::{ffi::OsStrExt, fs::PermissionsExt},
    };
    private_audio();
    let runtime = std::env::var("XDG_RUNTIME_DIR").unwrap();
    let root = tempfile::Builder::new()
        .permissions(std::fs::Permissions::from_mode(0o700))
        .tempdir_in(runtime)
        .unwrap();
    let other = tempfile::Builder::new()
        .permissions(std::fs::Permissions::from_mode(0o700))
        .tempdir_in(root.path())
        .unwrap();
    let marker = |state: &std::path::Path, id: &str| {
        let fifo = state.join(format!("microphone-{id}.fifo"));
        let c = CString::new(fifo.as_os_str().as_bytes()).unwrap();
        assert_eq!(unsafe { libc::mkfifo(c.as_ptr(), 0o600) }, 0);
        fifo
    };
    let create = |state: &std::path::Path, prefix: &str, description: &str| {
        let id = uuid::Uuid::new_v4().simple().to_string();
        let name = format!("{prefix}{id}");
        let fifo = marker(state, &id);
        let args = [
            format!("file=\"{}\"", fifo.display()),
            format!("source_name={name}"),
            "format=float32le".into(),
            "rate=48000".into(),
            "channels=1".into(),
            "channel_map=mono".into(),
            format!(
                "source_properties=\"device.description='{description}' priority.session=0 node.virtual=true node.always-process=true\""
            ),
        ];
        let module = pactl(
            &[
                vec!["load-module", "module-pipe-source"],
                args.iter().map(String::as_str).collect(),
            ]
            .concat(),
        );
        (
            name,
            fifo,
            Resources {
                module: Some(module),
                children: vec![],
            },
        )
    };
    let info: serde_json::Value = serde_json::from_str(&pactl(&["--format=json", "info"])).unwrap();
    if info["server_name"] == "PulseAudio (on PipeWire 1.6.2)" {
        // Model a stale FIFO after logout, then a genuinely active old export.
        let inactive = marker(other.path(), &uuid::Uuid::new_v4().simple().to_string());
        logilux::voice::recover_orphans(other.path()).unwrap();
        assert!(!inactive.exists());
        let state = root.keep();
        // The release runs this case in a separate owned session on 1.6.2.
        // Keep its incumbent source selected while the real old export lives.
        let default = pactl(&["get-default-source"]);
        pactl(&["set-default-source", &default]);
        let (source, fifo, mut guard) = create(&state, "logilux_microphone_", "Logilux Microphone");
        // The entire runtime belongs to the outer private session. Leave the
        // live export and its FIFO together until that session shuts down.
        let module = guard.module.take().unwrap();
        let error = logilux::voice::recover_orphans(&state).unwrap_err();
        assert!(error.to_string().contains("sign out"), "{error}");
        assert!(fifo.exists());
        assert!(
            pactl(&["list", "short", "modules"])
                .lines()
                .any(|row| row.split('\t').next() == Some(module.as_str()))
        );
        assert!(
            logilux::audio::sources()
                .unwrap()
                .iter()
                .any(|s| s.name == source)
        );
        assert_eq!(pactl(&["get-default-source"]), default);
        return;
    }
    let (other_name, other_fifo, other_export) =
        create(other.path(), "logilux_microphone_", "Logilux Microphone");
    for (prefix, description) in [
        ("logilux_microphone_", "Logilux Microphone"),
        ("ghub_linux_microphone_", "G HUB Linux Microphone"),
    ] {
        let (name, fifo, mut owned) = create(root.path(), prefix, description);
        let modules = pactl(&["list", "short", "modules"]);
        println!("actual legacy module inventory: {modules}");
        let end = Instant::now() + Duration::from_secs(2);
        while !logilux::audio::sources()
            .unwrap()
            .iter()
            .any(|s| s.name == name)
        {
            assert!(Instant::now() < end);
            std::thread::sleep(Duration::from_millis(5));
        }
        logilux::voice::recover_orphans(root.path()).unwrap();
        // Recovery confirmed removal. The fixture no longer owns that module ID.
        owned.module = None;
        assert!(
            !logilux::audio::sources()
                .unwrap()
                .iter()
                .any(|s| s.name == name),
            "legacy source still advertised after marker cleanup"
        );
        assert!(!fifo.exists());
        assert!(other_fifo.exists());
        assert!(
            logilux::audio::sources()
                .unwrap()
                .iter()
                .any(|s| s.name == other_name)
        );
    }
    let (name, fifo, changed_export) = create(
        root.path(),
        "logilux_microphone_",
        "Manually changed export",
    );
    assert!(logilux::voice::recover_orphans(root.path()).is_err());
    assert!(fifo.exists(), "unknown export lost its marker");
    assert!(
        logilux::audio::sources()
            .unwrap()
            .iter()
            .any(|s| s.name == name)
    );
    assert!(other_fifo.exists());
    drop(changed_export);
    source_absent(&name);
    drop(other_export);
    source_absent(&other_name);
    // The Pulse interface must remain usable by the next microphone operation.
    assert!(!pactl(&["get-default-source"]).is_empty());
}
#[test]
#[ignore = "requires tests/private_audio.py; pauses only its verified owned Pulse server"]
fn blocked_control_server_keeps_voice_stop_bounded_and_removes_native_source() {
    use std::os::unix::fs::PermissionsExt;
    private_audio();
    let runtime = std::env::var("XDG_RUNTIME_DIR").unwrap();
    let state = tempfile::Builder::new()
        .permissions(std::fs::Permissions::from_mode(0o700))
        .tempdir_in(runtime)
        .unwrap();
    let job = VoiceJob::start_with_helper(
        state.path(),
        "logilux_qa_baseline.monitor",
        &VoiceConfig::default(),
        std::path::Path::new(env!("CARGO_BIN_EXE_logilux-audio")),
    )
    .unwrap();
    let output = job.status().output;
    let child = capture_child(std::process::id());
    let source = native_child(std::process::id(), "source");
    let end = Instant::now() + Duration::from_secs(2);
    while job.status().frames == 0 {
        assert!(Instant::now() < end, "{:?}", job.status());
        std::thread::sleep(Duration::from_millis(5));
    }
    let paused = PausedPulse::new();
    let started = Instant::now();
    let stopped = job.stop();
    let elapsed = started.elapsed();
    let reaped = !std::path::Path::new(&format!("/proc/{child}")).exists();
    let source_reaped = !std::path::Path::new(&format!("/proc/{source}")).exists();
    let end = Instant::now() + Duration::from_secs(1);
    loop {
        let graph = Command::new("pw-dump").output().unwrap();
        assert!(graph.status.success());
        let rows: Vec<serde_json::Value> = serde_json::from_slice(&graph.stdout).unwrap();
        if !rows.iter().any(|r| {
            r["type"] == "PipeWire:Interface:Node" && r["info"]["props"]["node.name"] == output
        }) {
            break;
        }
        assert!(
            Instant::now() < end,
            "native source survived Stop with Pulse paused"
        );
    }
    drop(paused);
    assert!(!std::fs::read_dir(state.path()).unwrap().any(|e| {
        e.unwrap()
            .path()
            .extension()
            .is_some_and(|ext| ext == "fifo")
    }));
    assert!(stopped.error.is_none(), "{:?}", stopped.error);
    assert!(reaped && source_reaped, "capture or source survived Stop");
    assert!(
        elapsed < Duration::from_secs(1),
        "voice Stop exceeded1s: {elapsed:?}"
    );
    println!(
        "Voice Stop with blocked control server {elapsed:?}; both native children reaped and source removed"
    );
}
