//! Native playback is isolated so the owner can bound every startup/stop.
#[path = "native_audio/capture_chunk.rs"]
mod capture_chunk;
#[path = "native_audio/ffi.rs"]
mod ffi;
#[path = "native_audio/graph.rs"]
mod graph;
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
}
pub fn run() -> Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args == ["--version"] {
        println!("logilux-audio {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    let usage = || {
        Error::Protocol(
            "Usage: logilux-audio playback|capture SPEC_JSON (internal raw F32LE helper)".into(),
        )
    };
    if args.len() != 2
        || !matches!(args[0].as_str(), "playback" | "capture")
        || args[1].len() > 8192
    {
        return Err(usage());
    }
    if args[0] == "capture" {
        return capture(serde_json::from_str(&args[1])?);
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

fn capture(spec: CaptureSpec) -> Result<()> {
    use logilux::capture::{CaptureGate, CapturePlan};
    let valid = |s: &str| !s.is_empty() && s.len() <= 1024 && !s.chars().any(char::is_control);
    if !valid(&spec.name)
        || !valid(&spec.target.node)
        || !valid(&spec.target.source)
        || spec.target.serial == 0
        || [spec.target.node.as_str(), spec.target.source.as_str()]
            .iter()
            .any(|s| {
                s.starts_with("logilux_microphone_") || s.starts_with("ghub_linux_microphone_")
            })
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
                native.state_mut().capture_gate = Some(CaptureGate::new(current.clone()));
                plan = Some(current);
            }
        }
        native.state_mut().checked = revision;
    }
}
