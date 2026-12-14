use crate::{
    error::{Error, Result},
    model::{MacroDefinition, MacroStep, RepeatMode},
};
use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};
pub(crate) fn manual_playback_limit(definition: &MacroDefinition) -> Option<&'static str> {
    if definition.mode == RepeatMode::WhileHeld {
        return Some("Arm while-held macros from the device’s Assignments page");
    }
    definition
        .steps
        .iter()
        .any(|step| matches!(step, MacroStep::Text(_)))
        .then_some(
            "Text playback needs a keyboard-layout adapter; key-code sequences are supported",
        )
}

pub trait EventSink {
    fn key(&mut self, code: u16, pressed: bool) -> Result<()>;
    fn text(&mut self, _text: &str) -> Result<()> {
        Err(Error::Unavailable(
            "Text macros require a keyboard-layout adapter".into(),
        ))
    }
}
#[derive(Debug, Default)]
pub struct ExecutionReport {
    pub iterations: u32,
    pub events_sent: u32,
    pub cancelled: bool,
}
pub(crate) fn supports_linux_playback(definition: &MacroDefinition) -> bool {
    definition
        .steps
        .iter()
        .all(|step| !matches!(step, MacroStep::Text(_)))
}

pub fn execute(
    definition: &MacroDefinition,
    sink: &mut impl EventSink,
    cancel: &AtomicBool,
) -> Result<ExecutionReport> {
    definition.validate()?;
    let mut report = ExecutionReport::default();
    let mut pressed = Vec::new();
    let limit = match definition.mode {
        RepeatMode::Once => Some(1),
        RepeatMode::Count(n) => Some(u32::from(n)),
        _ => None,
    };
    loop {
        if cancel.load(Ordering::Relaxed) {
            report.cancelled = true;
            break;
        }
        let cycle = (|| -> Result<()> {
            for step in &definition.steps {
                if cancel.load(Ordering::Relaxed) {
                    report.cancelled = true;
                    break;
                }
                match step {
                    MacroStep::KeyDown(code) => {
                        pressed.push(*code);
                        sink.key(*code, true)?;
                        report.events_sent += 1;
                    }
                    MacroStep::KeyUp(code) => {
                        sink.key(*code, false)?;
                        pressed.retain(|c| c != code);
                        report.events_sent += 1;
                    }
                    MacroStep::Text(text) => sink.text(text)?,
                    MacroStep::Delay(ms) => {
                        let end = Instant::now() + Duration::from_millis(u64::from(*ms));
                        while Instant::now() < end {
                            if cancel.load(Ordering::Relaxed) {
                                report.cancelled = true;
                                break;
                            }
                            std::thread::sleep(
                                end.saturating_duration_since(Instant::now())
                                    .min(Duration::from_millis(5)),
                            );
                        }
                    }
                }
            }
            Ok(())
        })();
        let mut cleanup_failure = None;
        for code in pressed.drain(..).rev() {
            match sink.key(code, false) {
                Ok(()) => report.events_sent += 1,
                Err(e) => cleanup_failure = Some(e),
            }
        }
        if let Some(error) = cleanup_failure {
            return Err(Error::Protocol(format!(
                "Macro key cleanup failed: {error}"
            )));
        }
        cycle?;
        if report.cancelled || cancel.load(Ordering::Relaxed) {
            report.cancelled = true;
            break;
        }
        report.iterations += 1;
        if limit.is_some_and(|n| report.iterations >= n) {
            break;
        }
        if limit.is_none() {
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    Ok(report)
}
