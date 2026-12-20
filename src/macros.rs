use crate::{
    error::{Error, Result},
    input::keyboard::Keymap,
    model::{MacroDefinition, MacroStep, RepeatMode},
    protocol::MacroTextAccess,
};
use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};
pub(crate) fn manual_playback_limit(
    definition: &MacroDefinition,
    access: &MacroTextAccess,
) -> Option<&'static str> {
    if definition.mode == RepeatMode::WhileHeld {
        return Some("Arm while-held macros from the device’s Assignments page");
    }
    playback_limit(definition, access)
}

pub(crate) fn has_text(definition: &MacroDefinition) -> bool {
    definition
        .steps
        .iter()
        .any(|step| matches!(step, MacroStep::Text(text) if !text.is_empty()))
}

pub(crate) fn portal_text(definition: &MacroDefinition) -> bool {
    crate::application_focus::wayland_session() && has_text(definition)
}

pub(crate) fn needs_uinput(definition: &MacroDefinition) -> bool {
    !portal_text(definition)
        || definition
            .steps
            .iter()
            .any(|step| matches!(step, MacroStep::KeyDown(_) | MacroStep::KeyUp(_)))
}

pub(crate) fn playback_limit(
    definition: &MacroDefinition,
    access: &MacroTextAccess,
) -> Option<&'static str> {
    if has_text(definition) {
        if crate::application_focus::wayland_session() {
            match access {
                MacroTextAccess::Unavailable => {
                    return Some("Text playback is unavailable on this Wayland desktop");
                }
                MacroTextAccess::Ready => {}
                _ => {
                    return Some(
                        "Allow text playback in Macros before running or arming this macro",
                    );
                }
            }
        } else if std::env::var_os("DISPLAY").is_none() {
            return Some("Text playback needs an active desktop keyboard layout");
        }
        let mut held = 0usize;
        for step in &definition.steps {
            match step {
                MacroStep::KeyDown(_) => held += 1,
                MacroStep::KeyUp(_) => held = held.saturating_sub(1),
                MacroStep::Text(text) if !text.is_empty() && held > 0 => {
                    return Some("Release macro keys before typing text");
                }
                _ => {}
            }
        }
    }
    None
}

pub trait EventSink {
    fn key(&mut self, code: u16, pressed: bool) -> Result<()>;
    fn text(&mut self, _text: &str) -> Result<u32> {
        Err(Error::Unavailable(
            "Text macros require a keyboard-layout adapter".into(),
        ))
    }
}
pub(crate) struct DelayOnly;
impl EventSink for DelayOnly {
    fn key(&mut self, _: u16, _: bool) -> Result<()> {
        Err(Error::Protocol(
            "Delay-only macro attempted to send a key".into(),
        ))
    }
}

pub(crate) fn delay_only(definition: &MacroDefinition) -> bool {
    !has_text(definition)
        && !definition
            .steps
            .iter()
            .any(|step| matches!(step, MacroStep::KeyDown(_) | MacroStep::KeyUp(_)))
}

#[derive(Debug, Default)]
pub struct ExecutionReport {
    pub iterations: u32,
    pub events_sent: u32,
    pub cancelled: bool,
}
pub(crate) fn text_chars(text: &str) -> impl Iterator<Item = char> {
    let mut chars = text.chars().peekable();
    std::iter::from_fn(move || {
        chars.next().map(|character| {
            if character == '\r' {
                chars.next_if_eq(&'\n');
                '\n'
            } else {
                character
            }
        })
    })
}

fn validate_text(text: &str, map: &Keymap) -> Result<()> {
    if let Some(missing) = text_chars(text).find(|character| !map.contains_key(character)) {
        return Err(Error::Unavailable(format!(
            "Cannot verify a keystroke for U+{:04X} on the active layout and Logilux output keyboard",
            u32::from(missing),
        )));
    }
    Ok(())
}

pub(crate) fn validate_text_steps(definition: &MacroDefinition, map: &Keymap) -> Result<()> {
    for step in &definition.steps {
        if let MacroStep::Text(text) = step {
            validate_text(text, map)?;
        }
    }
    Ok(())
}

fn emit_key(
    sink: &mut impl EventSink,
    pressed: &mut Vec<u16>,
    report: &mut ExecutionReport,
    code: u16,
    down: bool,
) -> Result<()> {
    if down {
        pressed.push(code);
    }
    sink.key(code, down)?;
    if !down {
        pressed.retain(|&key| key != code);
    }
    report.events_sent += 1;
    Ok(())
}

pub fn execute(
    definition: &MacroDefinition,
    sink: &mut impl EventSink,
    cancel: &AtomicBool,
) -> Result<ExecutionReport> {
    execute_with_keymap(definition, sink, cancel, None)
}

pub(crate) fn execute_with_keymap(
    definition: &MacroDefinition,
    sink: &mut impl EventSink,
    cancel: &AtomicBool,
    mut keymap: Option<&mut dyn FnMut() -> Result<Keymap>>,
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
                        emit_key(sink, &mut pressed, &mut report, *code, true)?;
                    }
                    MacroStep::KeyUp(code) => {
                        emit_key(sink, &mut pressed, &mut report, *code, false)?;
                    }
                    MacroStep::Text(text) if text.is_empty() => {}
                    MacroStep::Text(text) => {
                        if let Some(read_layout) = keymap.as_mut() {
                            let layout = read_layout();
                            if cancel.load(Ordering::Relaxed) {
                                report.cancelled = true;
                                break;
                            }
                            let layout = layout?;
                            validate_text(text, &layout)?;
                            for character in text_chars(text) {
                                if cancel.load(Ordering::Relaxed) {
                                    report.cancelled = true;
                                    break;
                                }
                                let stroke = layout[&character];
                                for modifier in stroke.modifiers.into_iter().flatten() {
                                    emit_key(sink, &mut pressed, &mut report, modifier, true)?;
                                }
                                emit_key(sink, &mut pressed, &mut report, stroke.key, true)?;
                                emit_key(sink, &mut pressed, &mut report, stroke.key, false)?;
                                for modifier in stroke.modifiers.into_iter().rev().flatten() {
                                    emit_key(sink, &mut pressed, &mut report, modifier, false)?;
                                }
                            }
                        } else {
                            report.events_sent += sink.text(text)?;
                        }
                    }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::keyboard::Stroke;

    #[derive(Default)]
    struct Sink {
        events: Vec<(u16, bool)>,
        fail_on_press: Option<u16>,
    }

    impl EventSink for Sink {
        fn key(&mut self, code: u16, pressed: bool) -> Result<()> {
            self.events.push((code, pressed));
            if pressed && Some(code) == self.fail_on_press {
                return Err(Error::Unavailable("Synthetic input failure".into()));
            }
            Ok(())
        }
    }

    fn example_layout() -> Keymap {
        Keymap::from([
            (
                '€',
                Stroke {
                    key: 18,
                    modifiers: [None, Some(100)],
                },
            ),
            (
                'A',
                Stroke {
                    key: 30,
                    modifiers: [Some(42), None],
                },
            ),
            (
                '\n',
                Stroke {
                    key: 28,
                    modifiers: [None, None],
                },
            ),
        ])
    }

    #[test]
    fn text_emits_layout_strokes_and_normalizes_windows_line_breaks() {
        let mut definition = MacroDefinition::new("Type");
        definition.steps = vec![MacroStep::Text("€\r\nA".into())];
        let mut sink = Sink::default();
        let mut read_keymap = || Ok(example_layout());
        let report = execute_with_keymap(
            &definition,
            &mut sink,
            &AtomicBool::new(false),
            Some(&mut read_keymap),
        )
        .unwrap();
        assert_eq!(report.iterations, 1);
        assert_eq!(report.events_sent, 10);
        assert_eq!(
            sink.events,
            [
                (100, true),
                (18, true),
                (18, false),
                (100, false),
                (28, true),
                (28, false),
                (42, true),
                (30, true),
                (30, false),
                (42, false)
            ]
        );
    }

    #[test]
    fn text_rejects_an_unmapped_suffix_and_releases_a_modifier_after_failure() {
        let mut definition = MacroDefinition::new("Type");
        definition.steps = vec![MacroStep::Text("€🦀".into())];
        assert!(validate_text_steps(&definition, &example_layout()).is_err());
        let mut sink = Sink::default();
        let mut read_keymap = || Ok(example_layout());
        let cancel = AtomicBool::new(false);
        assert!(
            execute_with_keymap(&definition, &mut sink, &cancel, Some(&mut read_keymap)).is_err()
        );
        assert!(sink.events.is_empty());

        definition.steps = vec![MacroStep::Text("€".into())];
        sink.fail_on_press = Some(18);
        assert!(
            execute_with_keymap(&definition, &mut sink, &cancel, Some(&mut read_keymap)).is_err()
        );
        assert_eq!(
            sink.events,
            [(100, true), (18, true), (18, false), (100, false)]
        );
    }
}
