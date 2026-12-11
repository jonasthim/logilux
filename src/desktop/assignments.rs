use super::*;
#[derive(Clone)]
pub(super) struct AssignmentDraft {
    pub kind: usize,
    pub key: u16,
    pub chord: String,
    pub macro_id: Option<uuid::Uuid>,
    pub text: String,
    pub program: String,
    pub args: String,
}
impl Default for AssignmentDraft {
    fn default() -> Self {
        Self {
            kind: 0,
            key: 57,
            chord: "29, 30".into(),
            macro_id: None,
            text: String::new(),
            program: String::new(),
            args: "[]".into(),
        }
    }
}
impl From<&Assignment> for AssignmentDraft {
    fn from(a: &Assignment) -> Self {
        let mut d = Self::default();
        match a {
            Assignment::Key(k) => d.key = *k,
            Assignment::Chord(k) => {
                d.kind = 1;
                d.chord = k.iter().map(u16::to_string).collect::<Vec<_>>().join(", ");
            }
            Assignment::Macro(id) => {
                d.kind = 2;
                d.macro_id = Some(*id);
            }
            Assignment::Text(t) => {
                d.kind = 3;
                d.text = t.clone();
            }
            Assignment::Launch { program, args } => {
                d.kind = 4;
                d.program = program.clone();
                d.args = serde_json::to_string(args).unwrap();
            }
            Assignment::Disabled => d.kind = 5,
        }
        d
    }
}
impl AssignmentDraft {
    pub fn build(&self) -> std::result::Result<Assignment, String> {
        let a = match self.kind {
            0 => Assignment::Key(self.key),
            1 => Assignment::Chord(
                self.chord
                    .split(',')
                    .map(|s| {
                        s.trim()
                            .parse::<u16>()
                            .map_err(|_| "Enter comma-separated Linux key codes".to_owned())
                    })
                    .collect::<std::result::Result<Vec<_>, _>>()?,
            ),
            2 => Assignment::Macro(self.macro_id.ok_or("Choose a saved macro")?),
            3 => Assignment::Text(self.text.clone()),
            4 => Assignment::Launch {
                program: self.program.clone(),
                args: serde_json::from_str::<Vec<String>>(&self.args)
                    .map_err(|_| "Arguments must be a JSON array of strings")?,
            },
            _ => Assignment::Disabled,
        };
        a.validate().map_err(|e| e.to_string())?;
        Ok(a)
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum KeyCapture {
    Input,
    Output,
    Chord,
}

enum CaptureResult {
    Cancel,
    Key(u16),
    Chord(Vec<u16>),
}

impl KeyCapture {
    fn event(self, event: &egui::Event) -> Option<CaptureResult> {
        let egui::Event::Key {
            key,
            physical_key,
            modifiers,
            pressed: true,
            repeat: false,
        } = event
        else {
            return None;
        };
        if *key == egui::Key::Escape && modifiers.is_none() {
            return Some(CaptureResult::Cancel);
        }
        let code = physical_key.and_then(macro_recording::linux_key)?;
        if self == Self::Chord {
            let mut keys: Vec<_> = macro_recording::modifier_codes(*modifiers).collect();
            if keys.is_empty() || modifiers.mac_cmd {
                return None;
            }
            keys.push(code);
            Some(CaptureResult::Chord(keys))
        } else {
            modifiers.is_none().then_some(CaptureResult::Key(code))
        }
    }
}

fn event_key(event: &egui::Event) -> Option<(egui::Key, bool)> {
    let egui::Event::Key {
        key,
        physical_key,
        pressed,
        ..
    } = event
    else {
        return None;
    };
    Some((physical_key.unwrap_or(*key), *pressed))
}

impl App {
    pub(super) fn capture_assignment_keys(&mut self, ctx: &egui::Context) {
        let capture = self.assignment_key_capture;
        if capture.is_none() && self.captured_assignment_key.is_none() {
            return;
        }
        let selection = ctx.input_mut(|input| {
            if !macro_recording::window_captures_keys(input) {
                self.captured_assignment_key = None;
                input
                    .events
                    .retain(|event| !macro_recording::keyboard_event(event));
                return capture.map(|_| CaptureResult::Cancel);
            }
            if self.captured_assignment_key.is_some() {
                input.events.retain(|event| {
                    if let Some((key, pressed)) = event_key(event)
                        && self.captured_assignment_key == Some(key)
                    {
                        if !pressed {
                            self.captured_assignment_key = None;
                        }
                        false
                    } else {
                        true
                    }
                });
            }
            let capture = capture?;
            let mut events = input.events.iter();
            let selection = events
                .find_map(|event| capture.event(event).zip(event_key(event)))
                .map(|(result, (key, _))| {
                    if !events.any(|event| event_key(event) == Some((key, false))) {
                        self.captured_assignment_key = Some(key);
                    }
                    result
                });
            input
                .events
                .retain(|event| !macro_recording::keyboard_event(event));
            selection
        });
        let Some(selection) = selection else {
            return;
        };
        self.assignment_key_capture = None;
        match (capture, selection) {
            (Some(KeyCapture::Input), CaptureResult::Key(code)) => self.key_code = code,
            (Some(KeyCapture::Output), CaptureResult::Key(code)) => {
                self.assignment_draft.key = code
            }
            (_, CaptureResult::Chord(keys)) => {
                self.assignment_draft.chord = keys
                    .iter()
                    .map(u16::to_string)
                    .collect::<Vec<_>>()
                    .join(", ");
            }
            _ => {}
        }
    }

    pub(super) fn assignment_key_dialog(&mut self, ctx: &egui::Context) {
        let Some(capture) = self.assignment_key_capture else {
            return;
        };
        let instruction = match capture {
            KeyCapture::Input => "Press the input key",
            KeyCapture::Output => "Press the output key",
            KeyCapture::Chord => "Hold Ctrl, Shift or Alt and press a key",
        };
        let modal = egui::Modal::new(egui::Id::unique("assignment_key_capture")).show(ctx, |ui| {
            ui.set_min_width(350.);
            ui.label(title(instruction, 18.));
            ui.label("Use the number row and left-side modifiers. Enter Linux codes for keypad keys and right-side modifiers.");
            ui.button("Cancel").clicked()
        });
        if modal.inner || modal.should_close() {
            self.assignment_key_capture = None;
        }
    }

    pub(super) fn assignments(
        &mut self,
        ui: &mut egui::Ui,
        profile: &mut Profile,
        changed: &mut bool,
    ) {
        ui.heading("Assignments");
        widgets::badge(ui, presentation::Support::SavedOnly);
        ui.label(
            RichText::new(
                "Bindings use Linux key codes. Physical button triggers are not connected yet.",
            )
            .color(MUTED),
        );
        ui.add_space(16.);
        egui::Grid::new("binding_table")
            .num_columns(3)
            .spacing([20., 12.])
            .striped(true)
            .show(ui, |ui| {
                ui.label(label("INPUT CODE"));
                ui.label(label("ASSIGNMENT"));
                ui.label(label("ACTIONS"));
                ui.end_row();
                for (key, value) in profile.bindings.clone() {
                    ui.label(mono(key.to_string(), 12.));
                    ui.add(egui::Label::new(format!("{value:?}")).wrap());
                    ui.horizontal(|ui| {
                        if ui.small_button("Edit").clicked() {
                            self.key_code = key;
                            self.assignment_draft = AssignmentDraft::from(&value);
                        }
                        if ui.small_button("Remove").clicked() {
                            profile.bindings.remove(&key);
                            *changed = true;
                        }
                    });
                    ui.end_row();
                }
            });
        ui.add_space(20.);
        card().show(ui, |ui| {
            ui.label(title("Add or replace assignment", 14.));
            ui.horizontal_wrapped(|ui| {
                ui.label("Input code");
                ui.add(egui::DragValue::new(&mut self.key_code).range(1..=767));
                if ui.small_button("Capture input").clicked() {
                    self.assignment_key_capture = Some(KeyCapture::Input);
                }
                egui::ComboBox::from_id_salt("assignment_type")
                    .selected_text(
                        ["Key", "Chord", "Macro", "Text", "Launch", "Disabled"]
                            [self.assignment_draft.kind],
                    )
                    .show_ui(ui, |ui| {
                        for (i, name) in ["Key", "Chord", "Macro", "Text", "Launch", "Disabled"]
                            .iter()
                            .enumerate()
                        {
                            ui.selectable_value(&mut self.assignment_draft.kind, i, *name);
                        }
                    });
            });
            let d = &mut self.assignment_draft;
            match d.kind {
                0 => {
                    ui.horizontal_wrapped(|ui| {
                        ui.add(
                            egui::DragValue::new(&mut d.key)
                                .range(1..=767)
                                .prefix("Output key "),
                        );
                        if ui.small_button("Capture output").clicked() {
                            self.assignment_key_capture = Some(KeyCapture::Output);
                        }
                    });
                }
                1 => {
                    ui.label("Chord (comma-separated key codes)");
                    ui.horizontal_wrapped(|ui| {
                        ui.text_edit_singleline(&mut d.chord);
                        if ui.small_button("Capture chord").clicked() {
                            self.assignment_key_capture = Some(KeyCapture::Chord);
                        }
                    });
                }
                2 => {
                    egui::ComboBox::from_id_salt("assignment_macro")
                        .selected_text(
                            self.editor
                                .snapshot
                                .macros
                                .iter()
                                .find(|m| Some(m.id) == d.macro_id)
                                .map(|m| m.name.as_str())
                                .unwrap_or("Choose saved macro"),
                        )
                        .show_ui(ui, |ui| {
                            for m in &self.editor.snapshot.macros {
                                ui.selectable_value(&mut d.macro_id, Some(m.id), &m.name);
                            }
                        });
                }
                3 => {
                    ui.text_edit_multiline(&mut d.text);
                }
                4 => {
                    ui.label("Program");
                    ui.text_edit_singleline(&mut d.program);
                    ui.label("Arguments (JSON string array)");
                    ui.text_edit_singleline(&mut d.args);
                }
                _ => {
                    ui.label("Disable this input.");
                }
            }
            if ui.button("Save binding to draft").clicked() {
                match self.assignment_draft.build() {
                    Ok(a) => {
                        profile.bindings.insert(self.key_code, a);
                        *changed = true;
                    }
                    Err(e) => self.notice = Some((e, true)),
                }
            }
        });
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn focused_capture_uses_physical_codes_and_keeps_modified_keys_for_chords() {
        let event = |physical_key, modifiers, repeat| egui::Event::Key {
            key: egui::Key::S,
            physical_key,
            pressed: true,
            repeat,
            modifiers,
        };
        let plain = event(Some(egui::Key::A), egui::Modifiers::NONE, false);
        assert!(matches!(
            KeyCapture::Input.event(&plain),
            Some(CaptureResult::Key(30))
        ));
        assert!(KeyCapture::Chord.event(&plain).is_none());
        let chord = event(Some(egui::Key::A), egui::Modifiers::CTRL, false);
        assert!(
            matches!(KeyCapture::Chord.event(&chord), Some(CaptureResult::Chord(keys)) if keys == [29, 30])
        );
        assert!(KeyCapture::Output.event(&chord).is_none());
        assert!(
            KeyCapture::Input
                .event(&event(None, egui::Modifiers::NONE, false))
                .is_none()
        );
        assert!(
            KeyCapture::Output
                .event(&event(Some(egui::Key::A), egui::Modifiers::NONE, true))
                .is_none()
        );
    }

    #[test]
    fn capture_cancels_when_focus_leaves_and_returns_in_one_frame() {
        let root = tempfile::tempdir().unwrap();
        let (tx, _) = std::sync::mpsc::channel();
        let (_, rx) = std::sync::mpsc::channel();
        let mut app = App::new(root.path().into(), tx, rx);
        app.assignment_key_capture = Some(KeyCapture::Output);
        let events = vec![
            egui::Event::WindowFocused(false),
            egui::Event::WindowFocused(true),
            egui::Event::Key {
                key: egui::Key::A,
                physical_key: Some(egui::Key::A),
                modifiers: egui::Modifiers::NONE,
                pressed: true,
                repeat: false,
            },
        ];
        let ctx = egui::Context::default();
        let mut frame = ctx.run_ui(
            egui::RawInput {
                events,
                ..Default::default()
            },
            |ui| {
                app.capture_assignment_keys(ui.ctx());
                assert!(app.assignment_key_capture.is_none());
                assert_eq!(app.assignment_draft.key, 57);
                assert!(!ui.ctx().input(|input| input.key_pressed(egui::Key::A)));
            },
        );
        frame.textures_delta.clear();
    }

    #[test]
    fn captured_shortcut_is_consumed_until_its_key_is_released() {
        let root = tempfile::tempdir().unwrap();
        let (tx, _) = std::sync::mpsc::channel();
        let (_, rx) = std::sync::mpsc::channel();
        let mut app = App::new(root.path().into(), tx, rx);
        let ctx = egui::Context::default();
        for key in [egui::Key::S, egui::Key::K] {
            app.assignment_key_capture = Some(KeyCapture::Chord);
            for (pressed, repeat, shortcut_available) in [
                (true, false, false),
                (true, true, false),
                (false, false, false),
                (true, false, true),
                (false, false, false),
            ] {
                let events = vec![egui::Event::Key {
                    key,
                    physical_key: Some(key),
                    modifiers: egui::Modifiers::CTRL,
                    pressed,
                    repeat,
                }];
                let mut frame = ctx.run_ui(
                    egui::RawInput {
                        events,
                        ..Default::default()
                    },
                    |ui| {
                        app.capture_assignment_keys(ui.ctx());
                        assert!(app.assignment_key_capture.is_none());
                        assert_eq!(
                            ui.ctx()
                                .input_mut(|input| input.consume_key(egui::Modifiers::CTRL, key)),
                            shortcut_available
                        );
                    },
                );
                frame.textures_delta.clear();
            }
        }
        assert_eq!(app.assignment_draft.chord, "29, 37");
    }

    #[test]
    fn assignment_editor_preserves_all_variants_and_rejects_bad_keys_or_arguments() {
        let macro_id = uuid::Uuid::new_v4();
        let values = [
            Assignment::Key(57),
            Assignment::Chord(vec![29, 30]),
            Assignment::Macro(macro_id),
            Assignment::Text("a b".into()),
            Assignment::Launch {
                program: "/path with spaces/app".into(),
                args: vec!["one argument".into(), "two".into()],
            },
            Assignment::Disabled,
        ];
        for value in values {
            assert_eq!(AssignmentDraft::from(&value).build().unwrap(), value);
        }
        let bad = AssignmentDraft {
            kind: 1,
            chord: "29, nope".into(),
            ..Default::default()
        };
        assert!(bad.build().is_err());
        assert!(
            AssignmentDraft {
                key: 0,
                ..Default::default()
            }
            .build()
            .is_err()
        );
        assert!(
            AssignmentDraft {
                kind: 4,
                program: "app".into(),
                args: "not JSON".into(),
                ..Default::default()
            }
            .build()
            .is_err()
        );
    }
}
