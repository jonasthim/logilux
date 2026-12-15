//! Native playback, capture and virtual-source transports share an owned loop.
#[path = "native_audio/capture_chunk.rs"]
mod capture_chunk;
#[path = "native_audio/effect_controls.rs"]
mod effect_controls;
#[path = "native_audio/ffi.rs"]
mod ffi;
#[path = "native_audio/graph.rs"]
mod graph;
#[path = "native_audio/graph_clock.rs"]
mod graph_clock;
#[path = "native_audio/stream.rs"]
mod stream;
#[path = "native_audio/timing.rs"]
mod timing;
use logilux::{
    error::{Error, Result},
    playback::{links::RoutePlan, pcm::PcmGate, target::OutputTarget},
};
use serde::Deserialize;
use std::{
    io::Write,
    time::{Duration, Instant},
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Spec {
    target: OutputTarget,
    name: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CaptureSpec {
    target: logilux::capture::SourceTarget,
    name: String,
    #[serde(default)]
    preserve_channels: bool,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SourceSpec {
    name: String,
}
pub fn run() -> Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args == ["--version"] {
        println!("logilux-audio {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    let usage = || {
        Error::Protocol(
            "Usage: logilux-audio playback|capture|source|{probe,set,start}-{eq,mic}|verify-eq-detached|start-mic-handoff|verify-mic-detached|{start,status}-surround SPEC_JSON (internal helper)"
                .into(),
        )
    };
    if args.len() != 2
        || !matches!(
            args[0].as_str(),
            "playback"
                | "capture"
                | "source"
                | "probe-eq"
                | "verify-eq-detached"
                | "set-eq"
                | "start-eq"
                | "probe-mic"
                | "set-mic"
                | "start-mic"
                | "start-mic-handoff"
                | "verify-mic-detached"
                | "start-surround"
                | "status-surround"
        )
        || args[1].len() > 8192
    {
        return Err(usage());
    }
    if args[0] == "capture" {
        return capture(serde_json::from_str(&args[1])?);
    }
    if args[0] == "source" {
        return source(serde_json::from_str(&args[1])?);
    }
    if args[0] == "set-eq" {
        return effect_controls::set(serde_json::from_str(&args[1])?);
    }
    if args[0] == "start-eq" {
        return effect_controls::start(serde_json::from_str(&args[1])?);
    }
    if args[0] == "probe-eq" {
        return effect_controls::probe(serde_json::from_str(&args[1])?);
    }
    if args[0] == "verify-eq-detached" {
        return effect_controls::verify_stereo_detached(serde_json::from_str(&args[1])?);
    }
    if args[0] == "probe-mic" {
        return effect_controls::probe_microphone(serde_json::from_str(&args[1])?);
    }
    if args[0] == "set-mic" {
        return effect_controls::set_microphone(serde_json::from_str(&args[1])?);
    }
    if matches!(args[0].as_str(), "start-mic" | "start-mic-handoff") {
        return effect_controls::start_microphone(
            serde_json::from_str(&args[1])?,
            args[0] == "start-mic-handoff",
        );
    }
    if args[0] == "verify-mic-detached" {
        return effect_controls::verify_microphone_detached(serde_json::from_str(&args[1])?);
    }
    if args[0] == "start-surround" {
        return effect_controls::start_surround(serde_json::from_str(&args[1])?);
    }
    if args[0] == "status-surround" {
        return effect_controls::surround_status(serde_json::from_str(&args[1])?);
    }
    let spec: Spec = serde_json::from_str(&args[1])?;
    if spec.target.name.is_empty()
        || spec.target.name.len() > 1024
        || spec.target.name.chars().any(char::is_control)
        || spec.target.name.starts_with("logilux_headphones_")
        || spec.target.serial == 0
        || spec.target.index == u32::MAX
        || spec.name.is_empty()
        || spec.name.len() > 1024
        || spec.name.chars().any(char::is_control)
    {
        return Err(usage());
    }
    let mut native = stream::Native::new(&spec)?;
    let deadline = Instant::now() + Duration::from_secs(4);
    let mut plan: Option<RoutePlan> = None;
    loop {
        native.iterate()?;
        native.bind_objects()?;
        if let Some(error) = native.state_mut().error.take() {
            return Err(Error::Unavailable(error));
        }
        if std::mem::take(&mut native.state_mut().restart_links) {
            native.clear_links()?;
            native.state_mut().gate = None;
            plan = None;
            continue;
        }
        if native.state().drained {
            return Ok(());
        }
        if native.state().end {
            native.drain()?;
            if native.drain_timed_out() {
                return Err(Error::Timeout);
            }
            // EOF is terminal. Only completion/error/timeout can follow; there
            // is no new PCM whose admission proof should be reopened here.
            continue;
        }
        if !native.state().announced && Instant::now() >= deadline {
            return Err(Error::Timeout);
        }
        if native.state().announced && native.state().revision == native.state().checked {
            continue;
        }
        let revision = native.state().revision;
        let dump = native.state().dump()?;
        if native.state().announced {
            native
                .state_mut()
                .gate
                .as_mut()
                .ok_or_else(|| Error::Protocol("Native PCM gate is absent".into()))?
                .observe(&dump)?;
        } else {
            // A setup retry never consumes PCM. Destruction uses owned proxies;
            // the core barrier acknowledges cleanup before a fresh attempt.
            if native.barrier_pending() {
                continue;
            }
            if let Some(current) = &plan {
                match current.ready_from_dump(&dump) {
                    Ok(Some(ready)) => {
                        let mut expected = native.owned_link_ids();
                        let mut actual = ready.link_ids().to_vec();
                        expected.sort_unstable();
                        actual.sort_unstable();
                        if expected.len() == 2 && expected == actual && native.state().timing_ready
                        {
                            native
                                .state_mut()
                                .gate
                                .as_mut()
                                .ok_or_else(|| Error::Protocol("Native PCM gate is absent".into()))?
                                .observe(&dump)?;
                            std::io::stdout()
                                .write_all(logilux::playback::HELPER_READY.as_bytes())?;
                            native.state_mut().announced = true;
                        }
                    }
                    Ok(None) => {}
                    Err(_) => {
                        native.clear_links()?;
                        native.state_mut().gate = None;
                        plan = None;
                        continue;
                    }
                }
            }
            if plan.is_none()
                && let Ok(current) =
                    RoutePlan::from_dump(&dump, &spec.target, &spec.name, std::process::id())
            {
                native.create_links(current.port_pairs())?;
                native.state_mut().gate = Some(PcmGate::new(current.clone()));
                plan = Some(current);
            }
        }
        native.state_mut().checked = revision;
    }
}

fn source(spec: SourceSpec) -> Result<()> {
    use logilux::source::{SourceGate, SourceProof, valid_name};
    if !valid_name(&spec.name) {
        return Err(Error::Protocol("Native source name is invalid".into()));
    }
    let mut native = stream::Native::source(&spec.name)?;
    let deadline = Instant::now() + Duration::from_secs(4);
    let mut input_ended: Option<Instant> = None;
    let mut readiness = String::from("Native source has not been observed");
    loop {
        native.iterate()?;
        native.bind_objects()?;
        if let Some(error) = native.state_mut().error.take() {
            return Err(Error::Unavailable(error));
        }
        if native.state().drained {
            return Ok(());
        }
        if native.state().end {
            // With no consumer there is no queued device buffer to drain.
            if !native.source_has_consumers() {
                return Ok(());
            }
            native.drain()?;
            if native.drain_timed_out() {
                return Err(Error::Timeout);
            }
            continue;
        }
        if !native.state().announced && Instant::now() >= deadline {
            return Err(Error::Unavailable(format!(
                "Native microphone setup timed out (clock ready: {}): {readiness}",
                native.state().timing_ready
            )));
        }
        let revision = native.state().revision;
        if !native.state().announced || native.state().checked != revision {
            let dump = native.state().dump()?;
            if native.state().announced {
                native
                    .state_mut()
                    .source_gate
                    .as_mut()
                    .ok_or_else(|| Error::Protocol("Native source gate is absent".into()))?
                    .observe(&dump)?;
            } else {
                match SourceProof::from_dump(&dump, &spec.name, std::process::id()) {
                    Ok(proof) => {
                        native.state_mut().source_gate = Some(SourceGate::new(proof));
                        std::io::stdout().write_all(logilux::playback::HELPER_READY.as_bytes())?;
                        native.state_mut().announced = true;
                    }
                    Err(error) => readiness = error.to_string(),
                }
            }
            native.state_mut().checked = revision;
        }
        // Drain producer input independently of consumer callbacks. In
        // particular, old servers may leave a detached source in STREAMING
        // state without scheduling it. Recent consumer demand needs a complete
        // quantum; absent/paused consumers return to the20ms freshness window.
        if native.state().announced {
            let quantum = timing::source_quantum(
                native.state().source_tick,
                native.source_has_consumers(),
                Instant::now(),
            );
            let state = native.state_mut();
            let gate = state
                .source_gate
                .as_mut()
                .ok_or_else(|| Error::Protocol("Native source gate is absent".into()))?;
            gate.recording_quantum(quantum)?;
            let ended = gate.ingest(&mut state.input)?;
            if ended {
                let since = input_ended.get_or_insert_with(Instant::now);
                if !native.source_has_consumers() {
                    return Ok(());
                }
                if since.elapsed() > Duration::from_secs(1) {
                    return Err(Error::Timeout);
                }
            }
        }
    }
}

fn capture(spec: CaptureSpec) -> Result<()> {
    use logilux::capture::{CaptureGate, CapturePlan};
    let valid = |s: &str| !s.is_empty() && s.len() <= 1024 && !s.chars().any(char::is_control);
    if !valid(&spec.name)
        || !valid(&spec.target.node)
        || !valid(&spec.target.source)
        || spec.target.serial == 0
        || (spec.preserve_channels || spec.target.layout.is_surround())
            && (!spec.target.monitor
                || !spec.target.node.starts_with("logilux_headphones_")
                || spec.target.source != format!("{}.monitor", spec.target.node))
        || [spec.target.node.as_str(), spec.target.source.as_str()]
            .iter()
            .any(|s| logilux::audio::is_processed_source(s))
    {
        return Err(Error::Protocol(
            "Native capture selection is invalid".into(),
        ));
    }
    let mut native = stream::Native::capture(&spec)?;
    let deadline = Instant::now() + Duration::from_secs(4);
    let mut plan: Option<CapturePlan> = None;
    loop {
        native.iterate()?;
        native.bind_objects()?;
        if let Some(error) = native.state_mut().error.take() {
            return Err(Error::Unavailable(error));
        }
        if std::mem::take(&mut native.state_mut().restart_links) {
            native.clear_links()?;
            native.state_mut().capture_gate = None;
            plan = None;
            continue;
        }
        if !native.state().announced && Instant::now() >= deadline {
            return Err(Error::Timeout);
        }
        if native.state().announced && native.state().revision == native.state().checked {
            continue;
        }
        let revision = native.state().revision;
        let dump = native.state().dump()?;
        if native.state().announced {
            native
                .state_mut()
                .capture_gate
                .as_mut()
                .ok_or_else(|| Error::Protocol("Capture PCM gate is absent".into()))?
                .observe(&dump)?;
        } else {
            if native.barrier_pending() {
                continue;
            }
            if let Some(current) = &plan {
                match current.ready_from_dump(&dump) {
                    Ok(Some(ready)) => {
                        let mut expected = native.owned_link_ids();
                        let mut actual = ready.link_ids();
                        expected.sort_unstable();
                        actual.sort_unstable();
                        if expected.len() == spec.target.layout.channels().len()
                            && expected == actual
                            && native.state().timing_ready
                        {
                            native
                                .state_mut()
                                .capture_gate
                                .as_mut()
                                .ok_or_else(|| {
                                    Error::Protocol("Capture PCM gate is absent".into())
                                })?
                                .observe(&dump)?;
                            std::io::stdout()
                                .write_all(logilux::playback::HELPER_READY.as_bytes())?;
                            native.state_mut().announced = true;
                        }
                    }
                    Ok(None) => {}
                    Err(_) => {
                        native.clear_links()?;
                        native.state_mut().capture_gate = None;
                        plan = None;
                        continue;
                    }
                }
            }
            if plan.is_none()
                && let Ok(current) =
                    CapturePlan::from_dump(&dump, &spec.target, &spec.name, std::process::id())
            {
                native.create_links(current.port_pairs())?;
                native.state_mut().capture_gate = Some(if spec.preserve_channels {
                    CaptureGate::preserving_channels(current.clone())
                } else {
                    CaptureGate::new(current.clone())
                });
                plan = Some(current);
            }
        }
        native.state_mut().checked = revision;
    }
}
