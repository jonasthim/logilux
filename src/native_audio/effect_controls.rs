//! Hold or update an in-place effect on a verified PipeWire device.
use super::{ffi, graph_clock::GraphClock, stream::Properties};
use libspa_sys as spa;
use logilux::{
    capture::{SourceLayout, SourceTarget},
    dsp::{
        VoiceConfig, VoiceStream,
        direct_meter::{Activation, Meter, graph_is_active},
        pipewire::{self, EQ_NAMES, STEREO_EQ_NAMES, VOICE_CONTROL_NAMES},
    },
    error::{Error, Result},
    model::{PlaybackLayout, StereoPresentation, SurroundLevels, SurroundRoom},
    playback::PlaybackMix,
    voice::direct_journal,
};
use pipewire_sys as pw;
use serde::Deserialize;
use std::{
    cell::UnsafeCell,
    collections::{HashMap, HashSet},
    ffi::{CStr, CString, OsStr, OsString, c_char, c_void},
    fs::File,
    io::{self, Read, Write},
    mem::zeroed,
    os::{
        fd::{AsFd, AsRawFd, IntoRawFd},
        linux::net::SocketAddrExt,
        unix::{
            ffi::OsStrExt,
            net::{SocketAddr, UnixStream},
        },
    },
    path::{Path, PathBuf},
    ptr::{null, null_mut},
    time::{Duration, Instant},
};
use uuid::Uuid;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Spec {
    sink: String,
    serial: u64,
    graph: Uuid,
    gains: [f32; 10],
    #[serde(default)]
    stereo_presentation: StereoPresentation,
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct MicrophoneSpec {
    source: SourceTarget,
    graph: Uuid,
    config: VoiceConfig,
    #[serde(default)]
    report_cookie: bool,
    #[serde(default)]
    report_update_status: bool,
    #[serde(default)]
    server_cookie: Option<u32>,
    #[serde(default)]
    receipt_required: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SurroundSpec {
    sink: String,
    serial: u64,
    graph: Uuid,
    gains: [f32; 10],
    layout: PlaybackLayout,
    levels: SurroundLevels,
    room: SurroundRoom,
    request: Option<Uuid>,
}

struct SurroundReceipt {
    attached: bool,
    curve: Uuid,
}

fn curve_property(
    revision: Uuid,
    gains: &[f32],
    levels: SurroundLevels,
    room: SurroundRoom,
) -> String {
    serde_json::json!({ "revision": revision.simple().to_string(), "gains": gains, "levels": levels, "room": room as u8 }).to_string()
}

struct SurroundInput {
    reader: File,
    bytes: [u8; PlaybackMix::FRAME_BYTES],
    buffered: usize,
    confirmed: PlaybackMix,
}

impl SurroundInput {
    fn new(confirmed: PlaybackMix) -> Result<Self> {
        Ok(Self {
            reader: File::from(io::stdin().as_fd().try_clone_to_owned()?),
            bytes: [0; PlaybackMix::FRAME_BYTES],
            buffered: 0,
            confirmed,
        })
    }

    fn request(&mut self, session: &mut Session) -> Result<bool> {
        let count = match self.reader.read(&mut self.bytes[self.buffered..]) {
            Err(error) if error.kind() == io::ErrorKind::Interrupted => return Ok(false),
            other => other?,
        };
        if count == 0 {
            if self.buffered != 0 {
                return Err(Error::Protocol("Incomplete surround EQ update".into()));
            }
            return Ok(true);
        }
        self.buffered += count;
        if self.buffered == self.bytes.len() {
            self.buffered = 0;
            let status = match PlaybackMix::decode(self.bytes) {
                Err(_) => "Curve rejected\n",
                Ok(mix) if session.update_surround_curve(mix, self.confirmed)? => {
                    self.confirmed = mix;
                    logilux::playback::SURROUND_CURVE_VERIFIED
                }
                Ok(_) => logilux::playback::SURROUND_CURVE_DEFERRED,
            };
            io::stdout().write_all(status.as_bytes())?;
            io::stdout().flush()?;
        }
        Ok(false)
    }
}

#[derive(Clone, Copy)]
enum Kind {
    Playback,
    Microphone(SourceLayout),
    Surround {
        layout: &'static str,
        request: Uuid,
        challenge: Option<Uuid>,
        levels: SurroundLevels,
        room: SurroundRoom,
    },
}

impl Kind {
    fn class(self) -> &'static str {
        match self {
            Self::Playback | Self::Surround { .. } => "Audio/Sink",
            Self::Microphone(_) => "Audio/Source",
        }
    }

    fn endpoint(self) -> &'static str {
        match self {
            Self::Microphone(_) => "microphone input",
            Self::Playback | Self::Surround { .. } => "audio output",
        }
    }

    fn disconnected(self) -> Error {
        unavailable(&format!(
            "Selected PipeWire {} disconnected",
            self.endpoint()
        ))
    }

    fn marker(self) -> &'static str {
        match self {
            Self::Playback => "logilux-in-place-eq-v2",
            Self::Microphone(SourceLayout::Stereo | SourceLayout::AuxStereo) => {
                "logilux-in-place-stereo-mic-v4"
            }
            Self::Microphone(_) => "logilux-in-place-mic-v4",
            Self::Surround { .. } => "logilux-in-place-surround-v3",
        }
    }
}

#[derive(Clone)]
struct Effect {
    name: String,
    serial: u64,
    graph: Uuid,
    kind: Kind,
    expected: Vec<f32>,
    meter: bool,
    receipt_required: bool,
}

#[derive(Default)]
struct MicrophoneClock {
    rate: Option<u32>,
    forced_rate: Option<u32>,
    generation: u64,
}

impl MicrophoneClock {
    fn effective_rate(&self) -> Option<u32> {
        self.forced_rate.or(self.rate)
    }

    fn update(&mut self, key: Option<&CStr>, rate: Option<u32>) {
        let previous = self.effective_rate();
        match key {
            Some(key) if key == c"clock.rate" => self.rate = rate,
            Some(key) if key == c"clock.force-rate" => self.forced_rate = rate,
            None => {
                self.rate = None;
                self.forced_rate = None;
            }
            _ => {}
        }
        if self.effective_rate() != previous {
            self.generation = self.generation.wrapping_add(1);
        }
    }
}

struct Watch {
    effect: Effect,
    core_cookie: Option<u32>,
    microphone_readback_supported: bool,
    microphone_receipt_compatible: bool,
    microphone_receipt: Option<Meter>,
    controls: Vec<CString>,
    target: Option<(u32, u32)>,
    target_removed: bool,
    policy: Option<(u32, u32, u64)>,
    retirement_policy: Option<(u32, u32, u64)>,
    microphone_receipt_policy: Option<(u32, u32, u64)>,
    policy_conflict: bool,
    microphone_policy_lost: bool,
    retirement_key: Option<CString>,
    retirement_confirmed: bool,
    settings: Option<(u32, u32, u64)>,
    profiler: Option<(u32, u32, u64)>,
    microphone_clock: MicrophoneClock,
    receipt_key: Option<CString>,
    receipt: Option<SurroundReceipt>,
    lease: bool,
    bound: bool,
    audio_convert: bool,
    playing: bool,
    playing_generation: u64,
    capture_links: HashMap<u32, CaptureLink>,
    capture_link_resources: HashSet<u32>,
    setup_capture_nodes: HashSet<u32>,
    values: Vec<Option<f32>>,
    props_sequence: Option<i32>,
    done: Option<i32>,
    error: Option<Error>,
}

fn unavailable(message: &str) -> Error {
    Error::Unavailable(message.into())
}

impl Effect {
    fn playback(spec: Spec) -> Result<Self> {
        if spec.sink.starts_with("logilux_headphones_")
            || !spec.gains.iter().all(|gain| (-12.0..=12.0).contains(gain))
        {
            return Err(Error::Protocol("Invalid in-place EQ request".into()));
        }
        Ok(Self {
            name: spec.sink,
            serial: spec.serial,
            graph: spec.graph,
            kind: Kind::Playback,
            expected: spec
                .gains
                .into_iter()
                .chain([spec.stereo_presentation as u8 as f32])
                .collect(),
            meter: false,
            receipt_required: false,
        })
    }

    fn microphone(spec: MicrophoneSpec) -> Result<Self> {
        if spec.source.monitor || logilux::audio::is_processed_source(&spec.source.node) {
            return Err(Error::Protocol(
                "Invalid in-place microphone request".into(),
            ));
        }
        VoiceStream::new(&spec.config)?;
        let mut expected = pipewire::voice_controls(&spec.config);
        if spec.receipt_required {
            expected[0] = pipewire::RECEIPT_CONTROL_VERSION;
        }
        Ok(Self {
            name: spec.source.node,
            serial: spec.source.serial,
            graph: spec.graph,
            kind: Kind::Microphone(spec.source.layout),
            expected: expected.into(),
            meter: spec.receipt_required
                || std::env::var_os(logilux::dsp::direct_meter::HELPER_ENV).is_some(),
            receipt_required: spec.receipt_required,
        })
    }

    fn surround(spec: SurroundSpec, challenge: Option<Uuid>) -> Result<Self> {
        PlaybackMix {
            gains: spec.gains,
            levels: spec.levels,
            room: spec.room,
            stereo_presentation: StereoPresentation::Off,
        }
        .validate()?;
        let request = spec.request.unwrap_or_else(Uuid::new_v4);
        if request.is_nil() {
            return Err(Error::Protocol("Invalid direct surround request ID".into()));
        }
        let layout = match spec.layout {
            PlaybackLayout::Surround51 => "5.1",
            PlaybackLayout::Surround71 => "7.1",
            PlaybackLayout::Stereo => {
                return Err(unavailable("Surround requires a multichannel layout"));
            }
        };
        let mut effect = Self::playback(Spec {
            sink: spec.sink,
            serial: spec.serial,
            graph: spec.graph,
            gains: spec.gains,
            stereo_presentation: StereoPresentation::Off,
        })?;
        effect.expected.truncate(EQ_NAMES.len());
        effect.kind = Kind::Surround {
            layout,
            request,
            challenge,
            levels: spec.levels,
            room: spec.room,
        };
        Ok(effect)
    }

    fn microphone_controls(&self, values: &[f32]) -> serde_json::Map<String, serde_json::Value> {
        use logilux::dsp::direct_meter;

        let mut controls = pipewire::microphone_control_object(values);
        if self.meter {
            controls.extend(
                direct_meter::PORTS
                    .into_iter()
                    .zip(direct_meter::controls(self.graph))
                    .map(|(name, value)| (name.into(), value.into())),
            );
        }
        controls
    }

    fn microphone_parameters(&self, values: &[f32]) -> String {
        let name = pipewire::microphone_instance_name(self.graph);
        let stereo = matches!(
            self.kind,
            Kind::Microphone(SourceLayout::Stereo | SourceLayout::AuxStereo)
        );
        let label = if stereo {
            pipewire::STEREO_MICROPHONE_LABEL
        } else {
            pipewire::MICROPHONE_LABEL
        };
        let mut graph = serde_json::json!({ "nodes": [{
            "type": "ladspa",
            "name": name,
            "label": label,
            "plugin": "liblogilux_pipewire_dsp",
            "control": self.microphone_controls(values)
        }] });
        if stereo {
            graph["inputs"] =
                serde_json::json!([format!("{name}:Left In"), format!("{name}:Right In")]);
            graph["outputs"] =
                serde_json::json!([format!("{name}:Left Out"), format!("{name}:Right Out")]);
        }
        graph.to_string()
    }
}

fn connect(effect: Effect, lease: bool) -> Result<Session> {
    connect_effect(effect, lease, None, None)
}

fn connect_effect(
    effect: Effect,
    lease: bool,
    retirement: Option<Uuid>,
    socket: Option<&Path>,
) -> Result<Session> {
    if effect.serial == 0
        || effect.graph.is_nil()
        || effect.name.is_empty()
        || effect.name.len() > 1024
        || effect.name.chars().any(char::is_control)
    {
        return Err(Error::Protocol("Invalid in-place audio target".into()));
    }
    let (graph_name, names): (String, &[&str]) = match effect.kind {
        Kind::Playback => (
            pipewire::equalizer_instance_name(effect.graph),
            STEREO_EQ_NAMES.as_slice(),
        ),
        Kind::Microphone(_) => (
            pipewire::microphone_instance_name(effect.graph),
            VOICE_CONTROL_NAMES,
        ),
        Kind::Surround { .. } => (String::new(), &[]),
    };
    let controls = names
        .iter()
        .map(|name| CString::new(format!("{graph_name}:{name}")).unwrap())
        .collect();
    let properties = match (lease, effect.kind, retirement) {
        (false, Kind::Microphone(_), Some(token)) => Some(Properties::new(&[
            (
                "logilux.mic.retire-instance",
                effect.graph.simple().to_string(),
            ),
            ("logilux.mic.retire-token", token.simple().to_string()),
        ])?),
        (false, _, _) => None,
        (true, Kind::Playback, _) => Some(Properties::new(&[
            ("application.name", "Logilux playback EQ".into()),
            ("logilux.eq.sink", effect.name.clone()),
            ("logilux.eq.serial", effect.serial.to_string()),
            ("logilux.eq.instance", effect.graph.simple().to_string()),
        ])?),
        (true, Kind::Microphone(_), _) => Some(Properties::new(&[
            ("application.name", "Logilux microphone effects".into()),
            ("logilux.mic.pending", effect.graph.simple().to_string()),
        ])?),
        (
            true,
            Kind::Surround {
                layout,
                request,
                challenge: Some(challenge),
                levels,
                room,
            },
            _,
        ) => Some(Properties::new(&[
            ("application.name", "Logilux surround".into()),
            ("logilux.surround.sink", effect.name.clone()),
            ("logilux.surround.serial", effect.serial.to_string()),
            (
                "logilux.surround.instance",
                effect.graph.simple().to_string(),
            ),
            ("logilux.surround.layout", layout.into()),
            ("logilux.surround.request", request.simple().to_string()),
            ("logilux.surround.challenge", challenge.simple().to_string()),
            (
                "logilux.surround.curve",
                curve_property(challenge, &effect.expected, levels, room),
            ),
        ])?),
        (
            true,
            Kind::Surround {
                challenge: None, ..
            },
            _,
        ) => {
            return Err(Error::Protocol(
                "Missing direct surround lease challenge".into(),
            ));
        }
    };
    let receipt_key = match effect.kind {
        Kind::Surround { request, .. } => {
            Some(CString::new(format!("logilux.surround.{}", request.simple())).unwrap())
        }
        _ => None,
    };
    let microphone_receipt =
        if matches!(effect.kind, Kind::Microphone(_)) && (effect.meter || retirement.is_some()) {
            Meter::connect_receipt(effect.graph)
        } else {
            None
        };
    Session::connect(
        Watch {
            effect,
            microphone_receipt,
            controls,
            target: None,
            target_removed: false,
            core_cookie: None,
            microphone_readback_supported: false,
            microphone_receipt_compatible: false,
            policy: None,
            retirement_policy: None,
            microphone_receipt_policy: None,
            policy_conflict: false,
            microphone_policy_lost: false,
            retirement_key: retirement.map(|token| {
                CString::new(format!("logilux.mic.retired.{}", token.simple())).unwrap()
            }),
            retirement_confirmed: false,
            settings: None,
            profiler: None,
            microphone_clock: MicrophoneClock::default(),
            receipt_key,
            receipt: None,
            lease,
            bound: false,
            audio_convert: false,
            playing: false,
            playing_generation: 0,
            capture_links: HashMap::new(),
            capture_link_resources: HashSet::new(),
            setup_capture_nodes: HashSet::new(),
            values: vec![None; names.len()],
            props_sequence: None,
            done: None,
            error: None,
        },
        properties,
        socket,
    )
}

pub(super) fn probe(spec: Spec) -> Result<()> {
    probe_effect(Effect::playback(spec)?, logilux::playback::EQ_POLICY)
}

pub(super) fn probe_microphone(spec: MicrophoneSpec) -> Result<()> {
    probe_effect(Effect::microphone(spec)?, logilux::voice::MIC_POLICY)
}

fn probe_effect(effect: Effect, protocol: &str) -> Result<()> {
    let mut session = connect(effect, false)?;
    session.sync()?;
    let microphone = matches!(session.state().effect.kind, Kind::Microphone(_));
    let needs_receipt = microphone && !session.state().microphone_readback_supported;
    let available = if needs_receipt && !session.state().microphone_receipt_compatible {
        "no"
    } else if !session.policy_available()
        || (needs_receipt && session.state().microphone_receipt_policy.is_none())
    {
        "no-policy"
    } else {
        session.bind_target()?;
        if session.state().audio_convert
            && (!microphone
                || (session.profiler_loaded
                    && session.state().profiler.is_some()
                    && session.verify_microphone_clock()?
                    && session.check_running_microphone_clock()?))
        {
            if needs_receipt { "receipt" } else { "yes" }
        } else {
            "no"
        }
    };
    println!("{protocol} {available}");
    Ok(())
}

pub(super) fn set(spec: Spec) -> Result<()> {
    let mut session = connect(Effect::playback(spec)?, false)?;
    session.bind_target()?;
    let warmup = if session.policy_available() {
        // A suspended adapter withdraws the control values until it is
        // negotiated again. The verified graph keeps its sink and instance.
        session.wait_for_graph("Selected sink has no matching Logilux EQ graph")?
    } else {
        session.require_graph()?;
        None
    };
    session.apply_curve()?;
    drop(warmup);
    println!("Verified");
    Ok(())
}

pub(super) fn start(spec: Spec) -> Result<()> {
    start_effect(Effect::playback(spec)?, false, None)
}

pub(super) fn verify_stereo_detached(spec: Spec) -> Result<()> {
    verify_detached(Effect::playback(spec)?, None, None)?;
    println!("Detached");
    Ok(())
}

pub(super) fn start_microphone(spec: MicrophoneSpec, handoff: bool) -> Result<()> {
    start_effect(Effect::microphone(spec.clone())?, handoff, Some(&spec))
}

pub(super) fn verify_microphone_detached(spec: MicrophoneSpec) -> Result<()> {
    let server_cookie = spec.server_cookie;
    let socket = std::env::var_os(direct_journal::RECOVERY_SOCKET_ENV).map(PathBuf::from);
    verify_detached(Effect::microphone(spec)?, server_cookie, socket.as_deref())?;
    println!("Detached");
    Ok(())
}

pub(super) fn start_surround(spec: SurroundSpec) -> Result<()> {
    let confirmed = PlaybackMix {
        gains: spec.gains,
        levels: spec.levels,
        room: spec.room,
        stereo_presentation: StereoPresentation::Off,
    };
    let effect = Effect::surround(spec, Some(Uuid::new_v4()))?;
    let mut session = connect(effect.clone(), true)?;
    session.bind_target()?;
    if !session.policy_available() {
        return Err(unavailable(
            "WirePlumber direct surround policy is unavailable",
        ));
    }
    session.wait_for_receipt(true)?;
    write!(std::io::stdout(), "{}", logilux::playback::HELPER_READY)?;
    std::io::stdout().flush()?;
    let mut input = SurroundInput::new(confirmed)?;
    let disconnected = match session.hold_lease(|session| input.request(session)) {
        Ok(()) => false,
        Err(error) if session.state().target_removed => {
            eprintln!("{error}");
            true
        }
        Err(error) => return Err(error),
    };

    let mut detached = connect(effect, false)?;
    // A normal Stop listens before releasing the lease. A disappearing output
    // can already have cleared its receipt. Verify absence in both cases.
    if !disconnected {
        detached.wait_for_receipt(true)?;
    }
    drop(session);
    detached.deadline = Instant::now() + Duration::from_millis(650);
    detached.wait_for_receipt(false)
}

pub(super) fn surround_status(spec: SurroundSpec) -> Result<()> {
    if spec.request.is_none() {
        return Err(Error::Protocol("Missing direct surround request ID".into()));
    }
    let mut session = connect(Effect::surround(spec, None)?, false)?;
    session.bind_target()?;
    if session.policy_available() {
        session.watch_receipt()?;
        session.sync()?;
    }
    let status = match (session.state().policy, session.state().receipt.as_ref()) {
        (None, _) => "unavailable",
        (Some((_, _, serial)), _) if session.metadata_serial != Some(serial) => {
            return Err(unavailable(
                "WirePlumber changed during the surround status check",
            ));
        }
        (_, Some(receipt)) if receipt.attached => "attached",
        (_, Some(_)) => "ready",
        (_, None) => "inactive",
    };
    println!("{status}");
    Ok(())
}

fn control_ready() -> Result<bool> {
    let mut stdin = libc::pollfd {
        fd: libc::STDIN_FILENO,
        events: libc::POLLIN,
        revents: 0,
    };
    let result = unsafe { libc::poll(&mut stdin, 1, 0) };
    if result < 0 {
        let error = std::io::Error::last_os_error();
        if error.kind() != std::io::ErrorKind::Interrupted {
            return Err(error.into());
        }
    }
    Ok(result > 0)
}

pub(super) fn set_microphone(spec: MicrophoneSpec) -> Result<()> {
    let report_update_status = spec.report_update_status;
    let unchanged = |error| -> Result<()> {
        if report_update_status {
            writeln!(
                std::io::stdout(),
                "{}{error}",
                logilux::voice::MICROPHONE_UPDATE_UNCHANGED
            )?;
            Ok(())
        } else {
            Err(error)
        }
    };
    let prepare = || -> Result<_> {
        let mut session = connect(Effect::microphone(spec)?, false)?;
        session.bind_target()?;
        session.require_microphone_readback()?;
        if !session.policy_available() {
            return Err(unavailable(
                "WirePlumber in-place microphone policy is unavailable",
            ));
        }
        if !session.verify_microphone_clock()? {
            return Err(unavailable(UNSUPPORTED_MICROPHONE_CLOCK));
        }
        let warmup =
            session.wait_for_graph("Selected input has no matching Logilux microphone graph")?;
        let previous: Vec<f32> = session
            .state()
            .values
            .iter()
            .map(|value| value.unwrap())
            .collect();
        // Confirm the rollback baseline before making a change.
        session.verify_values(&previous)?;
        Ok((session, warmup, previous))
    };
    let (mut session, _warmup, previous) = match prepare() {
        Ok(prepared) => prepared,
        Err(error) => return unchanged(error),
    };
    let expected = session.state().effect.expected.clone();
    if previous != expected {
        let compatible = pipewire::live_voice_edit(&previous, &expected, false).is_some()
            || (pipewire::live_voice_edit(&previous, &expected, true).is_some()
                // Crossing the dry boundary is transparent at the native rate.
                // Resampled graphs need replacement to keep dry PCM exact.
                && session.state().microphone_receipt.as_ref().is_some_and(|meter| matches!(
                    meter.activation(&previous), Activation::Active { matches_expected: true }
                ))
                && session.check_running_microphone_clock().is_ok_and(|supported| supported)
                && session.running_graph_clock().is_some_and(|(rate, _)| rate == 48000));
        let live = if compatible {
            // Give the running DSP time to accept the compatible edit while retaining
            // the remaining request budget for verified graph replacement.
            let deadline = session.deadline;
            session.deadline = deadline.min(Instant::now() + Duration::from_millis(300));
            let result = session
                .write_params(None, Some(&previous))
                .and_then(|_| session.verify_values(&expected));
            session.deadline = deadline;
            result.is_ok()
        } else {
            false
        };
        let updated = if live {
            Ok(())
        } else {
            session
                .write_microphone(&expected)
                .and_then(|_| session.verify_values(&expected))
        };
        if let Err(update_error) = updated {
            session.deadline = Instant::now() + Duration::from_millis(500);
            session.write_microphone(&previous)
                .and_then(|_| session.verify_values(&previous))
                .map_err(|rollback_error| Error::Unavailable(format!(
                    "Microphone update failed ({update_error}) and restoration failed ({rollback_error})"
                )))?;
            return unchanged(update_error);
        }
    }
    println!("Verified");
    Ok(())
}

fn start_effect(effect: Effect, handoff: bool, microphone: Option<&MicrophoneSpec>) -> Result<()> {
    let mut session = connect(effect.clone(), true)?;
    let journal = microphone
        .and_then(|_| std::env::var_os(direct_journal::STATE_ENV))
        .map(std::path::PathBuf::from);
    let server_cookie = if let Some(spec) = microphone {
        session.sync()?;
        session.require_microphone_readback()?;
        let cookie = session
            .state()
            .core_cookie
            .ok_or_else(|| unavailable("PipeWire did not identify its audio server"))?;
        if spec.report_cookie {
            let mut output = io::stdout();
            writeln!(output, "{cookie:08x}")?;
            output.flush()?;
        }
        Some(cookie)
    } else {
        None
    };
    session.bind_target()?;
    if !session.policy_available() {
        return Err(unavailable(
            "WirePlumber in-place audio policy is unavailable",
        ));
    }
    if let Kind::Microphone(layout) = effect.kind {
        if !session.verify_microphone_clock()? || !session.check_running_microphone_clock()? {
            return Err(unavailable(UNSUPPORTED_MICROPHONE_CLOCK));
        }
        if let (Some(state), Some(spec), Some(cookie)) = (&journal, microphone, server_cookie) {
            direct_journal::Record {
                source: spec.source.clone(),
                graph: effect.graph,
                server_cookie: cookie,
                socket: session
                    .socket
                    .as_ref()
                    .ok_or_else(|| unavailable("PipeWire did not identify its audio endpoint"))?
                    .clone(),
                peer: session.peer.clone(),
                config: spec.config.clone(),
                receipt_required: effect.receipt_required,
            }
            .write(state)?;
        }
        let properties = Properties::new(&[
            ("logilux.mic.source", effect.name.clone()),
            ("logilux.mic.serial", effect.serial.to_string()),
            ("logilux.mic.channels", layout.channels().len().to_string()),
            ("logilux.mic.instance", effect.graph.simple().to_string()),
            (
                "logilux.mic.controls",
                serde_json::Value::Object(effect.microphone_controls(&effect.expected)).to_string(),
            ),
        ])?;
        // Publish on the same core only after reporting its cookie.
        unsafe { properties.update_core(session.core)? };
    }
    let clock_generation = session.state().microphone_clock.generation;
    let missing = match effect.kind {
        Kind::Playback => "WirePlumber did not attach the Logilux EQ graph",
        Kind::Microphone(_) => "WirePlumber did not attach the Logilux microphone graph",
        Kind::Surround { .. } => return Err(unavailable("Surround uses a stream lease")),
    };
    let mut warmup = session.wait_for_graph(missing)?;
    if handoff && warmup.is_none() {
        warmup = Some(WarmupStream::start(
            session.core,
            effect.serial,
            effect.kind,
        )?);
    }
    let running_generation = match effect.kind {
        Kind::Playback => {
            session.apply_curve()?;
            None
        }
        Kind::Microphone(_) => {
            let generation = session.wait_for_graph_clock()?;
            session.verify_values(&effect.expected)?;
            if session.state().microphone_policy_lost {
                return Err(unavailable(
                    "WirePlumber changed while starting microphone effects",
                ));
            }
            if session.state().microphone_clock.generation != clock_generation
                || session.running_graph_generation() != Some(generation)
            {
                return Err(unavailable(
                    "PipeWire graph rate changed while starting microphone effects",
                ));
            }
            Some(generation)
        }
        Kind::Surround { .. } => unreachable!("surround uses a stream lease"),
    };
    if !handoff {
        drop(warmup.take());
    }
    write!(std::io::stdout(), "{}", logilux::playback::HELPER_READY)?;
    std::io::stdout().flush()?;
    if let Some(running_generation) = running_generation {
        let mut input = File::from(io::stdin().as_fd().try_clone_to_owned()?);
        let mut output = io::stdout();
        session.hold_lease(|session| {
            let mut query = [0];
            match input.read(&mut query) {
                Ok(0) => Ok(true),
                Ok(1) if query[0] == logilux::voice::MICROPHONE_ACTIVITY_QUERY => {
                    let activity =
                        session.microphone_activity(clock_generation, running_generation)?;
                    output.write_all(&[activity])?;
                    output.flush()?;
                    Ok(false)
                }
                Ok(1) if query[0] == logilux::voice::MICROPHONE_VERIFY_QUERY && handoff => {
                    let activity =
                        session.verify_microphone_activity(clock_generation, running_generation)?;
                    drop(warmup.take());
                    output.write_all(&[activity])?;
                    output.flush()?;
                    Ok(false)
                }
                Ok(_) => Err(Error::Protocol("Invalid microphone activity query".into())),
                Err(error) if error.kind() == io::ErrorKind::Interrupted => Ok(false),
                Err(error) => Err(error.into()),
            }
        })?;
    } else {
        session.hold_lease(|_| Ok(true))?;
    }
    // EOF can arrive before handoff verification. The stream still has to
    // be dropped while its PipeWire core is alive.
    drop(warmup);
    let socket = session.socket.clone();
    drop(session);
    let graph = effect.graph;
    verify_detached(effect, server_cookie, socket.as_deref())?;
    if let Some(state) = journal {
        direct_journal::remove(&state, graph)?;
    }
    Ok(())
}

fn verify_detached(
    effect: Effect,
    server_cookie: Option<u32>,
    socket: Option<&Path>,
) -> Result<()> {
    let microphone = matches!(effect.kind, Kind::Microphone(_));
    let graph = effect.graph;
    let mut detached = connect_effect(effect, false, microphone.then(Uuid::new_v4), socket)?;
    let budget = if microphone {
        logilux::voice::MICROPHONE_RETIREMENT_WINDOW
    } else {
        Duration::from_millis(650)
    };
    detached.deadline = Instant::now() + budget;
    detached.sync()?;
    if let Some(expected) = server_cookie {
        let actual = detached
            .state()
            .core_cookie
            .ok_or_else(|| unavailable("PipeWire did not identify its audio server"))?;
        if expected != actual {
            return if socket.is_some() && (!microphone || !graph_is_active(graph)?) {
                // The original endpoint now identifies a different core.
                Ok(())
            } else {
                Err(unavailable(
                    "The original PipeWire endpoint could not be verified",
                ))
            };
        }
    }
    if microphone {
        detached.verify_microphone_retirement()?;
    }
    if detached.state().effect.receipt_required {
        // The retirement marker confirms the policy removed the lease. The
        // graph address stays reserved for as long as any DSP instance runs.
        loop {
            if !graph_is_active(graph)? {
                return Ok(());
            }
            if Instant::now() >= detached.deadline {
                return Err(unavailable(
                    "The original microphone DSP activation is still present",
                ));
            }
            std::thread::sleep(Duration::from_millis(20));
            detached.sync()?;
        }
    }
    if detached.state().target.is_some() {
        detached.bind_target()?;
        // Suspension can hide controls while the adapter still has the
        // graph configured. Read them while the adapter stays running.
        let mut warmup = None;
        loop {
            if detached.state().playing {
                let generation = detached.state().playing_generation;
                detached.read_curve()?;
                if detached.state().playing_generation == generation
                    && detached.state().values.iter().all(Option::is_none)
                    && !matches!(
                        detached
                            .state()
                            .microphone_receipt
                            .as_ref()
                            .map(|meter| meter.activation(&[])),
                        Some(Activation::Active { .. } | Activation::Changing),
                    )
                    && (!microphone || !graph_is_active(graph)?)
                {
                    break;
                }
            } else {
                if warmup.is_none() {
                    warmup = Some(WarmupStream::start(
                        detached.core,
                        detached.state().effect.serial,
                        detached.state().effect.kind,
                    )?);
                }
                detached.sync()?;
            }
            if Instant::now() >= detached.deadline {
                return Err(unavailable(
                    "WirePlumber did not release the Logilux audio graph",
                ));
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    } else if microphone && graph_is_active(graph)? {
        return Err(unavailable(
            "The original microphone DSP activation is still present",
        ));
    }
    Ok(())
}

const UNSUPPORTED_MICROPHONE_CLOCK: &str = "Direct microphone effects require a supported PipeWire graph rate (16, 22.05, 24, 32, 44.1, 48, 88.2, 96, 176.4, or 192 kHz)";
const MICROPHONE_RETIREMENT_MARKER: &str = "logilux-in-place-mic-retirement-v1";
const MICROPHONE_RECEIPT_MARKER: &str = "logilux-in-place-mic-activation-v1";
const MICROPHONE_SETUP_NODE: &str = "logilux_microphone_setup";
const MICROPHONE_SETUP_MEDIA: &CStr = c"Logilux microphone setup";

#[derive(Clone, Copy, PartialEq, Eq)]
struct CaptureLink {
    source: u32,
    version: u32,
    serial: u64,
}

struct CaptureLinkState {
    source: u32,
    active_destination: Option<u32>,
    removed: bool,
}

impl CaptureLinkState {
    fn active_destination_for(&self, link: Option<&CaptureLink>, serial: u64) -> Option<u32> {
        link.filter(|link| link.serial == serial)?;
        self.active_destination
    }
}

struct CaptureLinkBinding {
    proxy: *mut pw::pw_proxy,
    hook: Box<spa::spa_hook>,
    state: Box<UnsafeCell<CaptureLinkState>>,
    proxy_hook: Box<spa::spa_hook>,
}

static CAPTURE_PROXY_EVENTS: pw::pw_proxy_events = {
    let mut events: pw::pw_proxy_events = unsafe { zeroed() };
    events.version = pw::PW_VERSION_PROXY_EVENTS;
    events.removed = Some(capture_link_removed);
    events
};

static CAPTURE_LINK_EVENTS: pw::pw_link_events = pw::pw_link_events {
    version: pw::PW_VERSION_LINK_EVENTS,
    info: Some(capture_link_info),
};

impl CaptureLinkBinding {
    // The listener runs on the same thread. Read only between dispatches.
    fn state(&self) -> &CaptureLinkState {
        unsafe { &*self.state.get() }
    }

    fn new(registry: *mut pw::pw_registry, id: u32, link: CaptureLink) -> Result<Self> {
        let proxy = unsafe {
            ffi::bind(
                registry,
                id,
                c"PipeWire:Interface:Link",
                link.version.min(pw::PW_VERSION_LINK),
            )?
        };
        if proxy.is_null() {
            return Err(unavailable(
                "Could not observe the selected PipeWire capture link",
            ));
        }
        let mut binding = Self {
            proxy: proxy.cast(),
            hook: Box::new(unsafe { zeroed() }),
            state: Box::new(UnsafeCell::new(CaptureLinkState {
                source: link.source,
                active_destination: None,
                removed: false,
            })),
            proxy_hook: Box::new(unsafe { zeroed() }),
        };
        let data = binding.state.get().cast();
        unsafe {
            pw::pw_proxy_add_listener(
                binding.proxy,
                &mut *binding.proxy_hook,
                &CAPTURE_PROXY_EVENTS,
                data,
            );
        }
        ffi::checked(unsafe {
            ffi::link_listen(proxy, &mut *binding.hook, &CAPTURE_LINK_EVENTS, data)?
        })?;
        Ok(binding)
    }
}

impl Drop for CaptureLinkBinding {
    fn drop(&mut self) {
        unsafe {
            ffi::remove_hook(&mut self.proxy_hook);
            ffi::remove_hook(&mut self.hook);
            pw::pw_proxy_destroy(self.proxy);
        }
    }
}

unsafe extern "C" fn capture_link_removed(data: *mut c_void) {
    let state = unsafe { &mut *data.cast::<CaptureLinkState>() };
    state.removed = true;
    state.active_destination = None;
}

unsafe extern "C" fn capture_link_info(data: *mut c_void, info: *const pw::pw_link_info) {
    if let Some(info) = unsafe { info.as_ref() }
        && info.change_mask & u64::from(pw::PW_LINK_CHANGE_MASK_STATE) != 0
    {
        let state = unsafe { &mut *data.cast::<CaptureLinkState>() };
        if state.removed {
            return;
        }
        state.active_destination = (info.output_node_id == state.source
            && info.state == pw::pw_link_state_PW_LINK_STATE_ACTIVE)
            .then_some(info.input_node_id);
    }
}

struct Session {
    state: Box<UnsafeCell<Watch>>,
    main_loop: *mut pw::pw_main_loop,
    loop_: *mut pw::pw_loop,
    context: *mut pw::pw_context,
    core: *mut pw::pw_core,
    socket: Option<PathBuf>,
    peer: Option<direct_journal::PipeWirePeer>,
    registry: *mut pw::pw_registry,
    node: *mut pw::pw_proxy,
    metadata: *mut pw::pw_proxy,
    metadata_serial: Option<u64>,
    profiler_loaded: bool,
    graph_clock: Option<(u64, GraphClock)>,
    capture_bindings: HashMap<(u32, u64), CaptureLinkBinding>,
    core_hook: Box<spa::spa_hook>,
    registry_hook: Box<spa::spa_hook>,
    node_hook: Box<spa::spa_hook>,
    metadata_hook: Box<spa::spa_hook>,
    _core_events: Box<pw::pw_core_events>,
    _registry_events: Box<pw::pw_registry_events>,
    _node_events: Box<pw::pw_node_events>,
    metadata_events: Box<pw::pw_metadata_events>,
    entered: bool,
    deadline: Instant,
}

fn context_property(context: *mut pw::pw_context, key: &CStr) -> Option<OsString> {
    let properties = unsafe { pw::pw_context_get_properties(context) };
    if properties.is_null() {
        return None;
    }
    let value = unsafe { pw::pw_properties_get(properties, key.as_ptr()) };
    (!value.is_null())
        .then(|| OsStr::from_bytes(unsafe { CStr::from_ptr(value) }.to_bytes()).to_owned())
}

fn remote_names(remote: &OsStr) -> Vec<OsString> {
    let bytes = remote.as_bytes();
    let mut root: spa::spa_json = unsafe { zeroed() };
    let mut list: spa::spa_json = unsafe { zeroed() };
    unsafe { spa::spa_json_init(&mut root, bytes.as_ptr().cast(), bytes.len()) };
    if unsafe { spa::spa_json_enter_array(&mut root, &mut list) } <= 0 {
        return vec![remote.to_owned()];
    }
    let mut names = Vec::new();
    let mut value = [0; 4096];
    while unsafe { spa::spa_json_get_string(&mut list, value.as_mut_ptr(), value.len() as i32) } > 0
    {
        let name = unsafe { CStr::from_ptr(value.as_ptr()) };
        names.push(OsStr::from_bytes(name.to_bytes()).to_owned());
    }
    names
}

fn connect_socket(path: &Path) -> std::io::Result<UnixStream> {
    match path.as_os_str().as_bytes().strip_prefix(b"@") {
        Some(name) => UnixStream::connect_addr(&SocketAddr::from_abstract_name(name)?),
        None => UnixStream::connect(path),
    }
}

fn connect_microphone(context: *mut pw::pw_context) -> Result<(PathBuf, UnixStream)> {
    let remote = std::env::var_os("PIPEWIRE_REMOTE")
        .filter(|name| !name.is_empty())
        .or_else(|| context_property(context, c"remote.name").filter(|name| !name.is_empty()))
        .unwrap_or_else(|| "pipewire-0".into());
    let manager =
        context_property(context, c"remote.intention").as_deref() == Some(OsStr::new("manager"));
    let runtime = ["PIPEWIRE_RUNTIME_DIR", "XDG_RUNTIME_DIR", "USERPROFILE"]
        .into_iter()
        .find_map(std::env::var_os)
        .map(PathBuf::from);
    let mut last_error = unavailable("PipeWire remote list contains no usable sockets");
    for name in remote_names(&remote) {
        let manager_name = (manager && !name.as_bytes().ends_with(b"-manager")).then(|| {
            let mut candidate = name.clone();
            candidate.push("-manager");
            candidate
        });
        for name in manager_name.into_iter().chain([name]) {
            let path = PathBuf::from(name);
            let paths = if direct_journal::valid_socket(&path) {
                vec![path]
            } else {
                runtime
                    .iter()
                    .map(|directory| directory.join(&path))
                    .chain([Path::new("/run/pipewire").join(&path)])
                    .collect()
            };
            for path in paths {
                let socket = if direct_journal::valid_socket(&path) {
                    path
                } else {
                    std::env::current_dir()?.join(path)
                };
                match connect_socket(&socket) {
                    Ok(stream) => return Ok((socket, stream)),
                    Err(error) => last_error = error.into(),
                }
            }
        }
    }
    Err(last_error)
}

fn pipewire_peer(socket: &UnixStream) -> Option<direct_journal::PipeWirePeer> {
    let mut credentials: libc::ucred = unsafe { zeroed() };
    let mut length = std::mem::size_of_val(&credentials) as libc::socklen_t;
    // SAFETY: Linux writes at most `length` bytes into the ucred buffer.
    let result = unsafe {
        libc::getsockopt(
            socket.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            (&mut credentials as *mut libc::ucred).cast(),
            &mut length,
        )
    };
    if result != 0 || length as usize != std::mem::size_of_val(&credentials) {
        return None;
    }
    direct_journal::PipeWirePeer::capture(u32::try_from(credentials.pid).ok()?)
}

impl Session {
    // This state is shared with callbacks dispatched by this session's loop.
    // Accessors borrow it only outside dispatch. No Rust reference into the
    // cell may survive a call that can dispatch those callbacks.
    fn state(&self) -> &Watch {
        unsafe { &*self.state.get() }
    }

    fn state_mut(&mut self) -> &mut Watch {
        unsafe { &mut *self.state.get() }
    }

    fn capture_linked(&self) -> bool {
        self.state().playing
            && self
                .capture_bindings
                .iter()
                .any(|(&(id, serial), binding)| {
                    binding
                        .state()
                        .active_destination_for(self.state().capture_links.get(&id), serial)
                        .is_some_and(|destination| {
                            !self.state().setup_capture_nodes.contains(&destination)
                        })
                })
    }

    fn watch_capture_links(&mut self) {
        let links: Vec<_> = self
            .state()
            .capture_links
            .iter()
            .map(|(&id, &link)| (id, link))
            .collect();
        // A global can disappear before the server processes its queued bind.
        // Keep the proxy until the server confirms removal so Drop cannot send
        // a destroy for a resource that was never created.
        self.capture_bindings
            .retain(|_, binding| !binding.state().removed);
        if let Some((source, _)) = self.state().target {
            for (id, link) in links {
                if link.source == source
                    && let std::collections::hash_map::Entry::Vacant(slot) =
                        self.capture_bindings.entry((id, link.serial))
                    && let Ok(binding) = CaptureLinkBinding::new(self.registry, id, link)
                {
                    slot.insert(binding);
                }
            }
        }
        let resources = self
            .capture_bindings
            .values()
            .map(|binding| unsafe { pw::pw_proxy_get_id(binding.proxy) })
            .collect();
        self.state_mut().capture_link_resources = resources;
    }

    fn policy_available(&self) -> bool {
        self.state().policy.is_some()
            && (!matches!(self.state().effect.kind, Kind::Microphone(_))
                || self.state().retirement_policy.is_some())
            && (!self.state().effect.receipt_required
                || self.state().microphone_receipt_policy.is_some())
    }

    fn require_microphone_readback(&self) -> Result<()> {
        if self.state().effect.receipt_required {
            if (self.state().microphone_receipt_compatible
                || self.state().microphone_readback_supported)
                && self.state().microphone_receipt.is_some()
            {
                return Ok(());
            }
            return Err(unavailable("The microphone DSP readback is unavailable"));
        }
        if !self.state().microphone_readback_supported {
            return Err(unavailable(UNSUPPORTED_MICROPHONE_READBACK));
        }
        Ok(())
    }

    fn verify_microphone_retirement(&mut self) -> Result<()> {
        const UNRETIRED: &str = "WirePlumber has not retired the Logilux microphone lease";
        const SNAPSHOT_INTERVAL: Duration = Duration::from_millis(80);
        let mut next_snapshot = Instant::now() + SNAPSHOT_INTERVAL;
        while Instant::now() < self.deadline {
            self.watch_metadata(self.state().retirement_policy)?;
            self.sync().map_err(|error| match error {
                Error::Timeout => unavailable(UNRETIRED),
                error => error,
            })?;
            if self.metadata_serial.is_some()
                && self.metadata_serial
                    == self.state().retirement_policy.map(|(_, _, serial)| serial)
                && self.state().retirement_confirmed
            {
                return Ok(());
            }
            let now = Instant::now();
            if now >= next_snapshot {
                // An older PipeWire server can miss a metadata notification.
                // The next bind reads the stored acknowledgement on the same core.
                self.unbind_metadata();
                next_snapshot = now + SNAPSHOT_INTERVAL;
            }
            std::thread::sleep(Duration::from_millis(15));
        }
        Err(unavailable(UNRETIRED))
    }

    fn connect(
        state: Watch,
        mut properties: Option<Properties>,
        socket: Option<&Path>,
    ) -> Result<Self> {
        let mut client = Self {
            state: Box::new(UnsafeCell::new(state)),
            main_loop: null_mut(),
            loop_: null_mut(),
            context: null_mut(),
            core: null_mut(),
            socket: None,
            peer: None,
            registry: null_mut(),
            node: null_mut(),
            metadata: null_mut(),
            metadata_serial: None,
            profiler_loaded: false,
            graph_clock: None,
            capture_bindings: HashMap::new(),
            core_hook: Box::new(unsafe { zeroed() }),
            registry_hook: Box::new(unsafe { zeroed() }),
            node_hook: Box::new(unsafe { zeroed() }),
            metadata_hook: Box::new(unsafe { zeroed() }),
            _core_events: Box::new(unsafe { zeroed() }),
            _registry_events: Box::new(unsafe { zeroed() }),
            _node_events: Box::new(unsafe { zeroed() }),
            metadata_events: Box::new(pw::pw_metadata_events {
                version: pw::PW_VERSION_METADATA_EVENTS,
                property: Some(metadata_property),
            }),
            entered: false,
            deadline: Instant::now() + Duration::from_secs(3),
        };
        client._core_events.done = Some(done);
        client._core_events.info = Some(core_info);
        client._core_events.error = Some(error);
        client._registry_events.global = Some(global);
        client._registry_events.global_remove = Some(removed);
        client._node_events.info = Some(info);
        client._node_events.param = Some(param);
        let data = client.state.get().cast();
        unsafe {
            pw::pw_init(null_mut(), null_mut());
            client.main_loop = pw::pw_main_loop_new(null());
            if client.main_loop.is_null() {
                return Err(unavailable("PipeWire main loop is unavailable"));
            }
            client.loop_ = pw::pw_main_loop_get_loop(client.main_loop);
            if client.loop_.is_null() {
                return Err(unavailable("PipeWire loop is unavailable"));
            }
            client.context = pw::pw_context_new(client.loop_, null_mut(), 0);
            if client.context.is_null() {
                return Err(unavailable("PipeWire context is unavailable"));
            }
            if matches!(client.state().effect.kind, Kind::Microphone(_)) {
                client.profiler_loaded = !pw::pw_context_load_module(
                    client.context,
                    c"libpipewire-module-profiler".as_ptr(),
                    null(),
                    null_mut(),
                )
                .is_null();
            }
            let connected = if let Some(socket) = socket {
                if !direct_journal::valid_socket(socket) {
                    return Err(unavailable("The saved PipeWire socket is invalid"));
                }
                Some((socket.to_owned(), connect_socket(socket)?))
            } else if client.state().lease
                && matches!(client.state().effect.kind, Kind::Microphone(_))
            {
                Some(connect_microphone(client.context)?)
            } else {
                None
            };
            if let Some((socket, stream)) = connected {
                client.peer = pipewire_peer(&stream);
                client.socket = Some(socket);
                client.core = pw::pw_context_connect_fd(
                    client.context,
                    stream.into_raw_fd(),
                    properties.as_mut().map_or_else(null_mut, Properties::take),
                    0,
                );
            } else {
                client.core = pw::pw_context_connect(
                    client.context,
                    properties.as_mut().map_or_else(null_mut, Properties::take),
                    0,
                );
            }
            if client.core.is_null() {
                return Err(unavailable("PipeWire connection is unavailable"));
            }
            ffi::checked(ffi::core_listen(
                client.core,
                &mut *client.core_hook,
                &*client._core_events,
                data,
            )?)?;
            client.registry = ffi::registry(client.core)?;
            if client.registry.is_null() {
                return Err(unavailable("PipeWire registry is unavailable"));
            }
            ffi::checked(ffi::registry_listen(
                client.registry,
                &mut *client.registry_hook,
                &*client._registry_events,
                data,
            )?)?;
            ffi::enter(client.loop_)?;
        }
        client.entered = true;
        Ok(client)
    }

    fn check_error(&mut self) -> Result<()> {
        if self.state().policy_conflict {
            return Err(unavailable("Multiple Logilux audio policies are active"));
        }
        self.state_mut().error.take().map_or(Ok(()), Err)
    }

    fn sync(&mut self) -> Result<()> {
        let seq = unsafe { ffi::barrier(self.core)? };
        ffi::checked(seq)?;
        loop {
            self.check_error()?;
            if self.state().done == Some(seq) {
                return Ok(());
            }
            if Instant::now() >= self.deadline {
                return Err(Error::Timeout);
            }
            ffi::checked(unsafe { ffi::iterate(self.loop_)? })?;
        }
    }

    fn bind_target(&mut self) -> Result<()> {
        self.sync()?;
        let (id, version) = self
            .state()
            .target
            .ok_or_else(|| self.state().effect.kind.disconnected())?;
        self.node =
            unsafe { ffi::bind(self.registry, id, c"PipeWire:Interface:Node", version)? }.cast();
        if self.node.is_null() {
            return Err(unavailable(&format!(
                "Could not bind the selected PipeWire {}",
                self.state().effect.kind.endpoint()
            )));
        }
        ffi::checked(unsafe {
            ffi::node_listen(
                self.node.cast(),
                &mut *self.node_hook,
                &*self._node_events,
                self.state.get().cast(),
            )?
        })?;
        self.sync()?;
        if !self.state().bound || unsafe { pw::pw_proxy_get_bound_id(self.node) } != id {
            return Err(unavailable(
                "Selected PipeWire device identity could not be verified",
            ));
        }
        Ok(())
    }

    fn read_curve(&mut self) -> Result<bool> {
        self.state_mut().values.fill(None);
        if self.state().effect.receipt_required {
            self.sync()?;
            if let Some(controls) = self
                .state()
                .microphone_receipt
                .as_ref()
                .and_then(Meter::active_controls)
            {
                for (value, control) in self.state_mut().values.iter_mut().zip(controls) {
                    *value = Some(control);
                }
                return Ok(true);
            }
            return Ok(false);
        }
        // The native transport assigns the sequence returned by enum_params.
        // A reply from a timed-out request can still arrive during this read.
        let sequence = unsafe { ffi::enum_node_props(self.node)? };
        ffi::checked(sequence)?;
        self.state_mut().props_sequence = Some(sequence);
        let result = self.sync();
        self.state_mut().props_sequence = None;
        result?;
        Ok(self.state().values.iter().all(Option::is_some))
    }

    fn bind_graph_clock(&mut self) -> Result<()> {
        let (id, version, serial) = self
            .state()
            .profiler
            .ok_or_else(|| unavailable("PipeWire does not expose a running graph clock"))?;
        let (target, _) = self
            .state()
            .target
            .ok_or_else(|| self.state().effect.kind.disconnected())?;
        self.graph_clock = Some((
            serial,
            GraphClock::bind(self.registry, id, version, target)?,
        ));
        Ok(())
    }

    fn running_graph_clock(&self) -> Option<(u32, u64)> {
        let (serial, clock) = self.graph_clock.as_ref()?;
        if self.state().profiler.map(|(_, _, current)| current) != Some(*serial) {
            return None;
        }
        clock.observed()
    }

    fn running_graph_generation(&self) -> Option<u64> {
        self.running_graph_clock().and_then(|(rate, generation)| {
            pipewire::supports_direct_microphone_rate(rate).then_some(generation)
        })
    }

    fn check_running_microphone_clock(&mut self) -> Result<bool> {
        self.bind_graph_clock()?;
        let deadline = self
            .deadline
            .min(Instant::now() + Duration::from_millis(250));
        while self.state().playing && Instant::now() < deadline {
            if let Some((rate, _)) = self.running_graph_clock() {
                return Ok(pipewire::supports_direct_microphone_rate(rate));
            }
            self.iterate()?;
        }
        // Idle sources will report their clock after the existing warm-up.
        Ok(true)
    }

    fn wait_for_graph_clock(&mut self) -> Result<u64> {
        loop {
            if let Some((rate, generation)) = self.running_graph_clock() {
                return if pipewire::supports_direct_microphone_rate(rate) {
                    Ok(generation)
                } else {
                    Err(unavailable(UNSUPPORTED_MICROPHONE_CLOCK))
                };
            }
            if Instant::now() >= self.deadline {
                return Err(unavailable(
                    "Could not verify the running PipeWire graph clock",
                ));
            }
            self.iterate()?;
        }
    }

    fn microphone_activity(
        &mut self,
        clock_generation: u64,
        running_generation: u64,
    ) -> Result<u8> {
        if self.state().microphone_policy_lost {
            // A replacement with the required markers can retire this lease
            // now. Missing markers still need the worker's recovery grace.
            return Ok(if self.policy_available() { b'3' } else { b'2' });
        }
        self.deadline = Instant::now() + Duration::from_millis(250);
        self.watch_metadata(self.state().settings)?;
        let attached = match self.read_curve() {
            Ok(attached) => attached,
            Err(Error::Timeout) => return Ok(b'2'),
            Err(error) => return Err(error),
        };
        // A suspended source can omit its controls and stop delivering clock
        // samples. Check the actual driver whenever the source is running.
        if self.state().microphone_policy_lost
            || !self.microphone_clock_supported()
            || self.state().microphone_clock.generation != clock_generation
            || (self.state().playing
                && (!attached || self.running_graph_generation() != Some(running_generation)))
        {
            Ok(b'2')
        } else if self.capture_linked() {
            Ok(b'1')
        } else {
            Ok(b'0')
        }
    }

    fn verify_microphone_activity(
        &mut self,
        clock_generation: u64,
        running_generation: u64,
    ) -> Result<u8> {
        self.deadline = Instant::now() + Duration::from_millis(650);
        if self.state().microphone_policy_lost || !self.verify_microphone_clock()? {
            return Ok(b'2');
        }
        let _warmup = self.wait_for_graph("The replacement microphone graph is unavailable")?;
        self.wait_for_graph_clock()?;
        let playing_generation = self.state().playing_generation;
        let source = self.state().target.map(|(source, _)| source);
        let selected_links = |state: &Watch| {
            state
                .capture_links
                .iter()
                .filter(|(_, link)| Some(link.source) == source)
                .map(|(&id, &link)| (id, link))
                .collect::<HashMap<_, _>>()
        };
        while Instant::now() < self.deadline {
            let links = selected_links(self.state());
            self.watch_capture_links();
            self.verify_values(&self.state().effect.expected.clone())?;
            if self.state().microphone_policy_lost
                || !self.state().playing
                || self.state().playing_generation != playing_generation
                || self.state().microphone_clock.generation != clock_generation
                || self.running_graph_generation() != Some(running_generation)
            {
                return Ok(b'2');
            }
            if selected_links(self.state()) == links {
                return Ok(if self.capture_linked() { b'1' } else { b'0' });
            }
        }
        Ok(b'2')
    }

    fn microphone_clock_supported(&self) -> bool {
        self.state()
            .microphone_clock
            .effective_rate()
            .is_some_and(pipewire::supports_direct_microphone_rate)
    }

    fn verify_microphone_clock(&mut self) -> Result<bool> {
        self.watch_metadata(self.state().settings)?;
        self.sync()?;
        Ok(self.microphone_clock_supported())
    }

    fn require_graph(&mut self) -> Result<()> {
        if !self.read_curve()? {
            return Err(unavailable(match self.state().effect.kind {
                Kind::Playback => "Selected sink has no matching Logilux EQ graph",
                Kind::Microphone(_) => "Selected input has no matching Logilux microphone graph",
                Kind::Surround { .. } => "Surround uses a stream lease",
            }));
        }
        Ok(())
    }

    fn wait_for_graph(&mut self, unavailable_message: &str) -> Result<Option<WarmupStream>> {
        // A suspended device can retain the previous Props snapshot. Require
        // the adapter to be running before trusting those control values.
        let warmup = if self.state().playing && self.read_curve()? {
            return Ok(None);
        } else {
            WarmupStream::start(
                self.core,
                self.state().effect.serial,
                self.state().effect.kind,
            )?
        };
        loop {
            match self.read_curve().map(|valid| valid && self.state().playing) {
                Ok(true) => return Ok(Some(warmup)),
                Ok(false) if Instant::now() < self.deadline => {
                    std::thread::sleep(Duration::from_millis(20));
                }
                Ok(false) | Err(Error::Timeout) => {
                    return Err(unavailable(unavailable_message));
                }
                Err(error) => return Err(error),
            }
        }
    }

    fn apply_curve(&mut self) -> Result<()> {
        self.write_params(None, None)?;
        self.verify_values(&self.state().effect.expected.clone())
    }

    fn verify_values(&mut self, expected: &[f32]) -> Result<()> {
        loop {
            if self.read_curve()?
                && self
                    .state()
                    .values
                    .iter()
                    .copied()
                    .eq(expected.iter().copied().map(Some))
                && !matches!(
                    self.state()
                        .microphone_receipt
                        .as_ref()
                        .map(|meter| meter.activation(expected)),
                    Some(
                        Activation::Active {
                            matches_expected: false
                        } | Activation::Retired
                            | Activation::Changing
                    ),
                )
            {
                return Ok(());
            }
            if Instant::now() >= self.deadline {
                return Err(unavailable(
                    "PipeWire effect control readback differs from the request",
                ));
            }
            std::thread::sleep(Duration::from_millis(15));
        }
    }

    fn unbind_metadata(&mut self) {
        if !self.metadata.is_null() {
            unsafe {
                ffi::remove_hook(&mut self.metadata_hook);
                pw::pw_proxy_destroy(self.metadata);
            }
            self.metadata = null_mut();
            *self.metadata_hook = unsafe { zeroed() };
        }
        self.metadata_serial = None;
        self.state_mut().receipt = None;
        self.state_mut().retirement_confirmed = false;
        self.state_mut().microphone_clock.update(None, None);
    }

    fn watch_receipt(&mut self) -> Result<()> {
        self.watch_metadata(self.state().policy)
    }

    fn watch_metadata(&mut self, metadata: Option<(u32, u32, u64)>) -> Result<()> {
        if self.metadata_serial == metadata.map(|(_, _, serial)| serial) {
            return Ok(());
        }
        self.unbind_metadata();
        if let Some((id, version, serial)) = metadata {
            unsafe {
                self.metadata = ffi::bind(
                    self.registry,
                    id,
                    c"PipeWire:Interface:Metadata",
                    version.min(pw::PW_VERSION_METADATA),
                )?
                .cast();
                if self.metadata.is_null() {
                    return Err(unavailable("Cannot subscribe to PipeWire metadata"));
                }
                let data = self.state.get().cast();
                ffi::checked(ffi::metadata_listen(
                    self.metadata.cast(),
                    &mut *self.metadata_hook,
                    &*self.metadata_events,
                    data,
                )?)?;
            }
            self.metadata_serial = Some(serial);
        }
        Ok(())
    }

    fn wait_for_receipt(&mut self, accepted: bool) -> Result<()> {
        let missing = if accepted {
            "WirePlumber did not accept the direct surround request"
        } else {
            "WirePlumber did not release the direct surround effect"
        };
        loop {
            if Instant::now() >= self.deadline {
                return Err(unavailable(missing));
            }
            self.watch_receipt()?;
            self.sync().map_err(|error| {
                if matches!(error, Error::Timeout) {
                    unavailable(missing)
                } else {
                    error
                }
            })?;
            if self.metadata_serial.is_some()
                && self.metadata_serial == self.state().policy.map(|(_, _, serial)| serial)
                && self.state().receipt.is_some() == accepted
            {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(15));
        }
    }

    fn iterate(&mut self) -> Result<()> {
        ffi::checked(unsafe { ffi::iterate(self.loop_)? })?;
        self.check_error()
    }

    fn hold_lease(&mut self, mut input: impl FnMut(&mut Self) -> Result<bool>) -> Result<()> {
        let mut receipt_missing_since = None;
        loop {
            self.check_error()?;
            if matches!(self.state().effect.kind, Kind::Microphone(_)) {
                self.watch_capture_links();
            }
            if control_ready()? && input(self)? {
                return Ok(());
            }
            if self.state().receipt_key.is_some() {
                self.watch_receipt()?;
                if self.state().receipt.is_some() {
                    receipt_missing_since = None;
                } else {
                    // The policy can restart while the PipeWire owner remains connected.
                    let lost = receipt_missing_since.get_or_insert_with(Instant::now);
                    if lost.elapsed() >= Duration::from_secs(3) {
                        return Err(unavailable(
                            "WirePlumber did not restore the direct surround effect",
                        ));
                    }
                }
            }
            ffi::checked(unsafe { ffi::iterate(self.loop_)? })?;
        }
    }

    fn update_surround_curve(&mut self, mix: PlaybackMix, previous: PlaybackMix) -> Result<bool> {
        // The helper owns both requests. Keep time for restoring the curve
        // and for returning the reply before the service's update expires.
        let deadline =
            Instant::now() + logilux::playback::PLAYBACK_UPDATE_BUDGET - Duration::from_millis(50);
        let draft_deadline = deadline - Duration::from_millis(150);
        if self.request_surround_curve(mix, draft_deadline)? {
            return Ok(true);
        }
        // The stream moved during the update. Restore the last verified
        // curve before returning so a later stream cannot inherit the draft.
        self.request_surround_curve(previous, deadline)
            .map_err(|error| {
                unavailable(&format!(
                    "Could not restore the last verified surround EQ curve ({error})"
                ))
            })?;
        Ok(false)
    }

    fn request_surround_curve(&mut self, mix: PlaybackMix, deadline: Instant) -> Result<bool> {
        let revision = Uuid::new_v4();
        let properties = Properties::new(&[(
            "logilux.surround.curve",
            curve_property(revision, &mix.gains, mix.levels, mix.room),
        )])?;
        unsafe { properties.update_core(self.core)? };
        while Instant::now() < deadline {
            self.watch_receipt()?;
            self.iterate()?;
            if self.metadata_serial == self.state().policy.map(|(_, _, serial)| serial)
                && let Some(receipt) = &self.state().receipt
                && receipt.curve == revision
            {
                return Ok(receipt.attached);
            }
        }
        Err(unavailable(
            "WirePlumber did not verify the surround EQ update",
        ))
    }

    fn write_microphone(&mut self, values: &[f32]) -> Result<()> {
        let graph = CString::new(self.state().effect.microphone_parameters(values)).unwrap();
        self.write_params(Some(&graph), None)
    }

    fn write_params(&mut self, graph: Option<&CStr>, previous: Option<&[f32]>) -> Result<()> {
        // The aligned stack storage and all strings live until the native
        // client has copied the request.
        let mut storage = [0u64; 512];
        let mut builder = unsafe { zeroed() };
        let mut object = unsafe { zeroed() };
        let mut params = unsafe { zeroed() };
        unsafe {
            spa::spa_pod_builder_init(&mut builder, storage.as_mut_ptr().cast(), 4096);
            ffi::checked(spa::spa_pod_builder_push_object(
                &mut builder,
                &mut object,
                spa::SPA_TYPE_OBJECT_Props,
                spa::SPA_PARAM_Props,
            ))?;
            ffi::checked(spa::spa_pod_builder_prop(
                &mut builder,
                spa::SPA_PROP_params,
                0,
            ))?;
            ffi::checked(spa::spa_pod_builder_push_struct(&mut builder, &mut params))?;
            if let Some(graph) = graph {
                let key = CString::new(format!(
                    "audioconvert.filter-graph.{}",
                    pipewire::lease_order(self.state().effect.graph)
                ))
                .unwrap();
                ffi::checked(spa::spa_pod_builder_string(&mut builder, key.as_ptr()))?;
                ffi::checked(spa::spa_pod_builder_string(&mut builder, graph.as_ptr()))?;
            } else {
                for (index, (name, gain)) in self
                    .state()
                    .controls
                    .iter()
                    .zip(&self.state().effect.expected)
                    .enumerate()
                {
                    if previous.is_some_and(|values| values[index] == *gain) {
                        continue;
                    }
                    ffi::checked(spa::spa_pod_builder_string(&mut builder, name.as_ptr()))?;
                    ffi::checked(spa::spa_pod_builder_float(&mut builder, *gain))?;
                }
            }
            if spa::spa_pod_builder_pop(&mut builder, &mut params).is_null() {
                return Err(unavailable("Cannot build the in-place effect controls"));
            }
            let pod = spa::spa_pod_builder_pop(&mut builder, &mut object);
            if pod.is_null() {
                return Err(unavailable("Cannot build the in-place effect controls"));
            }
            ffi::checked(ffi::set_node_props(self.node, pod.cast())?)?;
        }
        self.sync()
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        drop(self.graph_clock.take());
        self.capture_bindings.clear();
        self.unbind_metadata();
        unsafe {
            ffi::remove_hook(&mut self.node_hook);
            ffi::remove_hook(&mut self.registry_hook);
            ffi::remove_hook(&mut self.core_hook);
            if !self.node.is_null() {
                pw::pw_proxy_destroy(self.node);
            }
            if !self.registry.is_null() {
                pw::pw_proxy_destroy(self.registry.cast());
            }
            if !self.core.is_null() {
                pw::pw_core_disconnect(self.core);
            }
            if !self.context.is_null() {
                pw::pw_context_destroy(self.context);
            }
            if self.entered {
                let _ = ffi::leave(self.loop_);
            }
            if !self.main_loop.is_null() {
                pw::pw_main_loop_destroy(self.main_loop);
            }
        }
    }
}

/// A short negotiation stream supplies silence or recycles incoming buffers
/// until PipeWire exposes the controls on the selected adapter.
struct WarmupStream {
    stream: *mut pw::pw_stream,
    _hook: Box<spa::spa_hook>,
    _events: Box<pw::pw_stream_events>,
}

impl WarmupStream {
    fn start(core: *mut pw::pw_core, serial: u64, kind: Kind) -> Result<Self> {
        let (category, name, layout, direction, process) = match kind {
            Kind::Playback => (
                "Playback",
                c"Logilux EQ setup",
                SourceLayout::Stereo,
                spa::SPA_DIRECTION_OUTPUT,
                silence as unsafe extern "C" fn(*mut c_void),
            ),
            Kind::Microphone(layout) => (
                "Capture",
                MICROPHONE_SETUP_MEDIA,
                layout,
                spa::SPA_DIRECTION_INPUT,
                discard as unsafe extern "C" fn(*mut c_void),
            ),
            Kind::Surround { .. } => {
                return Err(unavailable("Surround does not open a setup stream"));
            }
        };
        let mut properties = vec![
            ("media.type", "Audio".into()),
            ("media.category", category.into()),
            ("media.name", name.to_str().unwrap().into()),
            ("target.object", serial.to_string()),
            ("node.dont-fallback", "true".into()),
            ("node.dont-reconnect", "true".into()),
            ("node.dont-move", "true".into()),
            ("node.follow-default-target", "false".into()),
        ];
        let mut flags = pw::pw_stream_flags_PW_STREAM_FLAG_AUTOCONNECT
            | pw::pw_stream_flags_PW_STREAM_FLAG_MAP_BUFFERS
            | pw::pw_stream_flags_PW_STREAM_FLAG_DONT_RECONNECT;
        if matches!(kind, Kind::Microphone(_)) {
            properties.push(("node.name", MICROPHONE_SETUP_NODE.into()));
            // Discard only recycles PipeWire buffers. Let the data loop do
            // that work even while the control loop is checking the graph.
            flags |= pw::pw_stream_flags_PW_STREAM_FLAG_RT_PROCESS;
        }
        let mut properties = Properties::new(&properties)?;
        let stream = unsafe { pw::pw_stream_new(core, name.as_ptr(), properties.take()) };
        if stream.is_null() {
            return Err(unavailable("Cannot prepare the selected PipeWire device"));
        }
        let mut warmup = Self {
            stream,
            _hook: Box::new(unsafe { zeroed() }),
            _events: Box::new(unsafe { zeroed() }),
        };
        warmup._events.process = Some(process);
        let mut format: spa::spa_audio_info_raw = unsafe { zeroed() };
        format.format = spa::SPA_AUDIO_FORMAT_F32_LE;
        format.rate = 48000;
        let positions = super::stream::positions(layout);
        format.channels = positions.len() as u32;
        format.position[..positions.len()].copy_from_slice(positions);
        let mut storage = [0u64; 64];
        let mut builder = unsafe { zeroed() };
        unsafe {
            pw::pw_stream_add_listener(stream, &mut *warmup._hook, &*warmup._events, stream.cast());
            spa::spa_pod_builder_init(&mut builder, storage.as_mut_ptr().cast(), 512);
            let format = spa::spa_format_audio_raw_build(
                &mut builder,
                spa::SPA_PARAM_EnumFormat,
                // PipeWire 0.3 headers use a mutable pointer here.
                std::ptr::addr_of_mut!(format),
            );
            if format.is_null() {
                return Err(unavailable("Cannot create the setup stream format"));
            }
            ffi::checked(pw::pw_stream_connect(
                stream,
                direction,
                u32::MAX,
                flags,
                [format.cast_const()].as_mut_ptr(),
                1,
            ))?;
        }
        Ok(warmup)
    }
}

impl Drop for WarmupStream {
    fn drop(&mut self) {
        unsafe {
            // PipeWire disconnects the stream and removes the listener while
            // its hook and callbacks are still alive.
            pw::pw_stream_destroy(self.stream);
        }
    }
}

unsafe extern "C" fn silence(data: *mut c_void) {
    let stream = data.cast::<pw::pw_stream>();
    let buffer = unsafe { pw::pw_stream_dequeue_buffer(stream) };
    if buffer.is_null() {
        return;
    }
    unsafe {
        if let Some(raw) = (*buffer).buffer.as_mut()
            && raw.n_datas == 1
            && let Some(audio) = raw.datas.as_mut()
            && !audio.data.is_null()
            && let Some(chunk) = audio.chunk.as_mut()
        {
            const STRIDE: u32 = 8;
            let frames = (audio.maxsize / STRIDE).min(1_024);
            let size = frames * STRIDE;
            std::ptr::write_bytes(audio.data.cast::<u8>(), 0, size as usize);
            chunk.offset = 0;
            chunk.size = size;
            chunk.stride = STRIDE as i32;
            (*buffer).size = u64::from(frames);
        }
        pw::pw_stream_queue_buffer(stream, buffer);
    }
}

unsafe extern "C" fn discard(data: *mut c_void) {
    let stream = data.cast::<pw::pw_stream>();
    let buffer = unsafe { pw::pw_stream_dequeue_buffer(stream) };
    if !buffer.is_null() {
        unsafe { pw::pw_stream_queue_buffer(stream, buffer) };
    }
}

unsafe extern "C" fn core_info(data: *mut c_void, info: *const pw::pw_core_info) {
    if let Some(info) = unsafe { info.as_ref() } {
        let state = unsafe { &mut *data.cast::<Watch>() };
        state.core_cookie = Some(info.cookie);
        if let Some(version) = (!info.version.is_null())
            .then(|| unsafe { CStr::from_ptr(info.version) })
            .and_then(|version| version.to_str().ok())
        {
            state.microphone_readback_supported = supports_microphone_readback(version);
            state.microphone_receipt_compatible =
                microphone_version(version).is_some_and(|(minor, patch)| minor == 6 && patch < 9);
        }
    }
}

const UNSUPPORTED_MICROPHONE_READBACK: &str =
    "Direct microphone effects need PipeWire 1.6.9 or newer for control readback";

fn supports_microphone_readback(version: &str) -> bool {
    // PipeWire 1.6.9 removed the fixed Props buffer limit. Earlier 1.6
    // releases can apply the full graph and still omit its controls.
    microphone_version(version).is_some_and(|version| version >= (6, 9))
}

fn microphone_version(version: &str) -> Option<(u32, u32)> {
    let mut parts = version.split('-').next()?.split('.');
    match (parts.next(), parts.next(), parts.next(), parts.next()) {
        (Some("1"), Some(minor), Some(patch), None) => {
            Some((minor.parse().ok()?, patch.parse().ok()?))
        }
        _ => None,
    }
}

unsafe extern "C" fn done(data: *mut c_void, id: u32, seq: i32) {
    if id == pw::PW_ID_CORE {
        unsafe { &mut *data.cast::<Watch>() }.done = Some(seq);
    }
}

unsafe extern "C" fn error(data: *mut c_void, id: u32, _seq: i32, status: i32, _: *const c_char) {
    let state = unsafe { &mut *data.cast::<Watch>() };
    // A recorder can disconnect while its activity-only link is being bound.
    if !state.capture_link_resources.contains(&id) {
        state.error = Some(Error::Unavailable(format!(
            "PipeWire EQ operation failed ({status})"
        )));
    }
}

unsafe extern "C" fn global(
    data: *mut c_void,
    id: u32,
    _: u32,
    kind: *const c_char,
    version: u32,
    props: *const spa::spa_dict,
) {
    if kind.is_null() {
        return;
    }
    let kind = unsafe { CStr::from_ptr(kind) };
    let state = unsafe { &mut *data.cast::<Watch>() };
    if kind == c"PipeWire:Interface:Profiler" && matches!(state.effect.kind, Kind::Microphone(_)) {
        if let Ok(values) = unsafe { ffi::dictionary(props) }
            && let Some(serial) = serial(&values)
        {
            state.profiler = Some((id, version, serial));
        }
        return;
    }
    if kind == c"PipeWire:Interface:Metadata" {
        if let Ok(values) = unsafe { ffi::dictionary(props) }
            && let Some(serial) = serial(&values)
        {
            let name = values.get("metadata.name").and_then(|v| v.as_str());
            let microphone = matches!(state.effect.kind, Kind::Microphone(_));
            let identity = (id, version, serial);
            let marker = match name {
                Some(name) if name == state.effect.kind.marker() => &mut state.policy,
                Some(MICROPHONE_RETIREMENT_MARKER) if microphone => &mut state.retirement_policy,
                Some(MICROPHONE_RECEIPT_MARKER) if microphone => {
                    &mut state.microphone_receipt_policy
                }
                Some("settings") if microphone => {
                    state.settings = Some(identity);
                    return;
                }
                _ => return,
            };
            // A lease must never resume on a session that saw two policy owners.
            state.policy_conflict |= marker
                .replace(identity)
                .is_some_and(|seen| seen != identity);
        }
        return;
    }
    if kind == c"PipeWire:Interface:Link"
        && state.lease
        && matches!(state.effect.kind, Kind::Microphone(_))
    {
        if let Ok(properties) = unsafe { ffi::dictionary(props) }
            && let Some(source) = properties
                .get("link.output.node")
                .and_then(|value| value.as_str()?.parse::<u32>().ok())
            && let Some(serial) = serial(&properties)
        {
            if state.capture_links.len() >= 4096 && !state.capture_links.contains_key(&id) {
                state.error = Some(unavailable(
                    "PipeWire capture link inventory exceeds its limit",
                ));
                return;
            }
            state.capture_links.insert(
                id,
                CaptureLink {
                    source,
                    version,
                    serial,
                },
            );
        }
        return;
    }
    if kind != c"PipeWire:Interface:Node" {
        return;
    }
    match unsafe { ffi::dictionary(props) } {
        Ok(props) if serial(&props) == Some(state.effect.serial) => {
            if state.target.is_some() {
                state.error = Some(unavailable(&format!(
                    "Selected PipeWire {} identity is ambiguous",
                    state.effect.kind.endpoint()
                )));
            } else {
                state.target = Some((id, version));
            }
        }
        Ok(props) if state.lease && matches!(state.effect.kind, Kind::Microphone(_)) => {
            if props.get("node.name").and_then(|value| value.as_str())
                == Some(MICROPHONE_SETUP_NODE)
            {
                state.setup_capture_nodes.insert(id);
            }
        }
        Ok(_) => {}
        Err(error) => state.error = Some(error),
    }
}

unsafe extern "C" fn removed(data: *mut c_void, id: u32) {
    let state = unsafe { &mut *data.cast::<Watch>() };
    state.capture_links.remove(&id);
    state.setup_capture_nodes.remove(&id);
    if state.target.is_some_and(|(target, _)| target == id) {
        state.target_removed = true;
        state.error = Some(state.effect.kind.disconnected());
    }
    if state.policy.is_some_and(|(policy, _, _)| policy == id) {
        state.policy = None;
        state.receipt = None;
        if state.lease {
            match state.effect.kind {
                // Report this interruption through the activity query. The
                // worker retires the old graph before reopening the same input.
                Kind::Microphone(_) => state.microphone_policy_lost = true,
                Kind::Playback => {
                    state.error = Some(unavailable("WirePlumber in-place EQ policy disappeared"));
                }
                Kind::Surround { .. } => {}
            }
        }
    }
    if state
        .retirement_policy
        .is_some_and(|(policy, _, _)| policy == id)
    {
        state.retirement_policy = None;
        state.retirement_confirmed = false;
        state.microphone_policy_lost |= state.lease;
    }
    if state
        .microphone_receipt_policy
        .is_some_and(|(policy, _, _)| policy == id)
    {
        state.microphone_receipt_policy = None;
        state.microphone_policy_lost |= state.lease && state.effect.receipt_required;
    }
    if state
        .settings
        .is_some_and(|(settings, _, _)| settings == id)
    {
        state.settings = None;
        state.microphone_clock.update(None, None);
    }
    if state
        .profiler
        .is_some_and(|(profiler, _, _)| profiler == id)
    {
        state.profiler = None;
    }
}

unsafe extern "C" fn metadata_property(
    data: *mut c_void,
    subject: u32,
    key: *const c_char,
    _kind: *const c_char,
    value: *const c_char,
) -> i32 {
    if subject == pw::PW_ID_CORE {
        let state = unsafe { &mut *data.cast::<Watch>() };
        if let Some(retirement_key) = &state.retirement_key {
            if key.is_null() || unsafe { CStr::from_ptr(key) } == retirement_key.as_c_str() {
                state.retirement_confirmed = !key.is_null()
                    && !value.is_null()
                    && unsafe { CStr::from_ptr(value) }
                        .to_str()
                        .ok()
                        .and_then(|value| Uuid::try_parse(value).ok())
                        == Some(state.effect.graph);
            }
        } else if matches!(state.effect.kind, Kind::Microphone(_)) {
            let key = (!key.is_null()).then(|| unsafe { CStr::from_ptr(key) });
            let rate = (!value.is_null())
                .then(|| unsafe { CStr::from_ptr(value) })
                .and_then(|value| value.to_str().ok()?.parse::<u32>().ok())
                .filter(|&value| value != 0);
            state.microphone_clock.update(key, rate);
        } else if key.is_null() {
            state.receipt = None;
        } else if Some(unsafe { CStr::from_ptr(key) }) == state.receipt_key.as_deref() {
            state.receipt = if value.is_null() {
                None
            } else {
                let value = unsafe { CStr::from_ptr(value) };
                parse_surround_receipt(value, &state.effect)
            };
        }
    }
    0
}

fn parse_surround_receipt(value: &CStr, effect: &Effect) -> Option<SurroundReceipt> {
    let Kind::Surround {
        layout, challenge, ..
    } = effect.kind
    else {
        return None;
    };
    let mut fields = value.to_str().ok()?.split(':');
    let phase = fields.next()?;
    let instance = Uuid::try_parse(fields.next()?).ok()?;
    let serial = fields.next()?.parse::<u64>().ok()?;
    let received_layout = fields.next()?;
    let reply = Uuid::try_parse(fields.next()?).ok()?;
    let curve = Uuid::try_parse(fields.next()?).ok()?;
    if fields.next().is_some()
        || effect.graph != instance
        || effect.serial != serial
        || layout != received_layout
        || challenge.is_some_and(|expected| reply != expected)
    {
        return None;
    }
    match phase {
        "ready" => Some(SurroundReceipt {
            attached: false,
            curve,
        }),
        "attached" => Some(SurroundReceipt {
            attached: true,
            curve,
        }),
        _ => None,
    }
}

unsafe extern "C" fn info(data: *mut c_void, info: *const pw::pw_node_info) {
    let state = unsafe { &mut *data.cast::<Watch>() };
    let Some(info) = (unsafe { info.as_ref() }) else {
        return;
    };
    if info.change_mask & u64::from(pw::PW_NODE_CHANGE_MASK_STATE) != 0 {
        let playing = info.state == pw::pw_node_state_PW_NODE_STATE_RUNNING;
        if state.playing != playing {
            state.playing = playing;
            state.playing_generation = state.playing_generation.wrapping_add(1);
        }
    }
    if info.change_mask & u64::from(pw::PW_NODE_CHANGE_MASK_PROPS) == 0 {
        return;
    }
    let props = unsafe { ffi::dictionary(info.props) };
    let verified = props.as_ref().is_ok_and(|props| {
        state.target.is_some_and(|(id, _)| id == info.id)
            && serial(props) == Some(state.effect.serial)
            && props.get("node.name").and_then(|v| v.as_str()) == Some(&state.effect.name)
            && props.get("media.class").and_then(|v| v.as_str()) == Some(state.effect.kind.class())
    });
    if verified {
        state.bound = true;
        state.audio_convert = props.is_ok_and(|props| {
            props.get("library.name").and_then(|v| v.as_str())
                == Some("audioconvert/libspa-audioconvert")
        });
    } else {
        state.error = Some(unavailable(&format!(
            "Selected PipeWire {} identity changed",
            state.effect.kind.endpoint()
        )));
    }
}

unsafe extern "C" fn param(
    data: *mut c_void,
    sequence: i32,
    id: u32,
    _: u32,
    _: u32,
    pod: *const spa::spa_pod,
) {
    let state = unsafe { &mut *data.cast::<Watch>() };
    if id != spa::SPA_PARAM_Props
        || state.props_sequence != Some(sequence)
        || pod.is_null()
        || !unsafe { spa::spa_pod_is_object_type(pod, spa::SPA_TYPE_OBJECT_Props) }
    {
        return;
    }
    let mut parser = unsafe { zeroed() };
    let mut frame = unsafe { zeroed() };
    unsafe {
        let property = spa::spa_pod_find_prop(pod, null(), spa::SPA_PROP_params);
        let Some(property) = property.as_ref() else {
            return;
        };
        spa::spa_pod_parser_pod(&mut parser, &property.value);
        if spa::spa_pod_parser_push_struct(&mut parser, &mut frame) < 0 {
            return;
        }
        loop {
            let mut name = null();
            let mut value = null_mut();
            if spa::spa_pod_parser_get_string(&mut parser, &mut name) < 0
                || spa::spa_pod_parser_get_pod(&mut parser, &mut value) < 0
                || name.is_null()
                || value.is_null()
            {
                break;
            }
            let name = CStr::from_ptr(name);
            if let Some(index) = state.controls.iter().position(|key| key.as_c_str() == name) {
                let mut gain = 0.;
                if spa::spa_pod_get_float(value, &mut gain) < 0
                    || !gain.is_finite()
                    || state.values[index].replace(gain).is_some()
                {
                    state.error = Some(unavailable(
                        "PipeWire returned invalid or duplicate effect controls",
                    ));
                    return;
                }
            }
        }
    }
}

fn serial(props: &serde_json::Map<String, serde_json::Value>) -> Option<u64> {
    props.get("object.serial")?.as_str()?.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires tests/private_audio.py with the isolated WirePlumber policy"]
    fn retirement_rereads_only_the_matching_stored_receipt() {
        assert_eq!(std::env::var("LOGILUX_PRIVATE_AUDIO").as_deref(), Ok("1"));
        assert_eq!(
            std::env::var("LOGILUX_PRIVATE_EQ_LEASES").as_deref(),
            Ok("1")
        );
        let runtime = std::env::var("PIPEWIRE_RUNTIME_DIR").unwrap();
        assert!(runtime.starts_with("/tmp/logilux-audio-qa-"));
        assert_eq!(
            std::env::var("PIPEWIRE_REMOTE").as_deref(),
            Ok("pipewire-0")
        );
        let socket = Path::new(&runtime).join("pipewire-0");
        let graph = Uuid::new_v4();
        for (published, expected) in [
            (Some(graph), true),
            (Some(Uuid::new_v4()), false),
            (None, false),
        ] {
            // Keep the first listener's callback table alive until its binding is reaped.
            let mut hidden_updates = Box::new(pw::pw_metadata_events {
                version: pw::PW_VERSION_METADATA_EVENTS,
                property: None,
            });
            let effect = Effect {
                name: "logilux-retirement-qa".into(),
                serial: u64::MAX,
                graph,
                kind: Kind::Microphone(SourceLayout::AuxMono),
                expected: Vec::new(),
                meter: false,
                receipt_required: true,
            };
            let mut session = connect_effect(effect, false, None, Some(&socket)).unwrap();
            let key = format!("logilux.mic.retired.{}", Uuid::new_v4().simple());
            session.state_mut().retirement_key = Some(CString::new(key.as_str()).unwrap());
            session.sync().unwrap();
            assert!(session.state().retirement_policy.is_some());
            std::mem::swap(&mut session.metadata_events, &mut hidden_updates);
            session
                .watch_metadata(session.state().retirement_policy)
                .unwrap();
            session.sync().unwrap();
            if let Some(published) = published {
                let result = std::process::Command::new("pw-metadata")
                    .args([
                        "-n",
                        MICROPHONE_RETIREMENT_MARKER,
                        "0",
                        &key,
                        &published.simple().to_string(),
                    ])
                    .output()
                    .unwrap();
                assert!(result.status.success(), "{result:?}");
                let stored = std::process::Command::new("pw-metadata")
                    .args(["-n", MICROPHONE_RETIREMENT_MARKER, "0", &key])
                    .output()
                    .unwrap();
                assert!(stored.status.success(), "{stored:?}");
                assert!(
                    String::from_utf8_lossy(&stored.stdout)
                        .contains(&published.simple().to_string())
                );
                session.sync().unwrap();
            }
            assert!(!session.state().retirement_confirmed);
            std::mem::swap(&mut session.metadata_events, &mut hidden_updates);
            session.deadline = Instant::now() + Duration::from_millis(650);
            let result = session.verify_microphone_retirement();
            if expected {
                result.unwrap();
                assert!(Instant::now() < session.deadline);
            } else {
                assert!(
                    matches!(result, Err(Error::Unavailable(message)) if message.contains("has not retired"))
                );
            }
        }
    }

    #[test]
    fn full_microphone_readback_requires_the_pipewire_props_buffer_fix() {
        for version in ["0.3.48", "1.6.2", "1.6.8", "1.6", "", "1.6.invalid"] {
            assert!(!supports_microphone_readback(version), "{version}");
        }
        for version in ["1.6.9", "1.6.12", "1.6.12-custom", "1.8.0"] {
            assert!(supports_microphone_readback(version), "{version}");
        }
    }

    #[test]
    fn microphone_clock_records_rate_changes_even_when_the_clock_returns() {
        let mut clock = MicrophoneClock::default();
        clock.update(Some(c"clock.rate"), Some(48000));
        let initial = clock.generation;
        clock.update(Some(c"clock.force-rate"), Some(96000));
        let forced = clock.generation;
        assert_ne!(forced, initial);
        clock.update(Some(c"clock.rate"), Some(44100));
        assert_eq!(clock.generation, forced);
        clock.update(Some(c"clock.rate"), Some(48000));
        assert_eq!(clock.generation, forced);
        clock.update(Some(c"clock.force-rate"), None);
        assert_eq!(clock.effective_rate(), Some(48000));
        assert_ne!(clock.generation, initial);
        assert_ne!(clock.generation, forced);
    }

    #[test]
    fn reused_link_id_ignores_the_previous_binding_while_awaiting_removal() {
        let global_id = 42;
        let selected_source = 11;
        let original = CaptureLink {
            source: selected_source,
            version: 3,
            serial: 100,
        };
        let mut links = HashMap::from([(global_id, original)]);
        let existing = CaptureLinkState {
            source: selected_source,
            active_destination: Some(20),
            removed: false,
        };
        assert_eq!(
            existing.active_destination_for(links.get(&global_id), original.serial),
            Some(20)
        );

        let replacement = CaptureLink {
            serial: 101,
            ..original
        };
        links.insert(global_id, replacement);
        // PipeWire has announced the replacement before acknowledging removal of the old proxy.
        assert_eq!(
            existing.active_destination_for(links.get(&global_id), original.serial),
            None
        );
        let current = CaptureLinkState {
            active_destination: Some(21),
            ..existing
        };
        assert_eq!(
            current.active_destination_for(links.get(&global_id), replacement.serial),
            Some(21)
        );
    }

    #[test]
    fn activity_uses_only_an_active_link_from_the_selected_source() {
        let mut capture = CaptureLinkState {
            source: 11,
            active_destination: None,
            removed: false,
        };
        let mut info: pw::pw_link_info = unsafe { zeroed() };
        info.output_node_id = 11;
        info.input_node_id = 20;
        info.state = pw::pw_link_state_PW_LINK_STATE_ACTIVE;
        let data = (&mut capture as *mut CaptureLinkState).cast();
        unsafe { capture_link_info(data, &info) };
        assert_eq!(capture.active_destination, None);

        info.change_mask = u64::from(pw::PW_LINK_CHANGE_MASK_STATE);
        unsafe { capture_link_info(data, &info) };
        assert_eq!(capture.active_destination, Some(20));

        info.state = pw::pw_link_state_PW_LINK_STATE_PAUSED;
        unsafe { capture_link_info(data, &info) };
        assert_eq!(capture.active_destination, None);

        info.output_node_id = 12;
        info.state = pw::pw_link_state_PW_LINK_STATE_ACTIVE;
        unsafe { capture_link_info(data, &info) };
        assert_eq!(capture.active_destination, None);

        info.output_node_id = 11;
        unsafe { capture_link_info(data, &info) };
        assert_eq!(capture.active_destination, Some(20));
        unsafe { capture_link_removed(data) };
        assert!(capture.removed);
        assert_eq!(capture.active_destination, None);
        unsafe { capture_link_info(data, &info) };
        assert_eq!(capture.active_destination, None);
    }
}
