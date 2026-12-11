use super::{App, Page};
use crate::model::{MAX_MACRO_STEPS, MacroDefinition, MacroStep};
use eframe::egui::{Context, Event, Key, Modifiers};
use std::{
    collections::BTreeSet,
    time::{Duration, Instant},
};
use uuid::Uuid;

const LIMIT: Duration = Duration::from_secs(60);

pub(super) struct Recording {
    macro_id: Uuid,
    revision: u64,
    deadline: Instant,
    capacity: usize,
    steps: Vec<MacroStep>,
    pressed: Vec<u16>,
    preheld_modifiers: BTreeSet<u16>,
    last_event: Option<Instant>,
}

impl Recording {
    fn new(draft: &MacroDefinition, capacity: usize, modifiers: Modifiers, now: Instant) -> Self {
        Self {
            macro_id: draft.id,
            revision: draft.revision,
            deadline: now + LIMIT,
            capacity,
            steps: Vec::new(),
            pressed: Vec::new(),
            preheld_modifiers: modifier_codes(modifiers).collect(),
            last_event: None,
        }
    }

    fn matches(&self, draft: &MacroDefinition) -> bool {
        self.macro_id == draft.id && self.revision == draft.revision
    }

    pub(super) fn step_count(&self) -> usize {
        self.steps.len()
    }

    fn transition(&mut self, code: u16, pressed: bool, now: Instant) {
        match (pressed, self.pressed.iter().position(|held| *held == code)) {
            (true, None) => self.pressed.push(code),
            (false, Some(index)) => {
                self.pressed.remove(index);
            }
            _ => return,
        }
        if let Some(last) = self.last_event.replace(now) {
            let elapsed = now.saturating_duration_since(last).as_millis() as u32;
            if elapsed > 0 {
                self.steps.push(MacroStep::Delay(elapsed));
            }
        }
        self.steps.push(if pressed {
            MacroStep::KeyDown(code)
        } else {
            MacroStep::KeyUp(code)
        });
    }

    fn modifiers(&mut self, modifiers: Modifiers, now: Instant) {
        let current: BTreeSet<_> = modifier_codes(modifiers).collect();
        self.preheld_modifiers.retain(|code| current.contains(code));
        for code in [29, 42, 56] {
            self.transition(
                code,
                current.contains(&code) && !self.preheld_modifiers.contains(&code),
                now,
            );
        }
    }

    fn event(&mut self, event: &Event, now: Instant) {
        match event {
            Event::ModifiersChanged(modifiers) => self.modifiers(*modifiers, now),
            Event::Key {
                physical_key,
                modifiers,
                pressed,
                repeat,
                ..
            } => {
                self.modifiers(*modifiers, now);
                if !repeat && let Some(code) = physical_key.and_then(linux_key) {
                    self.transition(code, *pressed, now);
                }
            }
            _ => {}
        }
    }

    fn over_capacity(&self) -> bool {
        self.steps.len() + self.pressed.len() > self.capacity
    }

    fn finish(mut self, now: Instant) -> Vec<MacroStep> {
        let held = std::mem::take(&mut self.pressed);
        if let Some(last) = self.last_event
            && !held.is_empty()
            && self.steps.len() + held.len() < self.capacity
        {
            let elapsed = now.saturating_duration_since(last).as_millis() as u32;
            if elapsed > 0 {
                self.steps.push(MacroStep::Delay(elapsed));
            }
        }
        self.steps
            .extend(held.into_iter().rev().map(MacroStep::KeyUp));
        self.steps
    }
}

pub(super) fn modifier_codes(modifiers: Modifiers) -> impl Iterator<Item = u16> {
    [
        (29, modifiers.ctrl),
        (42, modifiers.shift),
        (56, modifiers.alt),
    ]
    .into_iter()
    .filter_map(|(code, held)| held.then_some(code))
}

// Linux input-event-codes.h. egui folds the numeric keypad and modifier sides.
pub(super) fn linux_key(key: Key) -> Option<u16> {
    use Key::*;
    Some(match key {
        Escape => 1,
        Num1 => 2,
        Num2 => 3,
        Num3 => 4,
        Num4 => 5,
        Num5 => 6,
        Num6 => 7,
        Num7 => 8,
        Num8 => 9,
        Num9 => 10,
        Num0 => 11,
        Minus => 12,
        Equals => 13,
        Backspace => 14,
        Tab => 15,
        Q => 16,
        W => 17,
        E => 18,
        R => 19,
        T => 20,
        Y => 21,
        U => 22,
        I => 23,
        O => 24,
        P => 25,
        OpenBracket => 26,
        CloseBracket => 27,
        Enter => 28,
        A => 30,
        S => 31,
        D => 32,
        F => 33,
        G => 34,
        H => 35,
        J => 36,
        K => 37,
        L => 38,
        Semicolon => 39,
        Quote => 40,
        Backtick => 41,
        Backslash => 43,
        Z => 44,
        X => 45,
        C => 46,
        V => 47,
        B => 48,
        N => 49,
        M => 50,
        Comma => 51,
        Period => 52,
        Slash => 53,
        Space => 57,
        F1 => 59,
        F2 => 60,
        F3 => 61,
        F4 => 62,
        F5 => 63,
        F6 => 64,
        F7 => 65,
        F8 => 66,
        F9 => 67,
        F10 => 68,
        F11 => 87,
        F12 => 88,
        Home => 102,
        ArrowUp => 103,
        PageUp => 104,
        ArrowLeft => 105,
        ArrowRight => 106,
        End => 107,
        ArrowDown => 108,
        PageDown => 109,
        Insert => 110,
        Delete => 111,
        Copy => 133,
        Paste => 135,
        Cut => 137,
        F13 => 183,
        F14 => 184,
        F15 => 185,
        F16 => 186,
        F17 => 187,
        F18 => 188,
        F19 => 189,
        F20 => 190,
        F21 => 191,
        F22 => 192,
        F23 => 193,
        F24 => 194,
        _ => return None,
    })
}

pub(super) fn keyboard_event(event: &Event) -> bool {
    matches!(
        event,
        Event::Key { .. }
            | Event::ModifiersChanged(_)
            | Event::Text(_)
            | Event::Ime(_)
            | Event::Copy
            | Event::Cut
            | Event::Paste(_)
            | Event::PasteImage(_)
            | Event::MiddleClickPaste { .. }
    )
}

enum RecordingAction {
    Finish,
    Cancel,
}

fn recording_action(event: &Event) -> Option<RecordingAction> {
    let Event::Key {
        key,
        pressed: true,
        repeat: false,
        modifiers,
        ..
    } = event
    else {
        return None;
    };
    if *modifiers != Modifiers::NONE {
        return None;
    }
    match key {
        Key::F11 => Some(RecordingAction::Finish),
        Key::F12 => Some(RecordingAction::Cancel),
        _ => None,
    }
}

// Keep the raw chord available to the recorder. Outside recording, preserve
// the native selection commands and ask the platform to supply paste data.
pub(super) fn clipboard_shortcuts(ctx: &Context) {
    let paste_requests = ctx.input_mut(|input| {
        let mut paste = 0;
        input.events.retain_mut(|event| {
            let Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } = event
            else {
                return true;
            };
            match (*key, modifiers.command_only()) {
                (Key::Copy, _) | (Key::C, true) => *event = Event::Copy,
                (Key::Cut, _) | (Key::X, true) => *event = Event::Cut,
                (Key::Paste, _) | (Key::V, true) => {
                    paste += 1;
                    return false;
                }
                _ => {}
            }
            true
        });
        paste
    });
    for _ in 0..paste_requests {
        ctx.send_viewport_cmd(eframe::egui::ViewportCommand::RequestPaste);
    }
    if paste_requests != 0 {
        ctx.request_repaint();
    }
}

impl App {
    pub(super) fn start_macro_recording(&mut self, ctx: &Context) {
        if self.pending != 0 || !ctx.input(|input| input.focused) {
            return;
        }
        if let Some(draft) = &self.macro_draft {
            let capacity = MAX_MACRO_STEPS.saturating_sub(draft.steps.len());
            if capacity < 2 {
                self.notice = Some(("Remove some steps before recording.".into(), true));
                return;
            }
            self.macro_recording = Some(Recording::new(
                draft,
                capacity,
                ctx.input(|input| input.modifiers),
                Instant::now(),
            ));
            self.notice = None;
            ctx.request_repaint_after(LIMIT);
        }
    }

    pub(super) fn finish_macro_recording(&mut self) {
        let Some(recording) = self.macro_recording.take() else {
            return;
        };
        let Some(draft) = self
            .macro_draft
            .as_mut()
            .filter(|draft| recording.matches(draft))
        else {
            return;
        };
        let now = Instant::now();
        if now >= recording.deadline {
            self.notice = Some((
                "Recording reached the 60-second limit and was discarded.".into(),
                true,
            ));
            return;
        }
        let steps = recording.finish(now);
        if steps.is_empty() {
            self.notice = Some(("No keys recorded.".into(), true));
            return;
        }
        let mut candidate = draft.clone();
        candidate.steps.extend(steps);
        if let Err(error) = candidate.validate() {
            self.notice = Some((error.to_string(), true));
            return;
        }
        *draft = candidate;
        self.macro_dirty = true;
    }

    pub(super) fn cancel_macro_recording(&mut self) {
        if self.macro_recording.take().is_some() {
            self.notice = Some(("Recording discarded.".into(), false));
        }
    }

    pub(super) fn check_macro_recording(&mut self, ctx: &Context) {
        let Some(recording) = &self.macro_recording else {
            return;
        };
        let now = Instant::now();
        if now >= recording.deadline {
            self.macro_recording = None;
            self.notice = Some((
                "Recording reached the 60-second limit and was discarded.".into(),
                true,
            ));
        } else if self.page != Page::Macros
            || self.modal_open()
            || self.palette_open
            || self
                .macro_draft
                .as_ref()
                .is_none_or(|draft| !recording.matches(draft))
            || !ctx.input(|input| {
                input.focused
                    && input.viewport().minimized != Some(true)
                    && !input.viewport().close_requested()
                    && !input
                        .events
                        .iter()
                        .any(|event| matches!(event, Event::WindowFocused(false)))
            })
        {
            self.cancel_macro_recording();
        } else {
            ctx.request_repaint_after(recording.deadline.saturating_duration_since(now));
        }
        if self.macro_recording.is_none() {
            ctx.input_mut(|input| input.events.retain(|event| !keyboard_event(event)));
        }
    }

    pub(super) fn record_macro_input(&mut self, ctx: &Context) {
        let was_recording = self.macro_recording.is_some();
        self.check_macro_recording(ctx);
        if !was_recording {
            return;
        }
        let now = Instant::now();
        let mut full = false;
        let mut action = None;
        ctx.input_mut(|input| {
            input.events.retain(|event| {
                if !keyboard_event(event) {
                    return true;
                }
                if !full
                    && action.is_none()
                    && let Some(recording) = self.macro_recording.as_mut()
                {
                    if let Some(shortcut) = recording_action(event) {
                        action = Some(shortcut);
                    } else {
                        recording.event(event, now);
                        full = recording.over_capacity();
                    }
                }
                false
            });
        });
        if full {
            self.macro_recording = None;
            self.notice = Some((
                "Recording exceeded the macro step limit and was discarded.".into(),
                true,
            ));
        } else {
            match action {
                Some(RecordingAction::Finish) => self.finish_macro_recording(),
                Some(RecordingAction::Cancel) => self.cancel_macro_recording(),
                None => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(physical: Key, pressed: bool, repeat: bool, modifiers: Modifiers) -> Event {
        Event::Key {
            key: Key::Q,
            physical_key: Some(physical),
            pressed,
            repeat,
            modifiers,
        }
    }

    #[test]
    fn records_physical_codes_and_timing_and_releases_keys_at_finish() {
        let now = Instant::now();
        let draft = MacroDefinition::new("Shortcut");
        let mut recording = Recording::new(&draft, 20, Modifiers::NONE, now);
        recording.event(&Event::ModifiersChanged(Modifiers::CTRL), now);
        recording.event(
            &key(Key::A, true, false, Modifiers::CTRL),
            now + Duration::from_millis(12),
        );
        recording.event(
            &key(Key::A, true, true, Modifiers::CTRL),
            now + Duration::from_millis(50),
        );
        assert_eq!(
            recording.finish(now + Duration::from_millis(100)),
            [
                MacroStep::KeyDown(29),
                MacroStep::Delay(12),
                MacroStep::KeyDown(30),
                MacroStep::Delay(88),
                MacroStep::KeyUp(30),
                MacroStep::KeyUp(29),
            ]
        );
    }

    #[test]
    fn ignores_preheld_modifiers_and_orphan_releases_and_counts_final_releases() {
        let now = Instant::now();
        let draft = MacroDefinition::new("Shortcut");
        let mut recording = Recording::new(&draft, 3, Modifiers::SHIFT, now);
        recording.event(&key(Key::B, false, false, Modifiers::SHIFT), now);
        recording.event(&Event::ModifiersChanged(Modifiers::NONE), now);
        recording.event(&key(Key::A, true, false, Modifiers::NONE), now);
        assert!(!recording.over_capacity());
        recording.event(&key(Key::B, true, false, Modifiers::NONE), now);
        assert!(recording.over_capacity());
        assert_eq!(
            recording.steps,
            [MacroStep::KeyDown(30), MacroStep::KeyDown(48)]
        );
    }

    #[test]
    fn focus_loss_discards_recording_even_if_focus_returns_in_the_same_frame() {
        let root = tempfile::tempdir().unwrap();
        let (tx, requests) = std::sync::mpsc::channel();
        let (_events, rx) = std::sync::mpsc::channel();
        let mut app = App::new(root.path().into(), tx, rx);
        app.page = Page::Macros;
        let draft = MacroDefinition::new("A macro");
        app.macro_draft = Some(draft.clone());
        app.macro_recording = Some(Recording::new(&draft, 100, Modifiers::NONE, Instant::now()));
        let ctx = Context::default();
        let events = vec![
            key(Key::A, true, false, Modifiers::NONE),
            Event::WindowFocused(false),
            Event::WindowFocused(true),
            key(Key::B, true, false, Modifiers::NONE),
        ];
        let mut output = ctx.run_ui(
            eframe::egui::RawInput {
                events,
                ..Default::default()
            },
            |ui| {
                app.record_macro_input(ui.ctx());
                assert!(
                    !ui.ctx()
                        .input(|input| input.events.iter().any(keyboard_event))
                );
                app.finish_macro_recording();
            },
        );
        output.textures_delta.clear();
        assert!(app.macro_recording.is_none());
        assert_eq!(app.macro_draft, Some(draft));
        assert!(requests.try_recv().is_err());
    }

    #[test]
    fn a_replaced_draft_or_expired_recording_cannot_append_steps() {
        let root = tempfile::tempdir().unwrap();
        let (tx, requests) = std::sync::mpsc::channel();
        let (_events, rx) = std::sync::mpsc::channel();
        let mut app = App::new(root.path().into(), tx, rx);
        let draft = MacroDefinition::new("A macro");
        let now = Instant::now();
        for expired in [true, false] {
            let mut recording = Recording::new(&draft, 100, Modifiers::NONE, now);
            recording.event(&key(Key::A, true, false, Modifiers::NONE), now);
            let mut current = draft.clone();
            if expired {
                recording.deadline = now;
            } else {
                current.revision += 1;
            }
            app.macro_recording = Some(recording);
            app.macro_draft = Some(current.clone());
            app.finish_macro_recording();
            assert!(app.macro_recording.is_none());
            assert_eq!(app.macro_draft, Some(current));
            assert!(!app.macro_dirty);
        }
        assert!(requests.try_recv().is_err());
    }
}
