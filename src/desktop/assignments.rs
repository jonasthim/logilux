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
impl App {
    pub(super) fn assignment_controls(
        &mut self,
        ui: &mut egui::Ui,
        device: &crate::devices::Device,
    ) {
        if !crate::devices::assignment_controls::supported_connection(device) {
            return;
        }
        let Some(epoch) = self.readings.connection_epoch(&device.id) else {
            return;
        };
        let ready = self.connected && !self.topology_pending && self.pending == 0;
        let reading = self.assignment_inventory.result(&device.id, epoch);
        let mut refresh = false;
        ui.horizontal_wrapped(|ui| {
            ui.label(title("Device buttons", 14.));
            refresh = ui
                .add_enabled(ready, egui::Button::new("Refresh buttons"))
                .clicked()
                || (ready && reading.is_none());
        });
        match reading {
            Some(Ok(Some(inventory))) => {
                let configurable = inventory
                    .controls
                    .iter()
                    .filter(|control| control.can_reprogram())
                    .count();
                let noun = if configurable == 1 {
                    "button"
                } else {
                    "buttons"
                };
                ui.label(format!("{configurable} reprogrammable {noun} reported"));
                egui::CollapsingHeader::new("Reported physical controls")
                    .id_salt(&device.id)
                    .show(ui, |ui| {
                        for control in inventory.controls.iter().filter(|row| !row.is_virtual()) {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(mono(format!("Control 0x{:04X}", control.id), 12.));
                                ui.label(format!("Default task 0x{:04X}", control.default_task));
                                if control.can_reprogram() {
                                    ui.label("Reprogrammable");
                                }
                                if control.can_divert() {
                                    ui.label("Temporary software reporting");
                                }
                            });
                        }
                    });
            }
            Some(Ok(None)) => {
                ui.label("This device did not advertise a button table.");
            }
            Some(Err(message)) => {
                ui.colored_label(CAUTION, message);
            }
            None => {
                ui.label("Waiting for device buttons…");
            }
        }
        if refresh {
            self.send(Request::AssignmentControls {
                device_id: device.id.clone(),
                connection_epoch: epoch,
            });
        }
    }

    pub(super) fn assignments(
        &mut self,
        ui: &mut egui::Ui,
        device: &crate::devices::Device,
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
        self.assignment_controls(ui, device);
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
                    ui.add(
                        egui::DragValue::new(&mut d.key)
                            .range(1..=767)
                            .prefix("Output key "),
                    );
                }
                1 => {
                    ui.label("Chord (comma-separated key codes)");
                    ui.text_edit_singleline(&mut d.chord);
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
