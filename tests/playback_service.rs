//! Saved-profile playback contract through the actual private socket and database.
use logilux::{
    audio::VolumeTarget,
    client::Client,
    error::Error,
    model::{DeviceSettings, PlaybackLayout, Profile, SurroundRoom},
    playback::{PlaybackStatus, SurroundActivity, SurroundOutput},
    protocol::{Request, Response, Snapshot},
    service::Service,
};
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread::JoinHandle,
};
#[path = "support/associated_audio.rs"]
mod associated_audio;
use associated_audio::{DEVICE_ID, Platform};
static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());
struct AudioChild(std::process::Child);
impl Drop for AudioChild {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
struct RunningService {
    state: tempfile::TempDir,
    platform: Option<Platform>,
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}
impl RunningService {
    fn start() -> Self {
        Self::start_with_helper(Path::new(env!("CARGO_BIN_EXE_logilux-audio")))
    }

    fn start_with_helper(helper: &Path) -> Self {
        let platform =
            (std::env::var("LOGILUX_PRIVATE_AUDIO").as_deref() == Ok("1")).then(Platform::new);
        Self::start_with_platform(helper, platform)
    }

    fn start_with_platform(helper: &Path, platform: Option<Platform>) -> Self {
        let state = tempfile::Builder::new()
            .permissions(fs::Permissions::from_mode(0o700))
            .tempdir()
            .unwrap();
        let server = match &platform {
            Some(platform) => Service::bind_with_platform(
                state.path(),
                helper,
                env!("CARGO_BIN_EXE_logilux"),
                platform.sysfs(),
            )
            .unwrap(),
            None => Service::bind_with_audio_helper(state.path(), helper).unwrap(),
        };
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let worker = std::thread::spawn(move || server.run_until(flag).unwrap());
        Self {
            state,
            platform,
            stop,
            worker: Some(worker),
        }
    }
    fn output(&self) -> &str {
        &self
            .platform
            .as_ref()
            .expect("private associated output")
            .sink
    }
    fn client(&self) -> Client {
        Client::new(self.state.path())
    }
}
impl Drop for RunningService {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(worker) = self.worker.take() {
            worker.join().unwrap();
        }
    }
}
fn snapshot(client: &Client) -> Box<Snapshot> {
    let Response::Snapshot(snapshot) = client.request(Request::Snapshot).unwrap() else {
        panic!("snapshot")
    };
    snapshot
}
fn progressing_microphone(client: &Client, after: u64) -> logilux::voice::VoiceStatus {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    loop {
        let status = snapshot(client).voice;
        assert!(status.error.is_none(), "{status:?}");
        if status.frames > after {
            return status;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "microphone did not process more PCM: {status:?}"
        );
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}
fn save(client: &Client, profile: Profile) -> Profile {
    let id = profile.id;
    let expected_revision = profile.revision;
    let Response::Snapshot(snapshot) = client
        .request(Request::SaveProfile {
            profile,
            expected_revision,
        })
        .unwrap()
    else {
        panic!("save")
    };
    snapshot
        .profiles
        .into_iter()
        .find(|profile| profile.id == id)
        .unwrap()
}
fn playback(response: Response) -> PlaybackStatus {
    let Response::Playback(status) = response else {
        panic!("typed playback acknowledgement")
    };
    status
}
fn start(client: &Client, profile: &Profile, device: &str, sink: &str) -> Result<Response, Error> {
    start_on(client, profile, device, sink, SurroundOutput::Automatic)
}

fn start_on(
    client: &Client,
    profile: &Profile,
    device: &str,
    sink: &str,
    surround_output: SurroundOutput,
) -> Result<Response, Error> {
    let expected_output = (std::env::var("LOGILUX_PRIVATE_AUDIO").as_deref() == Ok("1"))
        .then(|| logilux::audio::sinks().unwrap())
        .and_then(|sinks| sinks.into_iter().find(|entry| entry.name == sink))
        .and_then(|entry| entry.volume_target)
        .unwrap_or(VolumeTarget {
            index: 0,
            serial: None,
        });
    start_observed(
        client,
        profile,
        device,
        sink,
        expected_output,
        surround_output,
    )
}
fn start_observed(
    client: &Client,
    profile: &Profile,
    device: &str,
    sink: &str,
    expected_output: VolumeTarget,
    surround_output: SurroundOutput,
) -> Result<Response, Error> {
    client.request(Request::StartPlaybackEq {
        sink: sink.into(),
        expected_output,
        profile_id: profile.id,
        device_id: device.into(),
        expected_revision: profile.revision,
        surround_output,
    })
}
fn update(client: &Client, profile: &Profile, device: &str) -> Result<Response, Error> {
    client.request(Request::UpdatePlaybackEq {
        profile_id: profile.id,
        device_id: device.into(),
        expected_revision: profile.revision,
    })
}
#[test]
#[ignore = "requires tests/private_audio.py; owned synthetic output only"]
fn a_disconnected_device_cannot_start_eq_or_allocate_an_export() {
    let _serial = SERIAL.lock().unwrap();
    assert_private_audio();
    let server = RunningService::start();
    let client = server.client();
    let profile = save(&client, Profile::new("Missing hardware").unwrap());
    assert!(
        start(&client, &profile, "not-connected", server.output()).is_err(),
        "the service must enforce selected-device ownership before starting a route"
    );
    let status = snapshot(&client).playback;
    assert_eq!(status.phase, "Stopped");
    assert!(status.owner.is_none() && status.output.is_empty());
}
#[test]
#[ignore = "requires tests/private_audio.py; owned synthetic outputs only"]
fn a_connected_device_rejects_an_unassociated_output_before_allocating_audio() {
    let _serial = SERIAL.lock().unwrap();
    assert_private_audio();
    let server = RunningService::start();
    let client = server.client();
    let profile = save(&client, Profile::new("Own headset").unwrap());
    assert!(start(&client, &profile, DEVICE_ID, "logilux_qa_baseline").is_err());
    let status = snapshot(&client).playback;
    assert_eq!(status.phase, "Stopped");
    assert!(status.owner.is_none() && status.output.is_empty());
    let active = playback(start(&client, &profile, DEVICE_ID, server.output()).unwrap());
    assert_eq!(active.target.as_ref().unwrap().name, server.output());
    playback(client.request(Request::StopPlaybackEq).unwrap());
}
#[test]
#[ignore = "requires tests/private_audio.py; replaces only an owned synthetic output"]
fn queued_start_rejects_a_replacement_with_the_same_output_name() {
    let _serial = SERIAL.lock().unwrap();
    assert_private_audio();
    let mut server = RunningService::start();
    let client = server.client();
    let profile = save(&client, Profile::new("Reconnect").unwrap());
    let identity = |client: &Client, name: &str| {
        snapshot(client)
            .audio
            .into_iter()
            .find(|sink| sink.name == name && sink.device_id.as_deref() == Some(DEVICE_ID))
            .and_then(|sink| sink.volume_target)
            .expect("associated output identity")
    };
    let original = identity(&client, server.output());
    server.platform.as_mut().unwrap().replace_output();
    let replacement = identity(&client, server.output());
    assert_ne!(original.serial, replacement.serial);

    let stale = start_observed(
        &client,
        &profile,
        DEVICE_ID,
        server.output(),
        original,
        SurroundOutput::Automatic,
    );
    let error = stale.unwrap_err().to_string();
    assert!(error.contains("selected audio output changed"), "{error}");
    let status = snapshot(&client).playback;
    assert_eq!(status.phase, "Stopped");
    assert!(status.owner.is_none() && status.output.is_empty());

    let active = playback(start(&client, &profile, DEVICE_ID, server.output()).unwrap());
    let current = active.target.as_ref().unwrap();
    assert_eq!(current.name, server.output());
    assert_eq!(Some(current.serial), replacement.serial);
    playback(client.request(Request::StopPlaybackEq).unwrap());
}

#[test]
fn stale_and_deleted_profiles_reject_before_start_or_update_allocates_audio() {
    let _serial = SERIAL.lock().unwrap();
    let server = RunningService::start();
    let client = server.client();
    let old = save(&client, Profile::new("Saved").unwrap());
    let mut newer = old.clone();
    newer.name = "Newer saved revision".into();
    let newer = save(&client, newer);
    for result in [
        start(&client, &old, "test", "absent-sink"),
        update(&client, &old, "test"),
    ] {
        assert!(
            result
                .unwrap_err()
                .to_string()
                .contains("changed elsewhere")
        );
    }
    let state = snapshot(&client).playback;
    assert!(state.owner.is_none());
    assert_eq!(state.frames, 0);
    for _ in 0..2 {
        let state = playback(client.request(Request::StopPlaybackEq).unwrap());
        assert_eq!(state.phase, "Stopped");
        assert!(state.error.is_none());
    }
    client
        .request(Request::DeleteProfile { id: newer.id })
        .unwrap();
    assert!(
        start(&client, &newer, "test", "absent-sink")
            .unwrap_err()
            .to_string()
            .contains("not found")
    );
    assert!(
        update(&client, &newer, "test")
            .unwrap_err()
            .to_string()
            .contains("not found")
    );
    assert!(!fs::read_dir(server.state.path()).unwrap().any(|entry| {
        entry
            .unwrap()
            .path()
            .extension()
            .is_some_and(|ext| ext == "fifo" || ext == "owner")
    }));
}
#[test]
#[ignore = "requires tests/private_audio.py; private synthetic audio only"]
fn private_service_uses_saved_revision_preserves_mic_and_stops_deleted_owner() {
    let _serial = SERIAL.lock().unwrap();
    assert_private_audio();
    let mut server = RunningService::start();
    let client = server.client();
    let mut a = Profile::new("Playback owner").unwrap();
    a.devices
        .insert(DEVICE_ID.into(), DeviceSettings::default());
    let mut a = save(&client, a);
    let mut b = Profile::new("Other profile").unwrap();
    b.devices
        .insert(DEVICE_ID.into(), DeviceSettings::default());
    let mut b = save(&client, b);
    let active = playback(start(&client, &a, DEVICE_ID, server.output()).unwrap());
    assert!(!active.in_place);
    assert!(active.started_without_direct_policy);
    assert!(snapshot(&client).playback.started_without_direct_policy);
    let output = active.output;
    assert_eq!(active.owner.unwrap().revision, a.revision);
    assert_eq!(active.gains, [0.; 10]);
    let Response::ServiceInfo(info) = client.request(Request::ServiceInfo).unwrap() else {
        panic!("service info")
    };
    assert!(info.playback_active);
    assert!(!info.idle());
    assert!(client.request(Request::ShutdownIfIdle).is_err());
    client.request(Request::SelectProfile { id: b.id }).unwrap();
    assert_eq!(snapshot(&client).playback.output, output);
    client
        .request(Request::StartMicrophone {
            source: "logilux_qa_baseline.monitor".into(),
            profile_id: b.id,
            device_id: DEVICE_ID.into(),
            expected_revision: b.revision,
        })
        .unwrap();
    let initial_mic = progressing_microphone(&client, 0);
    let mic = initial_mic.output;
    assert!(!mic.is_empty());
    let previous = a.clone();
    a.devices.get_mut(DEVICE_ID).unwrap().eq[4] = 6.;
    a = save(&client, a);
    let before = snapshot(&client);
    assert_eq!(before.playback.owner.unwrap().revision, previous.revision);
    assert_eq!(before.playback.gains, [0.; 10]);
    assert!(
        update(&client, &previous, DEVICE_ID)
            .unwrap_err()
            .to_string()
            .contains("changed elsewhere")
    );
    assert!(update(&client, &b, DEVICE_ID).is_err());
    assert!(update(&client, &a, "another-device").is_err());
    let unchanged = snapshot(&client);
    assert_eq!(unchanged.playback.output, output);
    assert_eq!(unchanged.playback.gains, [0.; 10]);
    assert_eq!(unchanged.voice.output, mic);
    let updated = playback(update(&client, &a, DEVICE_ID).unwrap());
    assert_eq!(updated.output, output);
    assert_eq!(updated.owner.unwrap().revision, a.revision);
    assert_eq!(updated.gains[4], 6.);
    assert_eq!(snapshot(&client).voice.output, mic);
    client.request(Request::DeleteProfile { id: a.id }).unwrap();
    let deleted = snapshot(&client);
    assert_eq!(deleted.selected, Some(b.id));
    assert_eq!(deleted.playback.phase, "Stopped");
    assert_eq!(deleted.voice.output, mic);
    assert!(
        !logilux::audio::sinks()
            .unwrap()
            .iter()
            .any(|sink| sink.name == output)
    );
    assert!(start(&client, &a, DEVICE_ID, server.output()).is_err());
    assert!(update(&client, &a, DEVICE_ID).is_err());
    // A connected device with no saved entry intentionally uses default Flat.
    b.devices.remove(DEVICE_ID);
    b = save(&client, b);
    let flat = playback(start(&client, &b, DEVICE_ID, server.output()).unwrap());
    assert_eq!(flat.gains, [0.; 10]);
    assert_eq!(snapshot(&client).voice.output, mic);
    let retry = flat.output;
    assert!(start(&client, &b, DEVICE_ID, "absent-sink").is_err());
    assert_eq!(snapshot(&client).playback.output, retry);
    playback(client.request(Request::StopPlaybackEq).unwrap());
    let before_missing = serde_json::to_value(snapshot(&client).playback).unwrap();
    assert!(start(&client, &b, DEVICE_ID, "absent-sink").is_err());
    let unchanged = snapshot(&client);
    assert_eq!(
        serde_json::to_value(unchanged.playback).unwrap(),
        before_missing,
        "prevalidation rejection must not create failed-start recovery ownership"
    );
    assert_eq!(unchanged.voice.output, mic);
    let stopped = playback(client.request(Request::StopPlaybackEq).unwrap());
    assert_eq!(stopped.phase, "Stopped");
    assert!(stopped.error.is_none());
    let restarted = playback(start(&client, &b, DEVICE_ID, server.output()).unwrap());
    assert_eq!(restarted.phase, "Running");
    assert_ne!(restarted.output, retry);
    assert_eq!(snapshot(&client).voice.output, mic);
    server.platform.as_mut().unwrap().replace_output();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
    let stopped = loop {
        let active = snapshot(&client).playback;
        if active.phase == "Stopped" {
            break active;
        }
        assert!(std::time::Instant::now() < deadline, "{active:?}");
        std::thread::sleep(std::time::Duration::from_millis(20));
    };
    assert!(stopped.error.is_some(), "{stopped:?}");
    assert!(
        !logilux::audio::sinks()
            .unwrap()
            .iter()
            .any(|sink| sink.name == restarted.output)
    );
    let recovered = playback(start(&client, &b, DEVICE_ID, server.output()).unwrap());
    assert_eq!(recovered.phase, "Running");
    assert_ne!(recovered.target, stopped.target);
    assert!(recovered.error.is_none());
    assert_eq!(snapshot(&client).voice.output, mic);
    playback(client.request(Request::StopPlaybackEq).unwrap());
    assert_eq!(
        progressing_microphone(&client, initial_mic.frames).output,
        mic
    );
    client.request(Request::StopMicrophone).unwrap();
}

#[test]
#[ignore = "requires tests/private_audio.py --wireplumber-eq-leases and the built LADSPA module"]
fn service_runs_stereo_eq_on_the_selected_pipewire_sink_without_a_virtual_output() {
    assert_eq!(
        std::env::var("LOGILUX_PRIVATE_EQ_LEASES").as_deref(),
        Ok("1")
    );
    let _serial = SERIAL.lock().unwrap();
    assert_private_audio();
    let server = RunningService::start();
    let client = server.client();
    let mut profile = Profile::new("In-place playback").unwrap();
    profile
        .devices
        .insert(DEVICE_ID.into(), DeviceSettings::default());
    let mut profile = save(&client, profile);
    let outputs = || {
        let mut names: Vec<_> = logilux::audio::sinks()
            .unwrap()
            .into_iter()
            .map(|sink| sink.name)
            .collect();
        names.sort();
        names
    };
    let before = outputs();
    let active = playback(start(&client, &profile, DEVICE_ID, server.output()).unwrap());
    assert_eq!(active.phase, "Running");
    assert!(active.in_place);
    assert!(!active.started_without_direct_policy);
    assert_eq!(active.output, server.output());
    assert_eq!(outputs(), before);
    assert!(start(&client, &profile, DEVICE_ID, server.output()).is_err());
    let original = profile.clone();
    profile.devices.get_mut(DEVICE_ID).unwrap().eq[5] = 6.;
    profile = save(&client, profile);
    assert!(update(&client, &original, DEVICE_ID).is_err());
    wait_for_sink_suspend(server.output());
    let updated = playback(update(&client, &profile, DEVICE_ID).unwrap());
    assert_eq!(updated.phase, "Running");
    assert!(updated.in_place);
    assert_eq!(updated.output, server.output());
    assert_eq!(updated.gains[5], 6.);
    assert_eq!(updated.owner.unwrap().revision, profile.revision);
    assert_eq!(outputs(), before);
    wait_for_sink_suspend(server.output());
    let stopped = playback(client.request(Request::StopPlaybackEq).unwrap());
    assert_eq!(stopped.phase, "Stopped", "{stopped:?}");
    assert_eq!(outputs(), before);
    let restarted = playback(start(&client, &profile, DEVICE_ID, server.output()).unwrap());
    assert!(restarted.in_place);
    assert_eq!(restarted.gains[5], 6.);
    client
        .request(Request::DeleteProfile { id: profile.id })
        .unwrap();
    assert_eq!(snapshot(&client).playback.phase, "Stopped");
    assert_eq!(outputs(), before);
}

#[test]
#[ignore = "requires tests/private_audio.py --wireplumber-eq-leases and the built LADSPA module"]
fn direct_stereo_presentation_changes_live_pcm_without_replacing_the_output() {
    verify_stereo_presentation(true);
}

#[test]
#[ignore = "requires tests/private_audio.py"]
fn exported_stereo_presentation_changes_live_pcm_without_replacing_the_output() {
    verify_stereo_presentation(false);
}

fn verify_stereo_presentation(direct: bool) {
    use logilux::{model::StereoPresentation, playback::StereoPresentationStream};
    use std::{
        process::{Command, Stdio},
        time::{Duration, Instant},
    };
    let _serial = SERIAL.lock().unwrap();
    assert_private_audio();
    assert_eq!(
        std::env::var("LOGILUX_PRIVATE_EQ_LEASES").ok().as_deref() == Some("1"),
        direct
    );
    let runtime = std::env::var_os("XDG_RUNTIME_DIR").unwrap();
    let fifo_dir = tempfile::tempdir_in(runtime).unwrap();
    let fifo = fifo_dir.path().join("sink.fifo");
    // Older PipeWire's pipe sink does not retain association properties.
    // The exported route processes PCM before delivery to an ordinary sink,
    // so its monitor can observe the processed signal. The in-place route
    // requires a pipe sink to observe PCM after the adapter's filter graph.
    let platform = if direct {
        Platform::new_with_pipe_sink(&fifo)
    } else {
        Platform::new()
    };
    let server = RunningService::start_with_platform(
        Path::new(env!("CARGO_BIN_EXE_logilux-audio")),
        Some(platform),
    );
    let client = server.client();
    let mut profile = Profile::new("Stereo presentation").unwrap();
    profile
        .devices
        .insert(DEVICE_ID.into(), DeviceSettings::default());
    let mut profile = save(&client, profile);
    let outputs = || {
        let mut names: Vec<_> = logilux::audio::sinks()
            .unwrap()
            .into_iter()
            .map(|sink| sink.name)
            .collect();
        names.sort();
        names
    };
    let before = outputs();
    let tone = server.state.path().join("stereo-tone.f32");
    let capture = server.state.path().join("stereo-sink.s16le");
    let signal = |frame: usize| 0.1 * (std::f32::consts::TAU * 1000. * frame as f32 / 48000.).sin();
    let samples: Vec<_> = (0..48000 * 16)
        .flat_map(|frame| [signal(frame), 0.].into_iter().flat_map(f32::to_le_bytes))
        .collect();
    fs::write(&tone, samples).unwrap();
    let mut recorder = if direct {
        let mut command = Command::new("cat");
        command.arg(&fifo);
        command
    } else {
        let mut command = Command::new("parec");
        command.args([
            "--raw",
            "--format=s16le",
            "--rate=48000",
            "--channels=2",
            "--channel-map=front-left,front-right",
            "--latency-msec=10",
            "--device",
            &format!("{}.monitor", server.output()),
        ]);
        command
    };
    let _recorder = AudioChild(
        recorder
            .stdout(fs::File::create(&capture).unwrap())
            .stderr(Stdio::null())
            .spawn()
            .unwrap(),
    );
    let launch_player = |output: &str| {
        AudioChild(
            Command::new("pacat")
                .args([
                    "--playback",
                    "--raw",
                    "--format=float32le",
                    "--rate=48000",
                    "--channels=2",
                    "--channel-map=front-left,front-right",
                    "--latency-msec=10",
                    "--device",
                    output,
                ])
                .arg(&tone)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .unwrap(),
        )
    };
    let mut player = direct.then(|| launch_player(server.output()));
    if direct {
        let deadline = Instant::now() + Duration::from_secs(2);
        while fs::metadata(&capture).unwrap().len() < 4800 {
            assert!(
                Instant::now() < deadline,
                "Pipe sink did not receive PCM before graph setup"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    let initial = playback(start(&client, &profile, DEVICE_ID, server.output()).unwrap());
    assert_eq!(initial.in_place, direct);
    assert_eq!(initial.stereo_presentation, StereoPresentation::Off);
    if direct {
        assert_eq!(initial.output, server.output());
    }
    let running_outputs = outputs();
    if player.is_none() {
        player = Some(launch_player(&initial.output));
    }
    let _player = player;
    let measure = |mode: StereoPresentation, after: usize| {
        let mut renderer = StereoPresentationStream::new(48000, mode).unwrap();
        let mut expected = [0.; 2];
        for frame in 0..12000 {
            let rendered = renderer.render_frame([signal(frame), 0.]);
            if frame >= 6000 {
                for (sum, sample) in expected.iter_mut().zip(rendered) {
                    *sum += sample * sample;
                }
            }
        }
        let expected = expected.map(|energy: f32| (energy / 6000.).sqrt());
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            let bytes = fs::read(&capture).unwrap();
            let complete_frames = bytes.len() / 4;
            if complete_frames >= after + 12000 {
                let mut energy = [0.; 2];
                for frame in bytes[(complete_frames - 6000) * 4..complete_frames * 4]
                    .as_chunks::<4>()
                    .0
                {
                    for (sum, word) in energy.iter_mut().zip(frame.as_chunks::<2>().0) {
                        *sum += (f32::from(i16::from_le_bytes(*word)) / 32768.).powi(2);
                    }
                }
                let actual = energy.map(|power: f32| (power / 6000.).sqrt());
                if actual.into_iter().zip(expected).all(|(value, reference)| {
                    (value - reference).abs() <= (0.12 * reference).max(0.001)
                }) {
                    return;
                }
                assert!(
                    Instant::now() < deadline,
                    "{mode:?} measured {actual:?}, expected {expected:?}"
                );
            }
            assert!(Instant::now() < deadline, "No steady PCM for {mode:?}");
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    measure(
        StereoPresentation::Off,
        fs::metadata(&capture).unwrap().len() as usize / 4,
    );
    for mode in [
        StereoPresentation::Front,
        StereoPresentation::Wide,
        StereoPresentation::Traditional,
        StereoPresentation::Off,
    ] {
        profile
            .devices
            .get_mut(DEVICE_ID)
            .unwrap()
            .stereo_presentation = mode;
        profile = save(&client, profile);
        let applied = playback(update(&client, &profile, DEVICE_ID).unwrap());
        assert_eq!(applied.stereo_presentation, mode);
        assert_eq!(applied.gains, [0.; 10]);
        assert_eq!(applied.target, initial.target);
        assert_eq!(applied.output, initial.output);
        assert_eq!(outputs(), running_outputs);
        measure(mode, fs::metadata(&capture).unwrap().len() as usize / 4);
    }
    let stopped = playback(client.request(Request::StopPlaybackEq).unwrap());
    assert_eq!(stopped.phase, "Stopped");
    assert_eq!(outputs(), before);
}

#[test]
#[ignore = "requires tests/private_audio.py --wireplumber-eq-leases and the built LADSPA module"]
fn earbuds_can_start_and_stop_stereo_eq_on_their_original_output() {
    assert_eq!(
        std::env::var("LOGILUX_PRIVATE_EQ_LEASES").as_deref(),
        Ok("1")
    );
    let _serial = SERIAL.lock().unwrap();
    assert_private_audio();
    let platform = Platform::new();
    // Replace the test headset's fake sysfs metadata with an audio-only G FITS.
    let usb = platform.sysfs().join("devices/usb-test/1-1");
    fs::write(usb.join("idProduct"), "0a7b\n").unwrap();
    fs::remove_dir_all(platform.sysfs().join("class/hidraw")).unwrap();
    let interface = usb.join("1-1:1.0");
    let card = interface.join("sound/card0");
    fs::remove_dir_all(platform.sysfs().join("class/sound/card0")).unwrap();
    fs::create_dir_all(card.join("pcmC0D0p")).unwrap();
    std::os::unix::fs::symlink(&interface, card.join("device")).unwrap();
    std::os::unix::fs::symlink(&card, platform.sysfs().join("class/sound/card0")).unwrap();

    let state = tempfile::Builder::new()
        .permissions(fs::Permissions::from_mode(0o700))
        .tempdir()
        .unwrap();
    let mut daemon = Daemon::spawn(state.path(), platform.sysfs());
    let client = Client::new(state.path());
    let initial = daemon.ready(&client);
    let device = initial
        .devices
        .iter()
        .find(|d| d.model_id == "g_fits")
        .unwrap();
    assert_eq!(device.kind, "EARBUDS");
    let id = device.id.as_str();
    assert_eq!(
        initial
            .audio
            .iter()
            .find(|row| row.name == platform.sink)
            .unwrap()
            .device_id
            .as_deref(),
        Some(id)
    );
    let mut profile = Profile::new("G FITS stereo").unwrap();
    profile.devices.insert(id.into(), DeviceSettings::default());
    let mut profile = save(&client, profile);
    let names = || {
        let mut names: Vec<_> = logilux::audio::sinks()
            .unwrap()
            .into_iter()
            .map(|sink| sink.name)
            .collect();
        names.sort();
        names
    };
    let before = names();
    let active = playback(start(&client, &profile, id, &platform.sink).unwrap());
    assert_eq!(active.phase, "Running");
    assert!(active.in_place);
    assert_eq!(active.output, platform.sink);
    assert_eq!(active.owner.unwrap().device_id, id);
    assert_eq!(names(), before);
    wait_for_sink_suspend(&platform.sink);
    assert_eq!(
        playback(client.request(Request::StopPlaybackEq).unwrap()).phase,
        "Stopped"
    );
    assert_eq!(names(), before);
    profile.devices.get_mut(id).unwrap().playback_layout = PlaybackLayout::Surround51;
    profile = save(&client, profile);
    assert!(
        start(&client, &profile, id, &platform.sink)
            .unwrap_err()
            .to_string()
            .contains("Surround playback requires a headset")
    );
    assert_eq!(names(), before);
    client.request(Request::Shutdown).unwrap();
}

#[test]
#[ignore = "requires an owned private WirePlumber restart"]
fn direct_stereo_eq_recovers_the_last_applied_curve_after_policy_restart() {
    use std::{
        process::Command,
        thread,
        time::{Duration, Instant},
    };

    let _serial = SERIAL.lock().unwrap();
    assert_private_audio();
    assert_eq!(
        std::env::var("LOGILUX_PRIVATE_EQ_LEASES").as_deref(),
        Ok("1")
    );
    let restart = std::path::PathBuf::from(std::env::var_os("LOGILUX_PRIVATE_WP_RESTART").unwrap());
    let runtime = std::path::PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR").unwrap());
    assert_eq!(restart.parent(), runtime.parent());

    let routes = || {
        [
            "list short sinks",
            "list short sources",
            "get-default-sink",
            "get-default-source",
        ]
        .map(|operation| {
            let output = Command::new("pactl")
                .args(operation.split_whitespace())
                .output()
                .unwrap();
            assert!(output.status.success());
            String::from_utf8(output.stdout)
                .unwrap()
                .lines()
                .map(|line| {
                    line.split_whitespace()
                        .take(2)
                        .collect::<Vec<_>>()
                        .join(" ")
                })
                .collect::<Vec<_>>()
        })
    };
    let fixture = tempfile::tempdir_in(&runtime).unwrap();
    let helper = fixture.path().join("helper");
    std::os::unix::fs::symlink(
        env!("CARGO_BIN_EXE_logilux-audio"),
        fixture.path().join("native"),
    )
    .unwrap();
    std::os::unix::fs::symlink(&restart, fixture.path().join("private-restart")).unwrap();
    fs::write(
        &helper,
        r#"#!/bin/sh
root=${0%/*}
case "$1" in
    start-eq)
        printf '%s\n' "$2" > "$root/last-start-spec.json"
        "$root/native" "$@"
        result=$?
        if [ "$result" -ne 0 ]; then sleep 0.1; fi
        exit "$result"
        ;;
    set-eq)
        if [ -f "$root/interrupt-update" ]; then
            touch "$root/private-restart"
            printf 'fixture EQ update interrupted by policy restart\n' >&2
            exit 1
        fi
        ;;
esac
exec "$root/native" "$@"
"#,
    )
    .unwrap();
    fs::set_permissions(&helper, fs::Permissions::from_mode(0o700)).unwrap();
    let server = RunningService::start_with_helper(&helper);
    let pipewire = |kind: &str, key: &str, value: &str, field: &str| {
        let output = Command::new("pw-dump").output().unwrap();
        assert!(output.status.success());
        let inventory: Vec<serde_json::Value> = serde_json::from_slice(&output.stdout).unwrap();
        let mut matches = inventory
            .iter()
            .filter(|item| item["type"] == kind)
            .filter_map(|item| item["info"].get("props").or_else(|| item.get("props")))
            .filter(|props| props[key] == value);
        let property = matches.next().and_then(|props| props.get(field).cloned());
        assert!(matches.next().is_none(), "{key}: {value}");
        property
    };
    let lease = || {
        pipewire(
            "PipeWire:Interface:Client",
            "logilux.eq.sink",
            server.output(),
            "logilux.eq.instance",
        )
    };
    let player_name = "logilux_eq_recovery_player";
    let player_route = || {
        let output = Command::new("pactl")
            .args(["--format=json", "list", "sink-inputs"])
            .output()
            .unwrap();
        assert!(output.status.success());
        let streams: Vec<serde_json::Value> = serde_json::from_slice(&output.stdout).unwrap();
        streams
            .into_iter()
            .find(|row| row["properties"]["node.name"] == player_name)
            .map(|row| {
                (
                    row["properties"]["object.serial"].clone(),
                    row["sink"].clone(),
                )
            })
            .filter(|(serial, sink)| {
                serial.is_string() && sink.as_u64().is_some_and(|id| id < u32::MAX as u64)
            })
    };
    let _player = AudioChild(
        Command::new("paplay")
            .args([
                "--raw",
                "--format=s16le",
                "--rate=48000",
                "--channels=2",
                &format!("--device={}", server.output()),
                &format!("--property=node.name={player_name}"),
                "/dev/zero",
            ])
            .spawn()
            .unwrap(),
    );
    let player_deadline = Instant::now() + Duration::from_secs(3);
    let initial_player = loop {
        if let Some(route) = player_route() {
            break route;
        }
        assert!(Instant::now() < player_deadline, "playback stream missing");
        thread::sleep(Duration::from_millis(25));
    };
    let client = server.client();
    let mut profile = Profile::new("Restore playback").unwrap();
    profile
        .devices
        .insert(DEVICE_ID.into(), DeviceSettings::default());
    let mut profile = save(&client, profile);
    let initial_routes = routes();
    let started = playback(start(&client, &profile, DEVICE_ID, server.output()).unwrap());
    assert!(started.in_place);
    let previous_lease = lease().expect("direct EQ reservation");
    assert_eq!(initial_player.1, started.target.unwrap().index);

    profile.devices.get_mut(DEVICE_ID).unwrap().eq[5] = 6.;
    profile
        .devices
        .get_mut(DEVICE_ID)
        .unwrap()
        .stereo_presentation = logilux::model::StereoPresentation::Wide;
    profile = save(&client, profile);
    let applied = playback(update(&client, &profile, DEVICE_ID).unwrap());
    assert_eq!(applied.gains[5], 6.);
    profile.devices.get_mut(DEVICE_ID).unwrap().eq[5] = 9.;
    profile
        .devices
        .get_mut(DEVICE_ID)
        .unwrap()
        .stereo_presentation = logilux::model::StereoPresentation::Traditional;
    let updated = save(&client, profile);
    fs::File::create(fixture.path().join("interrupt-update")).unwrap();
    let error = update(&client, &updated, DEVICE_ID).unwrap_err();
    assert!(
        error.to_string().contains("fixture EQ update interrupted"),
        "{error}"
    );
    assert!(restart.is_file());

    let until = Instant::now() + Duration::from_secs(8);
    loop {
        let status = snapshot(&client).playback;
        assert_ne!(status.phase, "Failed", "{:?}", status.error);
        if status.phase == "Running"
            && lease().is_some_and(|current| current != previous_lease)
            && player_route().as_ref() == Some(&initial_player)
        {
            assert!(status.in_place);
            assert_eq!(status.target, applied.target);
            assert_eq!(status.owner, applied.owner);
            assert_eq!(status.gains, applied.gains);
            assert_eq!(
                status.stereo_presentation,
                logilux::model::StereoPresentation::Wide
            );
            let restored: serde_json::Value = serde_json::from_slice(
                &fs::read(fixture.path().join("last-start-spec.json")).unwrap(),
            )
            .unwrap();
            assert_eq!(restored["stereo_presentation"], "Wide");
            assert_eq!(restored["gains"][5], 6.);
            assert_eq!(routes(), initial_routes);
            break;
        }
        assert!(Instant::now() < until, "EQ did not recover: {status:?}");
        thread::sleep(Duration::from_millis(25));
    }
    let stopped = playback(client.request(Request::StopPlaybackEq).unwrap());
    assert_eq!(stopped.phase, "Stopped", "{stopped:?}");
    assert!(lease().is_none());
    assert_eq!(player_route(), Some(initial_player));
    assert_eq!(routes(), initial_routes);
}

fn wait_for_sink_suspend(name: &str) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    loop {
        let output = std::process::Command::new("pw-dump").output().unwrap();
        assert!(output.status.success());
        let nodes: Vec<serde_json::Value> = serde_json::from_slice(&output.stdout).unwrap();
        let sink = nodes
            .iter()
            .find(|node| node["info"]["props"]["node.name"].as_str() == Some(name))
            .expect("selected PipeWire sink");
        if sink["info"]["state"] == "suspended" {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "expected the selected sink to suspend after setup, got {}",
            sink["info"]["state"]
        );
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}

#[test]
#[ignore = "requires an owned private WirePlumber and the built LADSPA module"]
fn direct_eq_stop_verifies_a_graph_left_by_a_crashed_helper() {
    let _serial = SERIAL.lock().unwrap();
    assert_private_audio();
    assert_eq!(
        std::env::var("LOGILUX_PRIVATE_EQ_LEASES").as_deref(),
        Ok("1")
    );
    check_direct_eq_interruption(false);
    check_direct_eq_interruption(true);
}

fn check_direct_eq_interruption(interrupt_replacement: bool) {
    use std::{
        process::Command,
        thread,
        time::{Duration, Instant},
    };

    struct ResumePolicy(i32);
    impl Drop for ResumePolicy {
        fn drop(&mut self) {
            assert_eq!(unsafe { libc::kill(self.0, libc::SIGCONT) }, 0);
        }
    }

    let runtime = std::env::var("XDG_RUNTIME_DIR").unwrap();
    let fixture = tempfile::tempdir_in(&runtime).unwrap();
    let native = env!("CARGO_BIN_EXE_logilux-audio");
    std::os::unix::fs::symlink(native, fixture.path().join("native")).unwrap();
    let wrapper = fixture.path().join("helper");
    fs::write(
        &wrapper,
        r#"#!/bin/sh
root=${0%/*}
if [ "$1" = start-eq ] && [ -f "$root/hold-next" ]; then
    # Keep the readiness pipe open while the fixture withholds the receipt.
    exec 3>&1
    exec "$root/native" "$@" >> "$root/held-ready" 2>> "$root/held-errors"
fi
exec "$root/native" "$@"
"#,
    )
    .unwrap();
    fs::set_permissions(&wrapper, fs::Permissions::from_mode(0o700)).unwrap();
    let server = RunningService::start_with_helper(&wrapper);
    let client = server.client();
    let mut profile = Profile::new("Recover stereo graph").unwrap();
    profile
        .devices
        .insert(DEVICE_ID.into(), DeviceSettings::default());
    let profile = save(&client, profile);
    client
        .request(Request::StartMicrophone {
            source: "logilux_qa_baseline.monitor".into(),
            profile_id: profile.id,
            device_id: DEVICE_ID.into(),
            expected_revision: profile.revision,
        })
        .unwrap();
    let microphone = progressing_microphone(&client, 0);
    let active = playback(start(&client, &profile, DEVICE_ID, server.output()).unwrap());
    assert!(active.in_place);
    let private_pid = |program: &str, lease: Option<&str>| {
        let expected = fs::canonicalize(program).unwrap();
        let output = Command::new("pw-dump").output().unwrap();
        assert!(output.status.success());
        let registry: Vec<serde_json::Value> = serde_json::from_slice(&output.stdout).unwrap();
        registry
            .iter()
            .filter(|row| row["type"] == "PipeWire:Interface:Client")
            .filter_map(|row| {
                let properties = &row["info"]["props"];
                if let Some(sink) = lease
                    && properties["logilux.eq.sink"].as_str() != Some(sink)
                {
                    return None;
                }
                let pid: i32 = properties["pipewire.sec.pid"]
                    .as_i64()
                    .and_then(|value| i32::try_from(value).ok())
                    .or_else(|| properties["pipewire.sec.pid"].as_str()?.parse().ok())?;
                if pid <= 0 || fs::read_link(format!("/proc/{pid}/exe")).ok()? != expected {
                    return None;
                }
                let environment = fs::read(format!("/proc/{pid}/environ")).ok()?;
                environment
                    .split(|&byte| byte == 0)
                    .any(|value| value == format!("XDG_RUNTIME_DIR={runtime}").as_bytes())
                    .then_some(pid)
            })
            .next()
            .expect("exact child in the private audio session")
    };
    let policy = private_pid("/usr/bin/wireplumber", None);
    let original = private_pid(native, Some(server.output()));
    if !interrupt_replacement {
        wait_for_sink_suspend(server.output());
    }
    if interrupt_replacement {
        fs::write(fixture.path().join("hold-next"), "").unwrap();
        assert_eq!(unsafe { libc::kill(original, libc::SIGKILL) }, 0);
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            let ready = fs::read_to_string(fixture.path().join("held-ready"));
            if ready
                .as_deref()
                .is_ok_and(|ready| ready == logilux::playback::HELPER_READY)
            {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "replacement graph did not attach: {ready:?}; helper: {:?}; status: {:?}",
                fs::read_to_string(fixture.path().join("held-errors")),
                snapshot(&client).playback
            );
            thread::sleep(Duration::from_millis(10));
        }
        let replacement = private_pid(native, Some(server.output()));
        assert_ne!(replacement, original);
        assert_eq!(snapshot(&client).playback.phase, "Recovering");
    }
    assert_eq!(unsafe { libc::kill(policy, libc::SIGSTOP) }, 0);
    let paused = ResumePolicy(policy);
    if !interrupt_replacement {
        // Force a read with no matching controls while this adapter cannot
        // negotiate. An empty suspended Props reply cannot certify detachment.
        let target = active.target.as_ref().unwrap();
        let gains = [0.0; 10];
        let spec = serde_json::json!({
            "sink": target.name,
            "serial": target.serial,
            "graph": uuid::Uuid::new_v4(),
            "gains": gains,
        });
        let verification = Command::new(native)
            .args(["verify-eq-detached", &spec.to_string()])
            .output()
            .unwrap();
        let error = String::from_utf8_lossy(&verification.stderr);
        assert!(
            !verification.status.success()
                && (error.contains("WirePlumber did not release the Logilux audio graph")
                    || error.contains("Operation timed out")),
            "unexpected detachment reply: stdout={} stderr={error}",
            String::from_utf8_lossy(&verification.stdout),
        );
    }
    if interrupt_replacement {
        fs::remove_file(fixture.path().join("hold-next")).unwrap();
        let refused = client.request(Request::Shutdown).unwrap_err();
        assert!(
            refused
                .to_string()
                .contains("Playback EQ cleanup is still unverified")
        );
        assert_eq!(
            progressing_microphone(&client, microphone.frames).output,
            microphone.output
        );
    } else {
        assert_eq!(unsafe { libc::kill(original, libc::SIGKILL) }, 0);
    }
    let deadline = Instant::now() + Duration::from_secs(8);
    loop {
        let state = snapshot(&client).playback;
        assert_ne!(state.phase, "Stopped", "{state:?}");
        if state.phase == "Failed" {
            break;
        }
        assert!(Instant::now() < deadline, "{state:?}");
        thread::sleep(Duration::from_millis(30));
    }
    let pending = playback(client.request(Request::StopPlaybackEq).unwrap());
    assert_eq!(pending.phase, "Failed", "{pending:?}");
    // The desktop already observed this output before WirePlumber was paused.
    let target = active.target.as_ref().unwrap();
    let blocked = start_observed(
        &client,
        &profile,
        DEVICE_ID,
        &target.name,
        VolumeTarget {
            index: target.index,
            serial: Some(target.serial),
        },
        SurroundOutput::Automatic,
    )
    .unwrap_err();
    assert!(
        blocked.to_string().contains("to finish cleanup"),
        "{blocked}"
    );
    assert!(client.request(Request::ShutdownIfIdle).is_err());
    let refused = client.request(Request::Shutdown).unwrap_err();
    assert!(
        refused
            .to_string()
            .contains("Playback EQ cleanup is still unverified")
    );
    assert_eq!(
        progressing_microphone(&client, microphone.frames).output,
        microphone.output
    );
    drop(paused);
    let detached = playback(client.request(Request::StopPlaybackEq).unwrap());
    assert_eq!(detached.phase, "Stopped", "{detached:?}");
    assert!(detached.error.is_none());
    let recovered = playback(start(&client, &profile, DEVICE_ID, server.output()).unwrap());
    assert!(recovered.in_place);
    assert_eq!(recovered.target, active.target);
    let stopped = playback(client.request(Request::StopPlaybackEq).unwrap());
    assert_eq!(stopped.phase, "Stopped", "{stopped:?}");
    client.request(Request::StopMicrophone).unwrap();
}

fn assert_private_audio() {
    assert_eq!(std::env::var("LOGILUX_PRIVATE_AUDIO").as_deref(), Ok("1"));
    let runtime = std::env::var("XDG_RUNTIME_DIR").unwrap();
    assert!(runtime.starts_with("/tmp/logilux-audio-qa-"));
    assert_eq!(std::env::var("PIPEWIRE_RUNTIME_DIR").unwrap(), runtime);
    assert!(
        std::env::var("PULSE_SERVER")
            .unwrap()
            .starts_with(&format!("unix:{runtime}/pulse/"))
    );
    let output = std::process::Command::new("pw-dump").output().unwrap();
    assert!(output.status.success());
    let nodes: Vec<serde_json::Value> = serde_json::from_slice(&output.stdout).unwrap();
    assert!(
        !nodes
            .iter()
            .any(|node| node["type"] == "PipeWire:Interface:Device")
    );
}
struct Daemon {
    child: std::process::Child,
    state: std::path::PathBuf,
}
impl Daemon {
    fn command(state: &std::path::Path, sysfs: &std::path::Path) -> std::process::Command {
        let mut command = std::process::Command::new(std::env::current_exe().unwrap());
        command
            .args([
                "--ignored",
                "--exact",
                "embedded_audio_service_entry",
                "--nocapture",
            ])
            .env("LOGILUX_QA_EMBEDDED_SERVICE", "1")
            .env("LOGILUX_QA_SERVICE_STATE", state)
            .env("LOGILUX_QA_SERVICE_SYSFS", sysfs);
        command
    }
    fn spawn(state: &std::path::Path, sysfs: &std::path::Path) -> Self {
        let child = Self::command(state, sysfs)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap();
        Self {
            child,
            state: state.into(),
        }
    }
    fn ready(&mut self, client: &Client) -> Box<Snapshot> {
        let end = std::time::Instant::now() + std::time::Duration::from_secs(6);
        loop {
            if let Ok(Response::Snapshot(snapshot)) = client.request(Request::Snapshot) {
                return snapshot;
            }
            assert!(
                self.child.try_wait().unwrap().is_none(),
                "daemon exited before ready"
            );
            assert!(
                std::time::Instant::now() < end,
                "daemon didn't become ready"
            );
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }
}
impl Drop for Daemon {
    fn drop(&mut self) {
        if self.child.try_wait().ok().flatten().is_none() {
            let _ = self.child.kill();
        }
        let _ = self.child.wait();
        let _ = logilux::playback::recover_orphans(&self.state);
    }
}
// The wrapper changes only this child's private server and fake sysfs.
fn preflight_daemon(state: &std::path::Path, platform: &Platform, mode: &str) -> Daemon {
    let bin = state.join("bin");
    fs::create_dir(&bin).unwrap();
    let original = std::env::var_os("PATH").unwrap();
    let real = std::env::split_paths(&original)
        .map(|p| p.join("pactl"))
        .find(|p| p.is_file())
        .unwrap();
    let wrapper = bin.join("pactl");
    fs::write(
        &wrapper,
        r#"#!/bin/sh
if [ -e "$LOGILUX_QA_ARMED" ]; then
  if [ "$1" = --format=json ] && [ "$2" = list ] && [ "$3" = sinks ]; then
    rm "$LOGILUX_QA_ARMED"
    if [ "$LOGILUX_QA_PREFLIGHT" = replace ]; then
      printf 'HID_ID=0003:0000046D:00000AF7\nHID_UNIQ=replacement\n' > "$LOGILUX_QA_HID_EVENT"
    else
      sleep 1.7
    fi
  fi
fi
if [ "$1" = load-module ] && [ "$2" = module-null-sink ]; then
  printf 'allocation attempted\n' >> "$LOGILUX_QA_ALLOCATION"
  if [ "$LOGILUX_QA_PREFLIGHT" = deadline ]; then sleep 60; fi
fi
exec "$LOGILUX_REAL_PACTL" "$@"
"#,
    )
    .unwrap();
    fs::set_permissions(wrapper, fs::Permissions::from_mode(0o700)).unwrap();
    let mut path = vec![bin];
    path.extend(std::env::split_paths(&original));
    let child = Daemon::command(state, platform.sysfs())
        .env("PATH", std::env::join_paths(path).unwrap())
        .env("LOGILUX_REAL_PACTL", real)
        .env("LOGILUX_QA_PREFLIGHT", mode)
        .env("LOGILUX_QA_ARMED", state.join("armed"))
        .env("LOGILUX_QA_ALLOCATION", state.join("allocated"))
        .env(
            "LOGILUX_QA_HID_EVENT",
            platform
                .sysfs()
                .join("devices/usb-test/1-1/1-1:1.0/hid-device/uevent"),
        )
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    Daemon {
        child,
        state: state.into(),
    }
}
#[test]
#[ignore = "requires tests/private_audio.py; private discovery interleaving only"]
fn replacement_during_audio_inventory_cannot_receive_the_old_profile() {
    let _serial = SERIAL.lock().unwrap();
    assert_private_audio();
    for request_snapshot in [true, false] {
        let state = tempfile::Builder::new()
            .permissions(fs::Permissions::from_mode(0o700))
            .tempdir()
            .unwrap();
        let platform = Platform::new();
        let mut daemon = preflight_daemon(state.path(), &platform, "replace");
        let client = Client::new(state.path());
        daemon.ready(&client);
        let profile = save(&client, Profile::new("Reconnect").unwrap());
        fs::write(state.path().join("armed"), []).unwrap();
        if request_snapshot {
            let snap = snapshot(&client);
            let sink = snap
                .audio
                .iter()
                .find(|row| row.name == platform.sink)
                .unwrap();
            assert_eq!(
                sink.device_id, None,
                "snapshot must reject an identity changed during pactl"
            );
        } else {
            assert!(start(&client, &profile, DEVICE_ID, &platform.sink).is_err());
            assert!(
                !state.path().join("allocated").exists(),
                "Start reached export allocation for a replacement"
            );
            assert_eq!(snapshot(&client).playback.phase, "Stopped");
        }
    }
}
#[test]
#[ignore = "requires tests/private_audio.py; stalls only an owned daemon command"]
fn service_preflight_and_worker_share_the_original_five_second_deadline() {
    let _serial = SERIAL.lock().unwrap();
    assert_private_audio();
    let state = tempfile::Builder::new()
        .permissions(fs::Permissions::from_mode(0o700))
        .tempdir()
        .unwrap();
    let platform = Platform::new();
    let mut daemon = preflight_daemon(state.path(), &platform, "deadline");
    let client = Client::new(state.path());
    daemon.ready(&client);
    let profile = save(&client, Profile::new("One deadline").unwrap());
    fs::write(state.path().join("armed"), []).unwrap();
    let began = std::time::Instant::now();
    assert!(start(&client, &profile, DEVICE_ID, &platform.sink).is_err());
    let elapsed = began.elapsed();
    assert!(
        state.path().join("allocated").exists(),
        "must reach the stalled worker after preflight"
    );
    assert!(
        elapsed < std::time::Duration::from_millis(5300),
        "preflight added a second startup budget: {elapsed:?}"
    );
}
#[test]
#[ignore = "requires tests/private_audio.py; fault tools affect only the owned daemon"]
fn failed_start_exposes_pending_cleanup_and_stop_retries_without_stopping_microphone() {
    let _serial = SERIAL.lock().unwrap();
    assert_private_audio();
    let state = tempfile::Builder::new()
        .permissions(fs::Permissions::from_mode(0o700))
        .tempdir()
        .unwrap();
    let platform = Platform::new();
    let bin = state.path().join("bin");
    fs::create_dir(&bin).unwrap();
    let fault = state.path().join("fault-active");
    fs::write(&fault, []).unwrap();
    let original = std::env::var_os("PATH").unwrap();
    let real = std::env::split_paths(&original)
        .map(|path| path.join("pactl"))
        .find(|path| path.is_file())
        .unwrap();
    let wrapper = bin.join("pactl");
    fs::write(
        &wrapper,
        r#"#!/bin/sh
if [ -e "$LOGILUX_FAULT_ACTIVE" ]; then
  if [ "$1" = load-module ] && [ "$2" = module-null-sink ]; then
    "$LOGILUX_REAL_PACTL" "$@" || exit
    printf 'invalid-ack\n'; exit 0
  fi
  if [ "$1" = unload-module ]; then
    sleep 60; exit 0
  fi
fi
exec "$LOGILUX_REAL_PACTL" "$@"
"#,
    )
    .unwrap();
    fs::set_permissions(&wrapper, fs::Permissions::from_mode(0o700)).unwrap();
    let mut path = vec![bin];
    path.extend(std::env::split_paths(&original));
    let child = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--ignored",
            "--exact",
            "embedded_audio_service_entry",
            "--nocapture",
        ])
        .env("LOGILUX_QA_EMBEDDED_SERVICE", "1")
        .env("LOGILUX_QA_SERVICE_STATE", state.path())
        .env("LOGILUX_QA_SERVICE_SYSFS", platform.sysfs_path())
        .env("PATH", std::env::join_paths(path).unwrap())
        .env("LOGILUX_REAL_PACTL", real)
        .env("LOGILUX_FAULT_ACTIVE", &fault)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let mut daemon = Daemon {
        child,
        state: state.path().into(),
    };
    let client = Client::new(state.path());
    daemon.ready(&client);
    let mut profile = Profile::new("Retry cleanup").unwrap();
    profile
        .devices
        .insert(DEVICE_ID.into(), DeviceSettings::default());
    let profile = save(&client, profile);
    client
        .request(Request::StartMicrophone {
            source: "logilux_qa_baseline.monitor".into(),
            profile_id: profile.id,
            device_id: DEVICE_ID.into(),
            expected_revision: profile.revision,
        })
        .unwrap();
    let initial_mic = progressing_microphone(&client, 0);
    let mic = initial_mic.output;
    assert!(start(&client, &profile, DEVICE_ID, &platform.sink).is_err());
    let leftovers = || {
        fs::read_dir(state.path())
            .unwrap()
            .filter(|entry| {
                let path = entry.as_ref().unwrap().path();
                path.file_name().unwrap().to_str().is_some_and(|name| {
                    name.starts_with("playback-") && name.ends_with("-monitor.owner")
                })
            })
            .count()
    };
    assert_eq!(
        leftovers(),
        1,
        "unconfirmed cleanup must retain its monitor owner"
    );
    let failed = snapshot(&client);
    assert_eq!(failed.playback.phase, "Failed");
    assert!(failed.playback.error.is_some());
    assert_eq!(failed.voice.output, mic);
    fs::remove_file(fault).unwrap();
    let retry = start(&client, &profile, DEVICE_ID, &platform.sink).unwrap_err();
    assert!(retry.to_string().contains("Stop EQ to finish cleanup"));
    assert_eq!(leftovers(), 1);
    let stopped = playback(client.request(Request::StopPlaybackEq).unwrap());
    assert_eq!(stopped.phase, "Stopped");
    assert!(stopped.error.is_none());
    assert_eq!(leftovers(), 0, "Stop must retry failed-start cleanup");
    assert!(
        !logilux::audio::sinks()
            .unwrap()
            .iter()
            .any(|sink| sink.name.starts_with("logilux_headphones_"))
    );
    assert_eq!(
        progressing_microphone(&client, initial_mic.frames).output,
        mic
    );
    client.request(Request::StopMicrophone).unwrap();
}
#[test]
#[ignore = "requires tests/private_audio.py; kills only an owned daemon"]
fn private_daemon_restart_recovers_playback_export_and_keeps_saved_profile() {
    let _serial = SERIAL.lock().unwrap();
    assert_private_audio();
    let state = tempfile::Builder::new()
        .permissions(fs::Permissions::from_mode(0o700))
        .tempdir()
        .unwrap();
    let platform = Platform::new();
    let mut daemon = Daemon::spawn(state.path(), platform.sysfs());
    let client = Client::new(state.path());
    daemon.ready(&client);
    let profile = save(&client, Profile::new("Saved crash owner").unwrap());
    let output = playback(start(&client, &profile, DEVICE_ID, &platform.sink).unwrap()).output;
    assert!(client.request(Request::ShutdownIfIdle).is_err());
    daemon.child.kill().unwrap();
    daemon.child.wait().unwrap();
    assert!(
        logilux::audio::sinks()
            .unwrap()
            .iter()
            .any(|sink| sink.name == output)
    );
    // Preserve the actual crash leftovers; replacing this child handle must not
    // invoke the cleanup guard before the new daemon has recovered them.
    daemon.child = Daemon::command(state.path(), platform.sysfs())
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let recovered = daemon.ready(&client);
    assert_eq!(
        recovered
            .profiles
            .iter()
            .find(|saved| saved.id == profile.id)
            .unwrap()
            .revision,
        profile.revision
    );
    assert_eq!(recovered.playback.phase, "Stopped");
    assert!(recovered.playback.error.is_none());
    assert!(
        !logilux::audio::sinks()
            .unwrap()
            .iter()
            .any(|sink| sink.name == output)
    );
    assert!(!fs::read_dir(state.path()).unwrap().any(|entry| {
        entry
            .unwrap()
            .path()
            .extension()
            .is_some_and(|ext| ext == "fifo" || ext == "owner")
    }));
    let retry = playback(start(&client, &profile, DEVICE_ID, &platform.sink).unwrap());
    assert_eq!(retry.phase, "Running");
    assert_ne!(retry.output, output);
    playback(client.request(Request::StopPlaybackEq).unwrap());
    client.request(Request::ShutdownIfIdle).unwrap();
    let end = std::time::Instant::now() + std::time::Duration::from_secs(2);
    loop {
        if daemon.child.try_wait().unwrap().is_some() {
            break;
        }
        assert!(std::time::Instant::now() < end);
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

#[test]
#[ignore = "owned child entry used only by the fault-injection parent"]
fn embedded_audio_service_entry() {
    if std::env::var("LOGILUX_QA_EMBEDDED_SERVICE").as_deref() != Ok("1") {
        return;
    }
    assert_private_audio();
    let state = std::path::PathBuf::from(std::env::var_os("LOGILUX_QA_SERVICE_STATE").unwrap());
    let sysfs = std::path::PathBuf::from(std::env::var_os("LOGILUX_QA_SERVICE_SYSFS").unwrap());
    Service::bind_with_platform(
        &state,
        env!("CARGO_BIN_EXE_logilux-audio"),
        env!("CARGO_BIN_EXE_logilux"),
        &sysfs,
    )
    .unwrap()
    .run_until(Arc::new(AtomicBool::new(false)))
    .unwrap();
}

#[test]
#[ignore = "requires tests/private_audio.py; owned synthetic output only"]
fn saved_surround_formats_render_directional_pcm_and_require_restart() {
    verify_surround_formats(SurroundStart::Export);
}

#[test]
#[ignore = "requires tests/private_audio.py --wireplumber-eq-leases and the built LADSPA module"]
fn saved_surround_formats_use_existing_multichannel_streams_and_update_live() {
    assert_eq!(
        std::env::var("LOGILUX_PRIVATE_EQ_LEASES").as_deref(),
        Ok("1")
    );
    verify_surround_formats(SurroundStart::Direct);
}

#[test]
#[ignore = "requires tests/private_audio.py --wireplumber-eq-leases --legacy-surround-policy"]
fn automatic_surround_exports_when_only_previous_policy_is_loaded() {
    assert_private_audio();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
    loop {
        let result = std::process::Command::new("pw-metadata")
            .arg("-l")
            .output()
            .unwrap();
        assert!(result.status.success());
        let metadata = String::from_utf8_lossy(&result.stdout);
        let count = |marker: &str| {
            let prefix = format!("Found \"{marker}\" metadata ");
            metadata
                .lines()
                .filter(|line| line.starts_with(&prefix))
                .count()
        };
        assert_eq!(count("logilux-in-place-surround-v5"), 0);
        if count("logilux-in-place-surround-v4") == 1 {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "Previous surround policy did not load"
        );
        std::thread::sleep(std::time::Duration::from_millis(25));
    }
    verify_surround_formats(SurroundStart::PreviousPolicy);
}

#[test]
#[ignore = "requires tests/private_audio.py; owned synthetic output only"]
fn saved_surround_formats_fall_back_after_the_late_helper_releases() {
    verify_surround_formats(SurroundStart::LateHelper);
}

#[test]
#[ignore = "requires an owned private audio clock"]
fn direct_surround_retains_its_curve_after_graph_rate_changes() {
    verify_surround_formats(SurroundStart::ClockChanges);
}

#[test]
#[ignore = "requires tests/private_audio.py --wireplumber-eq-leases and the built LADSPA module"]
fn direct_surround_accepts_51_side_channels_on_the_original_output() {
    verify_surround_formats(SurroundStart::SideChannels);
}

#[test]
#[ignore = "requires tests/private_audio.py --wireplumber-eq-leases and the built LADSPA module"]
fn direct_surround_can_start_before_a_player_opens_the_headset() {
    verify_surround_formats(SurroundStart::BeforeStream);
}

#[test]
#[ignore = "requires tests/private_audio.py; replaces only an owned synthetic output"]
fn direct_surround_releases_a_replaced_output_and_allows_restart() {
    use std::{
        process::{Command, Stdio},
        time::{Duration, Instant},
    };

    let _serial = SERIAL.lock().unwrap();
    assert_private_audio();
    let mut server = RunningService::start();
    let client = server.client();
    let mut profile = Profile::new("Reconnect during surround playback").unwrap();
    profile.devices.insert(
        DEVICE_ID.into(),
        DeviceSettings {
            playback_layout: PlaybackLayout::Surround51,
            ..Default::default()
        },
    );
    let profile = save(&client, profile);
    let output = server.output().to_owned();
    let start_waiting = || {
        let status = playback(
            start_on(
                &client,
                &profile,
                DEVICE_ID,
                &output,
                SurroundOutput::Headset,
            )
            .unwrap(),
        );
        assert!(status.in_place);
        assert_eq!(
            status.surround_activity,
            Some(SurroundActivity::WaitingForStream)
        );
        status.target.unwrap()
    };
    let mut previous = start_waiting();
    for attach in [false, true] {
        let player = attach.then(|| {
            let player = AudioChild(
                Command::new("pacat")
                    .args([
                        "--raw",
                        "--format=float32le",
                        "--rate=48000",
                        "--channels=6",
                        "--channel-map=front-left,front-right,front-center,lfe,rear-left,rear-right",
                        &format!("--device={output}"),
                    ])
                    .stdin(fs::File::open("/dev/zero").unwrap())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
                    .unwrap(),
            );
            let deadline = Instant::now() + Duration::from_secs(3);
            loop {
                let active = snapshot(&client).playback;
                if active.surround_activity == Some(SurroundActivity::Attached) {
                    break;
                }
                assert!(Instant::now() < deadline, "{active:?}");
                std::thread::sleep(Duration::from_millis(20));
            }
            player
        });
        server.platform.as_mut().unwrap().replace_output();

        let deadline = Instant::now() + Duration::from_secs(3);
        let ended = loop {
            let active = snapshot(&client).playback;
            if matches!(active.phase.as_str(), "Stopped" | "Failed") {
                break active;
            }
            assert!(Instant::now() < deadline, "{active:?}");
            std::thread::sleep(Duration::from_millis(20));
        };
        assert_eq!(ended.phase, "Stopped", "{ended:?}");
        assert_eq!(ended.surround_activity, None);
        assert!(
            ended
                .error
                .as_deref()
                .is_some_and(|message| message.contains("disconnected")),
            "{ended:?}"
        );

        let stale = start_observed(
            &client,
            &profile,
            DEVICE_ID,
            &output,
            VolumeTarget {
                index: previous.index,
                serial: Some(previous.serial),
            },
            SurroundOutput::Headset,
        )
        .unwrap_err();
        assert!(
            stale.to_string().contains("selected audio output changed"),
            "{stale}"
        );
        drop(player);
        let replacement = start_waiting();
        assert_eq!(replacement.name, previous.name);
        assert_ne!(replacement.serial, previous.serial);
        previous = replacement;
    }
    let stopped = playback(client.request(Request::StopPlaybackEq).unwrap());
    assert_eq!(stopped.phase, "Stopped", "{stopped:?}");
    assert!(stopped.error.is_none(), "{stopped:?}");
}

#[test]
#[ignore = "requires an owned private WirePlumber restart"]
fn direct_surround_51_recovers_the_last_applied_curve_after_policy_restart() {
    verify_surround_formats(SurroundStart::PolicyRestart(PlaybackLayout::Surround51));
}

#[test]
#[ignore = "requires an owned private WirePlumber restart"]
fn direct_surround_71_recovers_the_last_applied_curve_after_policy_restart() {
    verify_surround_formats(SurroundStart::PolicyRestart(PlaybackLayout::Surround71));
}

enum SurroundStart {
    Export,
    PreviousPolicy,
    Direct,
    BeforeStream,
    ClockChanges,
    PolicyRestart(PlaybackLayout),
    LateHelper,
    SideChannels,
}

fn verify_surround_formats(mode: SurroundStart) {
    use std::{
        process::{Command, Stdio},
        time::{Duration, Instant},
    };

    struct ForcedSetting(&'static str);
    impl ForcedSetting {
        fn set(&self, value: &str) -> std::process::ExitStatus {
            Command::new("pw-metadata")
                .args(["-n", "settings", "0", self.0, value])
                .stdout(Stdio::null())
                .status()
                .unwrap()
        }
    }
    impl Drop for ForcedSetting {
        fn drop(&mut self) {
            self.set("0");
        }
    }

    let _serial = SERIAL.lock().unwrap();
    assert_private_audio();
    let clock = matches!(mode, SurroundStart::ClockChanges).then(|| {
        let clock = ForcedSetting("clock.force-rate");
        assert!(clock.set("48000").success());
        clock
    });
    let restart = matches!(mode, SurroundStart::PolicyRestart(_)).then(|| {
        let path =
            std::path::PathBuf::from(std::env::var_os("LOGILUX_PRIVATE_WP_RESTART").unwrap());
        let runtime = std::path::PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR").unwrap());
        assert_eq!(path.parent(), runtime.parent());
        path
    });
    let side_channels = matches!(mode, SurroundStart::SideChannels);
    let before_stream = matches!(mode, SurroundStart::BeforeStream);
    let direct = side_channels
        || matches!(
            mode,
            SurroundStart::Direct
                | SurroundStart::BeforeStream
                | SurroundStart::ClockChanges
                | SurroundStart::PolicyRestart(_)
        );
    let wrap_helper = |script: &str| {
        let directory = tempfile::tempdir().unwrap();
        let helper = directory.path().join("helper");
        std::os::unix::fs::symlink(
            env!("CARGO_BIN_EXE_logilux-audio"),
            directory.path().join("real-helper"),
        )
        .unwrap();
        fs::write(&helper, script).unwrap();
        fs::set_permissions(&helper, fs::Permissions::from_mode(0o700)).unwrap();
        directory
    };
    let late_helper = matches!(mode, SurroundStart::LateHelper).then(|| {
        wrap_helper(
            r#"#!/bin/sh
set -eu
folder=${0%/*}
case "$1" in
    status-surround)
        printf 'inactive\n'
        exit 0
        ;;
    start-surround)
        printf 'started\n' >> "$folder/order"
        cat >/dev/null
        printf 'released\n' >> "$folder/order"
        exit 0
        ;;
    playback)
        printf 'export\n' >> "$folder/order"
        ;;
esac
exec "$folder/real-helper" "$@"
"#,
        )
    });
    let status_helper = direct.then(|| {
        let directory = wrap_helper(
            r#"#!/bin/sh
set -eu
folder=${0%/*}
if [ "$1" = status-surround ] && [ -f "$folder/observation" ]; then
    case "$(cat "$folder/observation")" in
        missing) printf 'inactive\n'; exit 0 ;;
        timeout) exec sleep 1 ;;
    esac
fi
if [ "$1" = start-surround ]; then
    exec python3 "$folder/surround_update_proxy.py" "$folder/real-helper" "$@"
fi
exec "$folder/real-helper" "$@"
"#,
        );
        fs::write(
            directory.path().join("surround_update_proxy.py"),
            include_str!("support/surround_update_proxy.py"),
        )
        .unwrap();
        directory
    });
    // Both surround periods exceed an 8 KiB pipe even at 1024 frames.
    let quantum = ForcedSetting("clock.force-quantum");
    assert!(quantum.set("2048").success());
    let server = match late_helper.as_ref().or(status_helper.as_ref()) {
        Some(directory) => RunningService::start_with_helper(&directory.path().join("helper")),
        None => RunningService::start(),
    };
    let client = server.client();
    let outputs = || {
        let mut names: Vec<_> = logilux::audio::sinks()
            .unwrap()
            .into_iter()
            .map(|sink| sink.name)
            .collect();
        names.sort();
        names
    };
    let before = outputs();
    let assert_default_output = || {
        let result = Command::new("pactl")
            .arg("get-default-sink")
            .output()
            .unwrap();
        assert!(result.status.success(), "{result:?}");
        assert_eq!(result.stdout, b"logilux_qa_baseline\n");
    };
    let sink_index = |name: &str| {
        let result = Command::new("pactl")
            .args(["--format=json", "list", "sinks"])
            .output()
            .unwrap();
        assert!(result.status.success());
        let sinks: Vec<serde_json::Value> = serde_json::from_slice(&result.stdout).unwrap();
        sinks
            .iter()
            .find(|sink| sink["name"] == name)
            .and_then(|sink| sink["index"].as_u64())
            .unwrap_or_else(|| panic!("Missing fixture sink {name}"))
    };
    let associated_sink = direct.then(|| sink_index(server.output()));
    let find_stream = |stream_name: &str| {
        let result = Command::new("pactl")
            .args(["--format=json", "list", "sink-inputs"])
            .output()
            .unwrap();
        assert!(result.status.success());
        let entries: Vec<serde_json::Value> = serde_json::from_slice(&result.stdout).unwrap();
        entries.iter().find_map(|entry| {
            (entry["properties"]["media.name"] == stream_name)
                .then(|| (entry["index"].clone(), entry["sink"].clone()))
        })
    };
    let wait_for_headset_stream = |stream_name: &str| {
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            if let Some((index, sink)) = find_stream(stream_name)
                && sink.as_u64() == associated_sink
            {
                return (index, sink);
            }
            assert!(
                Instant::now() < deadline,
                "Generated playback did not reach the associated headset sink"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    };
    let mut profile = Profile::new("Surround playback").unwrap();
    let mut settings = DeviceSettings {
        playback_layout: PlaybackLayout::Surround51,
        ..Default::default()
    };
    for (layout, positions) in [
        (
            PlaybackLayout::Surround51,
            if side_channels {
                "front-left,front-right,front-center,lfe,side-left,side-right"
            } else {
                "front-left,front-right,front-center,lfe,rear-left,rear-right"
            },
        ),
        (
            PlaybackLayout::Surround71,
            "front-left,front-right,front-center,lfe,rear-left,rear-right,side-left,side-right",
        ),
    ] {
        if (clock.is_some() && layout != PlaybackLayout::Surround71)
            || (side_channels && layout != PlaybackLayout::Surround51)
            || matches!(mode, SurroundStart::PolicyRestart(selected) if selected != layout)
        {
            continue;
        }
        settings.playback_layout = layout;
        let test_levels = matches!(
            mode,
            SurroundStart::Direct | SurroundStart::Export | SurroundStart::PreviousPolicy
        );
        let test_center = test_levels || restart.is_some() || clock.is_some();
        let port = positions.split(',').count() - 1;
        settings.surround_levels = Default::default();
        settings.surround_room = SurroundRoom::Gaming;
        if test_levels {
            settings.surround_room = SurroundRoom::Entertainment;
            settings.surround_levels.0[port] = 0;
        }
        profile.devices.insert(DEVICE_ID.into(), settings.clone());
        profile = save(&client, profile);
        let helper_order = late_helper.as_ref().map(|directory| {
            let path = directory.path().join("order");
            fs::File::create(&path).unwrap();
            path
        });
        if !direct {
            assert_default_output();
        }
        let early_route = if before_stream {
            let waiting = playback(
                start_on(
                    &client,
                    &profile,
                    DEVICE_ID,
                    server.output(),
                    SurroundOutput::Headset,
                )
                .unwrap(),
            );
            assert!(waiting.in_place);
            assert_eq!(waiting.output, server.output());
            assert_eq!(
                waiting.surround_activity,
                Some(SurroundActivity::WaitingForStream)
            );
            assert_eq!(outputs(), before);
            Some(waiting)
        } else if !direct {
            let selection = if matches!(mode, SurroundStart::Export) {
                SurroundOutput::LogiluxHeadphones
            } else {
                SurroundOutput::Automatic
            };
            Some(playback(
                start_on(&client, &profile, DEVICE_ID, server.output(), selection).unwrap(),
            ))
        } else {
            None
        };
        if let Some(path) = helper_order {
            assert_eq!(
                fs::read_to_string(path).unwrap(),
                "started\nreleased\nexport\n"
            );
        }
        let stereo = before_stream.then(|| {
            let name = format!("logilux-qa-stereo-{}", uuid::Uuid::new_v4().simple());
            let player = AudioChild(
                Command::new("pacat")
                    .args([
                        "--raw",
                        "--format=float32le",
                        "--rate=48000",
                        "--channels=2",
                        "--channel-map=front-left,front-right",
                        &format!("--stream-name={name}"),
                        &format!("--device={}", server.output()),
                    ])
                    .stdin(fs::File::open("/dev/zero").unwrap())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
                    .unwrap(),
            );
            let original = wait_for_headset_stream(&name);
            // Give the worker a full surround observation while only stereo plays.
            std::thread::sleep(Duration::from_millis(1250));
            let state = snapshot(&client).playback;
            assert_eq!(
                state.surround_activity,
                Some(SurroundActivity::WaitingForStream)
            );
            assert!(state.in_place);
            assert_eq!(find_stream(&name), Some(original.clone()));
            assert_eq!(outputs(), before);
            (player, name, original)
        });
        let destination = early_route
            .as_ref()
            .map_or_else(|| server.output(), |active| active.output.as_str());

        let frequencies = [if direct { 1000.0 } else { 600.0 }, 1100.0, 1700.0, 2400.0];
        let count = positions.split(',').count();
        let data = server.state.path().join("surround.f32");
        let source_rate = if direct && restart.is_none() && layout == PlaybackLayout::Surround71 {
            44100
        } else {
            48000
        };
        let duration = match mode {
            SurroundStart::ClockChanges => 22,
            SurroundStart::PolicyRestart(_) => 20,
            SurroundStart::Direct => 16,
            SurroundStart::Export | SurroundStart::PreviousPolicy => 30,
            SurroundStart::BeforeStream | SurroundStart::SideChannels => 12,
            _ => 4,
        };
        let frames: Vec<_> = (0..source_rate * duration)
            .flat_map(|frame| {
                (0..count).flat_map(move |channel| {
                    let sample = if test_center && channel == 2 {
                        0.07 * (std::f64::consts::TAU * frame as f64 * 400.
                            / f64::from(source_rate))
                        .sin()
                    } else if test_levels && channel == 3 {
                        let time = std::f64::consts::TAU * frame as f64 / f64::from(source_rate);
                        0.03 * ((80. * time).sin() + (140. * time).sin())
                    } else if channel < 4 {
                        0.
                    } else {
                        0.1 * (std::f64::consts::TAU * frame as f64 * frequencies[channel - 4]
                            / f64::from(source_rate))
                        .sin()
                    };
                    (sample as f32).to_le_bytes()
                })
            })
            .collect();
        fs::write(&data, &frames).unwrap();
        let capture = server.state.path().join("consumer.f32");
        let _recorder = AudioChild(
            Command::new("parec")
                .args([
                    "--raw",
                    "--format=float32le",
                    "--rate=48000",
                    "--channels=2",
                    "--no-remap",
                    "--no-remix",
                    "--latency-msec=10",
                    &format!("--device={}.monitor", server.output()),
                ])
                .stdout(fs::File::create(&capture).unwrap())
                .stderr(Stdio::null())
                .spawn()
                .unwrap(),
        );
        let stream_name = format!("logilux-qa-playback-{}", uuid::Uuid::new_v4().simple());
        let _producer = AudioChild(
            Command::new("pacat")
                .args([
                    "--raw",
                    "--format=float32le",
                    &format!("--rate={source_rate}"),
                    &format!("--stream-name={stream_name}"),
                    &format!("--channels={count}"),
                    &format!("--channel-map={positions}"),
                    &format!("--device={destination}"),
                ])
                .args((!direct).then_some("--latency-msec=25"))
                .args((!direct).then_some("--no-remap"))
                .args((!direct).then_some("--no-remix"))
                .stdin(fs::File::open(&data).unwrap())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .unwrap(),
        );
        let stream_route = || find_stream(&stream_name);
        let wait_for_stream = || wait_for_headset_stream(&stream_name);
        let original_stream = direct.then(wait_for_stream);
        let active = if before_stream {
            let expected = early_route.unwrap();
            let deadline = Instant::now() + Duration::from_secs(3);
            loop {
                let status = snapshot(&client).playback;
                assert_eq!(status.owner, expected.owner);
                assert_eq!(status.output, expected.output);
                assert!(status.in_place && status.error.is_none(), "{status:?}");
                if status.surround_activity == Some(SurroundActivity::Attached) {
                    break status;
                }
                assert!(
                    Instant::now() < deadline,
                    "Expected attached surround: {status:?}"
                );
                std::thread::sleep(Duration::from_millis(25));
            }
        } else {
            early_route.unwrap_or_else(|| {
                playback(start(&client, &profile, DEVICE_ID, server.output()).unwrap())
            })
        };
        assert_eq!(active.layout, layout);
        assert_eq!(active.in_place, direct, "{active:?}");
        if direct {
            assert_eq!(active.output, server.output());
            assert_eq!(active.surround_activity, Some(SurroundActivity::Attached));
            assert_eq!(outputs(), before);
        } else {
            assert_eq!(active.surround_activity, None);
        }

        let measure_window = |steady: &[[u8; 8]], rate: u32| {
            let level = |ear: usize, frequency: f64| {
                let mut real = 0.0;
                let mut imag = 0.0;
                for (i, frame) in steady.iter().enumerate() {
                    let sample = f32::from_le_bytes(frame.as_chunks::<4>().0[ear]);
                    assert!(sample.is_finite() && sample.abs() <= 1.0);
                    let phase = std::f64::consts::TAU * i as f64 * frequency / f64::from(rate);
                    real += f64::from(sample) * phase.cos();
                    imag += f64::from(sample) * phase.sin();
                }
                2. * real.hypot(imag) / steady.len() as f64
            };
            let center = if test_center {
                (level(0, 400.) + level(1, 400.)) / 2.
            } else {
                0.
            };
            let levels = frequencies[..count - 4]
                .iter()
                .enumerate()
                .map(|(port, &hz)| (hz, level(port % 2, hz), level(1 - port % 2, hz)))
                .collect::<Vec<_>>();
            let lfe =
                test_levels.then(|| [level(0, 80.), level(1, 80.), level(0, 140.), level(1, 140.)]);
            (levels, center, lfe)
        };
        let measure =
            |after,
             expected_ratio: Option<(f64, std::ops::RangeInclusive<f64>)>,
             muted: Option<usize>,
             expected_center: Option<(f64, std::ops::RangeInclusive<f64>)>| {
                let deadline = Instant::now() + Duration::from_secs(3);
                let mut last_levels = Vec::new();
                let mut last_center = 0.;
                let mut last_lfe = None;
                loop {
                    let captured = fs::read(&capture).unwrap();
                    let frames = captured.as_chunks::<8>().0;
                    if frames.len() >= after + 24000 {
                        let (prior_levels, prior_center, prior_lfe) = measure_window(
                            &frames[frames.len() - 24000..frames.len() - 12000],
                            48000,
                        );
                        (last_levels, last_center, last_lfe) =
                            measure_window(&frames[frames.len() - 12000..], 48000);
                        let valid =
                            |levels: &[(f64, f64, f64)], center: f64, lfe: Option<[f64; 4]>| {
                                levels.iter().enumerate().all(|(port, &(_, near, far))| {
                                    if Some(port) == muted {
                                        near < 0.002 && far < 0.002
                                    } else {
                                        near > 0.020 && far > 0.004 && near > 1.6 * far
                                    }
                                }) && expected_ratio.as_ref().is_none_or(|(before, ratio)| {
                                    ratio.contains(&(levels[0].1 / before))
                                }) && (!test_center || center > 0.002)
                                    && expected_center.as_ref().is_none_or(|(before, ratio)| {
                                        ratio.contains(&(center / before))
                                    })
                                    && lfe.is_none_or(|[left, right, left_dip, right_dip]| {
                                        // The generated 0.03-amplitude 80 Hz tone should settle
                                        // near 0.055 in both ears. An absolute floor prevents
                                        // partial startup windows from becoming references.
                                        (0.048..=0.062).contains(&left)
                                            && (0.048..=0.062).contains(&right)
                                            && (0.9..=1.1).contains(&(left / right))
                                            && (15.0..=40.0).contains(&(left / left_dip))
                                            && (15.0..=40.0).contains(&(right / right_dip))
                                    })
                            };
                        // A single window can contain only the end of startup, yet
                        // exceed the directional floor. Require two complete stable
                        // windows before using their magnitude as a gain reference.
                        let stable =
                            |before: f64, after: f64| (0.9..=1.1).contains(&(after / before));
                        let stable_levels = prior_levels.iter().zip(&last_levels).enumerate().all(
                            |(port, (prior, last))| {
                                Some(port) == muted
                                    || (stable(prior.1, last.1) && stable(prior.2, last.2))
                            },
                        );
                        if valid(&prior_levels, prior_center, prior_lfe)
                            && valid(&last_levels, last_center, last_lfe)
                            && stable_levels
                            && (!test_center || stable(prior_center, last_center))
                        {
                            if let Some([left, right, left_dip, right_dip]) = last_lfe {
                                println!(
                                    "{layout:?} LFE 80/140 Hz left {:.2}, right {:.2}",
                                    left / left_dip,
                                    right / right_dip
                                );
                            }
                            return (frames.len(), last_levels[0].1, last_center);
                        }
                    }
                    if Instant::now() >= deadline {
                        let status = snapshot(&client).playback;
                        panic!(
                            "Missing directional {layout:?} audio after {} captured frames. Frequency, near ear, far ear: {last_levels:?}. Expected ratio and reference: {expected_ratio:?}. Center: {last_center:?}, expected {expected_center:?}. LFE: {last_lfe:?}. Playback status: {status:?}",
                            frames.len()
                        );
                    }
                    std::thread::sleep(Duration::from_millis(20));
                }
            };
        // A capture can have startup audio even when successive spectral
        // windows look stable. Compare both routes with the steady independent
        // renderer at the original stream rate and saved mix. This also checks
        // that the direct graph has loaded the current speaker voicing.
        let reference = if test_levels {
            let mut renderer =
                logilux::playback::SurroundStream::at_rate(layout, source_rate).unwrap();
            renderer
                .set_mix(settings.surround_levels, settings.surround_room)
                .unwrap();
            let rendered: Vec<[u8; 8]> = frames
                .chunks_exact(count * 4)
                .take((source_rate / 2) as usize)
                .map(|frame| {
                    let mut channels = [0.; 8];
                    for (sample, word) in channels.iter_mut().zip(frame.as_chunks::<4>().0) {
                        *sample = f32::from_le_bytes(*word);
                    }
                    let [left, right] = renderer.render_frame(&channels);
                    let mut stereo = [0; 8];
                    stereo[..4].copy_from_slice(&left.to_le_bytes());
                    stereo[4..].copy_from_slice(&right.to_le_bytes());
                    stereo
                })
                .collect();
            let (levels, center, _) =
                measure_window(&rendered[(source_rate / 4) as usize..], source_rate);
            Some((levels[0].1, center))
        } else {
            None
        };
        // A direct player starts before EQ attaches. Measure only frames
        // recorded after the service has confirmed the new graph.
        let after_start = fs::metadata(&capture).unwrap().len() as usize / 8;
        assert_eq!(active.levels, settings.surround_levels);
        assert_eq!(active.room, settings.surround_room);
        let (initial_level, initial_center) = if test_levels {
            // The saved mute and Entertainment room must affect PCM at startup.
            let (_, rear, center) = measure(
                after_start,
                reference.map(|(rear, _)| (rear, 0.9..=1.1)),
                Some(port - 4),
                reference.map(|(_, center)| (center, 0.9..=1.1)),
            );
            let settings = profile.devices.get_mut(DEVICE_ID).unwrap();
            settings.surround_levels.0[port] = 10;
            settings.surround_room = SurroundRoom::Gaming;
            profile = save(&client, profile);
            let restored = playback(update(&client, &profile, DEVICE_ID).unwrap());
            assert_eq!(restored.levels, Default::default());
            assert_eq!(restored.room, SurroundRoom::Gaming);
            assert_eq!(restored.output, active.output);
            let after = fs::metadata(&capture).unwrap().len() as usize / 8;
            let rear_weight = if layout == PlaybackLayout::Surround51 {
                1.467
            } else {
                1.484
            };
            let (_, rear, center) = measure(
                after,
                Some((rear, 0.9 / rear_weight..=1.1 / rear_weight)),
                None,
                Some((center, 0.9 / 0.795..=1.1 / 0.795)),
            );
            (rear, center)
        } else {
            let (_, rear, center) = measure(after_start, None, None, None);
            (rear, center)
        };
        if test_levels {
            // Mute the last surround speaker in the canonical input order.
            // In 7.1 this exercises the side pair rather than the rear pair.
            profile
                .devices
                .get_mut(DEVICE_ID)
                .unwrap()
                .surround_levels
                .0[port] = 0;
            profile = save(&client, profile);
            let applied = playback(update(&client, &profile, DEVICE_ID).unwrap());
            assert_eq!(applied.owner.as_ref().unwrap().revision, profile.revision);
            assert_eq!(applied.levels.0[port], 0);
            assert_eq!(applied.output, active.output);
            let after = fs::metadata(&capture).unwrap().len() as usize / 8;
            measure(
                after,
                Some((initial_level, 0.9..=1.1)),
                Some(port - 4),
                None,
            );

            profile
                .devices
                .get_mut(DEVICE_ID)
                .unwrap()
                .surround_levels
                .0[port] = 10;
            profile = save(&client, profile);
            let restored = playback(update(&client, &profile, DEVICE_ID).unwrap());
            assert_eq!(restored.levels, Default::default());
            assert_eq!(restored.output, active.output);
            let after = fs::metadata(&capture).unwrap().len() as usize / 8;
            measure(after, Some((initial_level, 0.9..=1.1)), None, None);

            profile.devices.get_mut(DEVICE_ID).unwrap().surround_room = SurroundRoom::Sports;
            profile = save(&client, profile);
            let sports = playback(update(&client, &profile, DEVICE_ID).unwrap());
            assert_eq!(sports.room, SurroundRoom::Sports);
            assert_eq!(sports.output, active.output);
            let after = fs::metadata(&capture).unwrap().len() as usize / 8;
            measure(
                after,
                Some((initial_level, 0.9..=1.1)),
                None,
                Some((initial_center, 1.37..=1.68)),
            );
            profile.devices.get_mut(DEVICE_ID).unwrap().surround_room = SurroundRoom::Gaming;
            profile = save(&client, profile);
            let restored = playback(update(&client, &profile, DEVICE_ID).unwrap());
            assert_eq!(restored.room, SurroundRoom::Gaming);
            assert_eq!(restored.output, active.output);
            let after = fs::metadata(&capture).unwrap().len() as usize / 8;
            measure(
                after,
                Some((initial_level, 0.9..=1.1)),
                None,
                Some((initial_center, 0.9..=1.1)),
            );
        }
        if !direct {
            assert_default_output();
        }
        if direct {
            if restart.is_some() || clock.is_some() {
                profile.devices.get_mut(DEVICE_ID).unwrap().surround_room = SurroundRoom::Sports;
                profile = save(&client, profile);
                let sports = playback(update(&client, &profile, DEVICE_ID).unwrap());
                assert_eq!(sports.room, SurroundRoom::Sports);
                assert_eq!(sports.gains, active.gains);
                assert_eq!(sports.levels, active.levels);
                let after = fs::metadata(&capture).unwrap().len() as usize / 8;
                measure(
                    after,
                    Some((initial_level, 0.9..=1.1)),
                    None,
                    Some((initial_center, 1.37..=1.68)),
                );
            }
            profile.devices.get_mut(DEVICE_ID).unwrap().eq[5] = 6.;
            if restart.is_some() || clock.is_some() {
                profile
                    .devices
                    .get_mut(DEVICE_ID)
                    .unwrap()
                    .surround_levels
                    .0[port] = 11;
            }
            profile = save(&client, profile);
            let applied = playback(update(&client, &profile, DEVICE_ID).unwrap());
            assert_eq!(applied.owner.as_ref().unwrap().revision, profile.revision);
            assert_eq!(applied.gains[5], 6.);
            assert_eq!(applied.levels, profile.devices[DEVICE_ID].surround_levels);
            assert_eq!(applied.room, profile.devices[DEVICE_ID].surround_room);
            let after = fs::metadata(&capture).unwrap().len() as usize / 8;
            let (_, _, applied_center) =
                measure(after, Some((initial_level, 1.8..=2.2)), None, None);
            let recovered_center =
                || (restart.is_some() || clock.is_some()).then_some((applied_center, 0.9..=1.1));
            assert_eq!(Some(wait_for_stream()), original_stream);
            assert_eq!(outputs(), before);

            if let Some(restart) = &restart {
                profile.devices.get_mut(DEVICE_ID).unwrap().eq[5] = 9.;
                profile.devices.get_mut(DEVICE_ID).unwrap().surround_room =
                    SurroundRoom::Entertainment;
                profile
                    .devices
                    .get_mut(DEVICE_ID)
                    .unwrap()
                    .surround_levels
                    .0[port] = 0;
                profile = save(&client, profile);
                let policy_serial = || {
                    let result = Command::new("pw-dump").output().unwrap();
                    assert!(result.status.success());
                    let inventory: Vec<serde_json::Value> =
                        serde_json::from_slice(&result.stdout).unwrap();
                    inventory.iter().find_map(|object| {
                        let props = object
                            .get("props")
                            .or_else(|| object["info"].get("props"))?;
                        (props["metadata.name"] == "logilux-in-place-surround-v5")
                            .then(|| props["object.serial"].clone())
                            .filter(|serial| !serial.is_null())
                    })
                };
                let original_policy = policy_serial().expect("surround policy metadata");
                fs::File::create(restart).unwrap();
                let deadline = Instant::now() + Duration::from_secs(5);
                loop {
                    let current = snapshot(&client).playback;
                    assert_eq!(current.phase, "Running", "{current:?}");
                    assert!(current.error.is_none(), "{current:?}");
                    if policy_serial().is_some_and(|serial| serial != original_policy)
                        && current.surround_activity == Some(SurroundActivity::Attached)
                    {
                        assert_eq!(current.gains, applied.gains);
                        assert_eq!(current.levels, applied.levels);
                        assert_eq!(current.room, applied.room);
                        assert_eq!(current.owner, applied.owner);
                        break;
                    }
                    assert!(
                        Instant::now() < deadline,
                        "Surround did not recover: {current:?}"
                    );
                    std::thread::sleep(Duration::from_millis(25));
                }
                assert_eq!(Some(wait_for_stream()), original_stream);
                assert_eq!(outputs(), before);
                let after = fs::metadata(&capture).unwrap().len() as usize / 8;
                measure(
                    after,
                    Some((initial_level, 1.8..=2.2)),
                    None,
                    recovered_center(),
                );
            }

            let stream_index = original_stream.as_ref().unwrap().0.to_string();
            let move_stream = |destination| {
                let expected_sink = sink_index(destination);
                let original_index = &original_stream.as_ref().unwrap().0;
                let deadline = Instant::now() + Duration::from_secs(2);
                loop {
                    let result = Command::new("pactl")
                        .args(["move-sink-input", &stream_index, destination])
                        .output()
                        .unwrap();
                    assert!(result.status.success(), "{result:?}");
                    // A successful Pulse request can leave WirePlumber's
                    // route unchanged. Verify the move before testing the lease.
                    let attempt = deadline.min(Instant::now() + Duration::from_millis(200));
                    while Instant::now() < attempt {
                        if let Some((index, sink)) = stream_route()
                            && &index == original_index
                            && sink.as_u64() == Some(expected_sink)
                        {
                            return;
                        }
                        std::thread::sleep(Duration::from_millis(15));
                    }
                    assert!(
                        Instant::now() < deadline,
                        "The original player did not move to {destination}; observed {:?}",
                        stream_route()
                    );
                }
            };
            let wait_for_receipt = |state: &str| {
                let deadline = Instant::now() + Duration::from_secs(2);
                let prefix = format!("value:'{state}:");
                loop {
                    let result = Command::new("pw-metadata")
                        .args(["-n", "logilux-in-place-surround-v5"])
                        .output()
                        .unwrap();
                    assert!(result.status.success(), "{result:?}");
                    let metadata = String::from_utf8_lossy(&result.stdout);
                    if metadata.contains(&prefix) {
                        break;
                    }
                    if Instant::now() >= deadline {
                        let inputs = Command::new("pactl")
                            .args(["--format=json", "list", "sink-inputs"])
                            .output()
                            .unwrap();
                        panic!(
                            "Expected {state}: {metadata}\nPlayback stream routes: {}",
                            String::from_utf8_lossy(&inputs.stdout)
                        );
                    }
                    std::thread::sleep(Duration::from_millis(10));
                }
            };
            let wait_for_activity = |expected| {
                let deadline = Instant::now() + Duration::from_secs(3);
                loop {
                    let status = snapshot(&client).playback;
                    assert_eq!(status.phase, "Running", "{status:?}");
                    if status.surround_activity == Some(expected) {
                        return;
                    }
                    assert!(
                        Instant::now() < deadline,
                        "Expected surround activity {expected:?}; got {status:?}"
                    );
                    std::thread::sleep(Duration::from_millis(25));
                }
            };
            if let Some(clock) = &clock {
                profile.devices.get_mut(DEVICE_ID).unwrap().eq[5] = 9.;
                profile = save(&client, profile);
                for rate in [176400, 192000, 96000, 44100, 88200, 48000] {
                    assert!(clock.set(&rate.to_string()).success());
                    let deadline = Instant::now() + Duration::from_secs(3);
                    loop {
                        let dump = Command::new("pw-dump").output().unwrap();
                        assert!(dump.status.success());
                        let nodes: Vec<serde_json::Value> =
                            serde_json::from_slice(&dump.stdout).unwrap();
                        let negotiated = nodes
                            .iter()
                            .find(|node| node["info"]["props"]["node.name"] == server.output())
                            .and_then(|node| node["info"]["params"]["Format"].as_array());
                        if negotiated.is_some_and(|formats| {
                            formats.iter().any(|format| format["rate"] == rate)
                        }) {
                            break;
                        }
                        assert!(
                            Instant::now() < deadline,
                            "Expected headset graph rate {rate} Hz"
                        );
                        std::thread::sleep(Duration::from_millis(25));
                    }
                    let after = fs::metadata(&capture).unwrap().len() as usize / 8;
                    measure(
                        after,
                        Some((initial_level, 1.8..=2.2)),
                        None,
                        recovered_center(),
                    );
                    wait_for_activity(SurroundActivity::Attached);
                    let current = snapshot(&client).playback;
                    assert_eq!(current.owner, applied.owner, "{current:?}");
                    assert_eq!(current.gains, applied.gains, "{current:?}");
                    assert_eq!(current.levels, applied.levels, "{current:?}");
                    assert_eq!(current.room, applied.room, "{current:?}");
                    assert_eq!(
                        current.surround_activity,
                        Some(SurroundActivity::Attached),
                        "{current:?}"
                    );
                    assert_eq!(Some(wait_for_stream()), original_stream);
                    assert_eq!(outputs(), before);
                    println!("Measured the same applied surround route at {rate} Hz");
                }
            }
            if layout == PlaybackLayout::Surround51 {
                let observation = status_helper.as_ref().unwrap().path().join("observation");
                for injected in ["missing", "timeout"] {
                    fs::write(&observation, injected).unwrap();
                    wait_for_activity(SurroundActivity::Checking);
                    let checking = snapshot(&client).playback;
                    assert!(checking.error.is_none(), "{checking:?}");
                    assert_eq!(checking.gains, applied.gains);
                    assert_eq!(checking.owner, applied.owner);
                    assert_eq!(Some(wait_for_stream()), original_stream);
                    fs::remove_file(&observation).unwrap();
                    wait_for_activity(SurroundActivity::Attached);
                    let resumed = snapshot(&client).playback;
                    assert_eq!(resumed.gains, applied.gains);
                    assert_eq!(resumed.owner, applied.owner);
                    assert_eq!(outputs(), before);
                }
            }
            move_stream("logilux_qa_baseline");
            wait_for_receipt("ready");
            wait_for_activity(SurroundActivity::WaitingForStream);
            if clock.is_none() && restart.is_none() {
                profile.devices.get_mut(DEVICE_ID).unwrap().eq[5] = 9.;
                profile.devices.get_mut(DEVICE_ID).unwrap().surround_room =
                    SurroundRoom::Entertainment;
                profile
                    .devices
                    .get_mut(DEVICE_ID)
                    .unwrap()
                    .surround_levels
                    .0[port] = 0;
                profile = save(&client, profile);
            }
            assert!(
                update(&client, &profile, DEVICE_ID)
                    .unwrap_err()
                    .to_string()
                    .contains("matching surround stream")
            );
            let waiting = snapshot(&client).playback;
            assert_eq!(waiting.phase, "Running");
            assert_eq!(waiting.gains, applied.gains);
            assert_eq!(waiting.levels, applied.levels);
            assert_eq!(waiting.room, applied.room);
            assert_eq!(waiting.owner.unwrap().revision + 1, profile.revision);
            move_stream(server.output());
            wait_for_receipt("attached");
            wait_for_activity(SurroundActivity::Attached);
            assert_eq!(Some(wait_for_stream()), original_stream);
            let after = fs::metadata(&capture).unwrap().len() as usize / 8;
            measure(
                after,
                Some((initial_level, 1.8..=2.2)),
                None,
                recovered_center(),
            );
            if layout == PlaybackLayout::Surround51 {
                let marker = status_helper
                    .as_ref()
                    .unwrap()
                    .path()
                    .join("move-before-update");
                let request = (
                    stream_index.parse::<u64>().unwrap(),
                    sink_index("logilux_qa_baseline"),
                );
                fs::write(&marker, serde_json::to_string(&request).unwrap()).unwrap();
                let error = update(&client, &profile, DEVICE_ID).unwrap_err();
                assert!(
                    !marker.exists(),
                    "The test did not reach the native curve writer"
                );
                assert!(
                    error.to_string().contains("matching surround stream"),
                    "{error}"
                );
                wait_for_activity(SurroundActivity::WaitingForStream);
                assert_eq!(snapshot(&client).playback.owner, applied.owner);
                move_stream(server.output());
                wait_for_activity(SurroundActivity::Attached);
                assert_eq!(Some(wait_for_stream()), original_stream);
                let previous = snapshot(&client).playback;
                assert_eq!(previous.owner, applied.owner);
                assert_eq!(previous.gains, applied.gains);
                assert_eq!(previous.levels, applied.levels);
                assert_eq!(previous.room, applied.room);
                let after = fs::metadata(&capture).unwrap().len() as usize / 8;
                measure(
                    after,
                    Some((initial_level, 1.8..=2.2)),
                    None,
                    recovered_center(),
                );
            }
            if layout == PlaybackLayout::Surround51 || clock.is_some() || restart.is_some() {
                let accepted = playback(update(&client, &profile, DEVICE_ID).unwrap());
                assert_eq!(accepted.owner.unwrap().revision, profile.revision);
                assert_eq!(accepted.gains[5], 9.);
                assert_eq!(accepted.levels, profile.devices[DEVICE_ID].surround_levels);
                assert_eq!(accepted.room, profile.devices[DEVICE_ID].surround_room);
            }
        }

        profile.devices.get_mut(DEVICE_ID).unwrap().playback_layout = PlaybackLayout::Stereo;
        profile = save(&client, profile);
        assert!(
            update(&client, &profile, DEVICE_ID)
                .unwrap_err()
                .to_string()
                .contains("change its format")
        );
        assert_eq!(snapshot(&client).playback.output, active.output);
        assert_eq!(snapshot(&client).playback.layout, layout);
        let stopped = playback(client.request(Request::StopPlaybackEq).unwrap());
        assert!(stopped.error.is_none());
        assert_eq!(stopped.surround_activity, None);
        assert_eq!(outputs(), before);
        if direct {
            assert_eq!(Some(wait_for_stream()), original_stream);
        } else {
            assert_default_output();
        }
        if before_stream {
            profile.devices.get_mut(DEVICE_ID).unwrap().playback_layout = layout;
            profile = save(&client, profile);
            let exported = playback(
                start_on(
                    &client,
                    &profile,
                    DEVICE_ID,
                    server.output(),
                    SurroundOutput::LogiluxHeadphones,
                )
                .unwrap(),
            );
            assert!(!exported.in_place);
            assert!(exported.output.starts_with("logilux_headphones_"));
            assert_eq!(Some(wait_for_stream()), original_stream);
            let stopped = playback(client.request(Request::StopPlaybackEq).unwrap());
            assert!(stopped.error.is_none());
            assert_eq!(outputs(), before);
            assert_default_output();
        }
        if let Some((_player, name, original)) = stereo {
            assert_eq!(find_stream(&name), Some(original));
        }
    }
}
