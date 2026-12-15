use super::*;
use crate::devices::assignment_controls::{Inventory, Mapping, Remap};

#[derive(Debug, Eq, PartialEq)]
pub(super) struct ReportingQuery {
    pub device_id: String,
    pub epoch: u64,
    pub control_id: u16,
}

#[derive(Default)]
pub(super) struct ReportingRead {
    query: Option<ReportingQuery>,
    result: Option<std::result::Result<Mapping, String>>,
    target: Option<u16>,
}

impl ReportingRead {
    fn start(&mut self, query: ReportingQuery) {
        self.query = Some(query);
        self.result = None;
        self.target = None;
    }

    pub fn complete(
        &mut self,
        query: &ReportingQuery,
        result: std::result::Result<Mapping, String>,
    ) {
        if self.query.as_ref() == Some(query) {
            self.result = Some(result);
        }
    }

    fn shows(&self, device_id: &str, epoch: u64, control_id: u16) -> bool {
        self.query.as_ref().is_some_and(|query| {
            query.device_id == device_id && query.epoch == epoch && query.control_id == control_id
        })
    }
}
#[derive(Default)]
pub(super) struct ButtonMacroPicker {
    connection: Option<(String, u64)>,
    control: Option<u16>,
    macro_id: Option<uuid::Uuid>,
}

enum ButtonMacroAction {
    Read(u16),
    Arm {
        control_id: u16,
        macro_id: uuid::Uuid,
        proof: crate::protocol::ButtonMacroProof,
    },
    Stage {
        control_id: u16,
        macro_id: uuid::Uuid,
    },
    Stop,
}

struct ButtonMacroReadiness {
    inspect_and_arm: bool,
    restore: bool,
}

impl ButtonMacroPicker {
    fn select_device(&mut self, device_id: &str, epoch: u64) {
        if self
            .connection
            .as_ref()
            .is_none_or(|(id, previous)| id != device_id || *previous != epoch)
        {
            *self = Self {
                connection: Some((device_id.into(), epoch)),
                ..Default::default()
            };
        }
    }

    fn show(
        &mut self,
        ui: &mut egui::Ui,
        inventory: &Inventory,
        reporting: &ReportingRead,
        snapshot: &crate::protocol::Snapshot,
        readiness: ButtonMacroReadiness,
        has_profile: bool,
    ) -> Option<ButtonMacroAction> {
        let (device_id, epoch) = self.connection.as_ref()?;
        let ready = readiness.inspect_and_arm;
        card()
            .show(ui, |ui| {
                ui.label(title("Button macro", 14.));
                let arm_ready = ready && snapshot.button_macros.is_empty();
                if !snapshot.button_macros.is_empty() {
                    let mut local = false;
                    for binding in snapshot
                        .button_macros
                        .iter()
                        .filter(|binding| binding.device_id == *device_id)
                    {
                        local = true;
                        let name = snapshot
                            .macros
                            .iter()
                            .find(|m| m.id == binding.macro_id)
                            .map_or("Saved macro", |m| m.name.as_str());
                        ui.label(format!(
                            "{name} armed on control 0x{:04X}",
                            binding.control_id
                        ));
                    }
                    if !local {
                        ui.label("Button macros are armed on other devices.");
                    }
                    let restore = if snapshot.button_macros.len() == 1 {
                        "Restore button"
                    } else {
                        "Restore buttons"
                    };
                    if ui
                        .add_enabled(readiness.restore, egui::Button::new(restore))
                        .clicked()
                    {
                        return Some(ButtonMacroAction::Stop);
                    }
                    if !has_profile {
                        return None;
                    }
                }
                if snapshot.button_restore_pending {
                    ui.label("Button restoration pending");
                    if ui
                        .add_enabled(readiness.restore, egui::Button::new("Retry restore"))
                        .clicked()
                    {
                        return Some(ButtonMacroAction::Stop);
                    }
                }

                let controls = || {
                    inventory
                        .controls
                        .iter()
                        .filter(|row| row.supports_macro_trigger())
                };
                let macros = || {
                    snapshot.macros.iter().filter(|m| {
                        crate::macros::playback_limit(m, &snapshot.macro_text_access).is_none()
                    })
                };
                if !controls().any(|row| self.control == Some(row.id)) {
                    self.control = controls().next().map(|row| row.id);
                }
                if !macros().any(|m| self.macro_id == Some(m.id)) {
                    self.macro_id = None;
                }
                let Some(control) = self.control else {
                    ui.label("This device has no eligible macro buttons.");
                    return None;
                };
                if macros().next().is_none() {
                    ui.label("Save a key-based macro in Macros to use it here.");
                    return None;
                }
                ui.add_enabled_ui(ready, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        egui::ComboBox::from_id_salt(("trigger_button", device_id))
                            .selected_text(format!("Control 0x{control:04X}"))
                            .show_ui(ui, |ui| {
                                for row in controls() {
                                    ui.selectable_value(
                                        &mut self.control,
                                        Some(row.id),
                                        format!("Control 0x{:04X}", row.id),
                                    );
                                }
                            });
                        egui::ComboBox::from_id_salt(("trigger_macro", device_id))
                            .selected_text(
                                macros()
                                    .find(|m| self.macro_id == Some(m.id))
                                    .map_or("Choose saved macro", |m| m.name.as_str()),
                            )
                            .show_ui(ui, |ui| {
                                for m in macros() {
                                    ui.selectable_value(&mut self.macro_id, Some(m.id), &m.name);
                                }
                            });
                    });
                });
                let control = self.control?;
                let proof = if reporting.shows(device_id, *epoch, control) {
                    match &reporting.result {
                        Some(Ok(mapping)) if !mapping.reporting.is_diverted() => {
                            Some(mapping.observation)
                        }
                        Some(Ok(_)) => {
                            ui.label("This button is already sending its input to software.");
                            None
                        }
                        Some(Err(message)) => {
                            ui.colored_label(CAUTION, message);
                            None
                        }
                        None => None,
                    }
                } else {
                    None
                };
                ui.horizontal_wrapped(|ui| {
                    let read = ui
                        .add_enabled(arm_ready, egui::Button::new("Read trigger button"))
                        .clicked();
                    let selected = macros().find(|m| self.macro_id == Some(m.id));
                    let arm = proof.zip(selected);
                    let start = ui
                        .add_enabled(
                            arm_ready && arm.is_some(),
                            widgets::primary("Arm button macro"),
                        )
                        .clicked();
                    let stage = has_profile
                        && ui
                            .add_enabled(
                                ready && selected.is_some(),
                                egui::Button::new("Add to profile draft"),
                            )
                            .clicked();
                    if read {
                        Some(ButtonMacroAction::Read(control))
                    } else if start && let Some((observation, m)) = arm {
                        Some(ButtonMacroAction::Arm {
                            control_id: control,
                            macro_id: m.id,
                            proof: crate::protocol::ButtonMacroProof {
                                observation,
                                macro_revision: m.revision,
                            },
                        })
                    } else if stage {
                        selected.map(|m| ButtonMacroAction::Stage {
                            control_id: control,
                            macro_id: m.id,
                        })
                    } else {
                        None
                    }
                })
                .inner
            })
            .inner
    }
}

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
    pub(super) fn assignment_controls(
        &mut self,
        ui: &mut egui::Ui,
        device: &crate::devices::Device,
        profile_draft: Option<(&mut Profile, &mut bool)>,
    ) {
        if !crate::devices::assignment_controls::supported_connection(device) {
            return;
        }
        let Some(epoch) = self.readings.connection_epoch(&device.id) else {
            return;
        };
        let ready = self.connected && !self.topology_pending && self.pending == 0;
        let restore_ready = !self.topology_pending && self.button_restore_ready();
        let reading = self.assignment_inventory.result(&device.id, epoch);
        let mut refresh = false;
        let mut inspect = None;
        let mut apply = None;
        let mut stage_mapping = None;
        let mut button_action = None;
        self.button_macro_picker.select_device(&device.id, epoch);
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
                if crate::devices::assignment_controls::known_endpoint(device) {
                    button_action = self.button_macro_picker.show(
                        ui,
                        inventory,
                        &self.assignment_reporting,
                        &self.editor.snapshot,
                        ButtonMacroReadiness {
                            inspect_and_arm: ready,
                            restore: restore_ready,
                        },
                        profile_draft.is_some(),
                    );
                }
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
                                if (control.can_reprogram() || control.can_divert())
                                    && ui
                                        .add_enabled(
                                            ready,
                                            egui::Button::new("Read current mapping"),
                                        )
                                        .clicked()
                                {
                                    inspect = Some(control.id);
                                }
                            });
                            if self
                                .assignment_reporting
                                .shows(&device.id, epoch, control.id)
                                && let Some(action) = show_reporting(
                                    ui,
                                    &mut self.assignment_reporting,
                                    inventory,
                                    ready
                                        && crate::devices::assignment_controls::known_endpoint(
                                            device,
                                        ),
                                    profile_draft.is_some(),
                                )
                            {
                                match action {
                                    NativeMappingAction::Apply(change) => {
                                        apply = Some((control.id, change));
                                    }
                                    NativeMappingAction::Stage(target) => {
                                        stage_mapping = Some((control.id, target));
                                    }
                                }
                            }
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
        match button_action {
            Some(ButtonMacroAction::Read(control_id)) => inspect = Some(control_id),
            Some(ButtonMacroAction::Arm {
                control_id,
                macro_id,
                proof,
            }) => {
                self.send(Request::ArmButtonMacro {
                    id: macro_id,
                    device_id: device.id.clone(),
                    control_id,
                    proof: Some(proof),
                });
                return;
            }
            Some(ButtonMacroAction::Stop) => {
                self.send(Request::CancelMacro);
                return;
            }
            Some(ButtonMacroAction::Stage {
                control_id,
                macro_id,
            }) => {
                if let Some((profile, changed)) = profile_draft {
                    let previous = profile
                        .button_macros
                        .entry(device.id.clone())
                        .or_default()
                        .insert(control_id, macro_id);
                    *changed |= previous != Some(macro_id);
                }
                return;
            }
            None => {}
        }
        if let Some((control, target)) = stage_mapping
            && let Some((profile, changed)) = profile_draft
        {
            let previous = profile
                .button_mappings
                .entry(device.id.clone())
                .or_default()
                .insert(control, target);
            *changed |= previous != Some(target);
            return;
        }
        if refresh {
            self.assignment_reporting = ReportingRead::default();
            self.send(Request::AssignmentControls {
                device_id: device.id.clone(),
                connection_epoch: epoch,
            });
        } else if let Some((control_id, change)) = apply
            .map(|(id, change)| (id, Some(change)))
            .or_else(|| inspect.map(|id| (id, None)))
        {
            self.assignment_reporting.start(ReportingQuery {
                device_id: device.id.clone(),
                epoch,
                control_id,
            });
            self.send(Request::AssignmentReporting {
                device_id: device.id.clone(),
                connection_epoch: epoch,
                control_id,
                change,
            });
        }
    }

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
            ui.label("Use the number row and left-side modifiers.");
            ui.label("Enter Linux codes for keypad keys and right-side modifiers.");
            ui.button("Cancel").clicked()
        });
        if modal.inner || modal.should_close() {
            self.assignment_key_capture = None;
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
        self.assignment_controls(ui, device, Some((profile, changed)));
        self.saved_button_mappings(ui, device, profile, changed);
        if let Some(bindings) = profile.button_macros.get_mut(&device.id) {
            let mut remove = None;
            card().show(ui, |ui| {
                ui.label(title("Profile button macros", 14.));
                for (&control_id, &macro_id) in bindings.iter() {
                    let name = self
                        .editor
                        .snapshot
                        .macros
                        .iter()
                        .find(|m| m.id == macro_id)
                        .map_or("Missing macro", |m| m.name.as_str());
                    ui.push_id(control_id, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(mono(format!("Control 0x{control_id:04X}"), 12.));
                            ui.label(name);
                            if ui.small_button("Remove button macro").clicked() {
                                remove = Some(control_id);
                            }
                        });
                    });
                }
            });
            if let Some(control_id) = remove {
                bindings.remove(&control_id);
                if bindings.is_empty() {
                    profile.button_macros.remove(&device.id);
                }
                *changed = true;
            }
        }
        ui.add_space(16.);
        ui.horizontal_wrapped(|ui| {
            ui.label(title("Saved bindings", 14.));
            widgets::badge(ui, presentation::Support::SavedOnly);
        });
        ui.label(RichText::new("These profile bindings use Linux key codes.").color(MUTED));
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

    fn saved_button_mappings(
        &mut self,
        ui: &mut egui::Ui,
        device: &crate::devices::Device,
        profile: &mut Profile,
        changed: &mut bool,
    ) {
        let Some(mappings) = profile.button_mappings.get_mut(&device.id) else {
            return;
        };
        let can_apply = self.connected
            && !self.topology_pending
            && self.pending == 0
            && !self.editor.dirty
            && !*changed
            && crate::devices::assignment_controls::supported_connection(device)
            && crate::devices::assignment_controls::known_endpoint(device)
            && self.editor.snapshot.profiles.iter().any(|saved| {
                saved.id == profile.id
                    && saved.revision == profile.revision
                    && saved.button_mappings.get(&device.id) == Some(mappings)
            });
        let mut remove = None;
        let mut apply = false;
        card().show(ui, |ui| {
            ui.label(title("Profile button mappings", 14.));
            for (&source, &target) in mappings.iter() {
                ui.push_id(source, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(mono(format!("Control 0x{source:04X}"), 12.));
                        ui.label(native_mapping_name(source, target));
                        if ui.small_button("Remove mapping").clicked() {
                            remove = Some(source);
                        }
                    });
                });
            }
            apply = ui
                .add_enabled(can_apply, egui::Button::new("Apply saved button mappings"))
                .clicked();
        });
        if let Some(source) = remove {
            mappings.remove(&source);
            if mappings.is_empty() {
                profile.button_mappings.remove(&device.id);
            }
            *changed = true;
        } else if apply {
            self.assignment_reporting = ReportingRead::default();
            self.send(Request::ApplyButtonMappings {
                device_id: device.id.clone(),
                profile_id: profile.id,
                expected_revision: profile.revision,
            });
        }
    }
}

enum NativeMappingAction {
    Apply(Remap),
    Stage(u16),
}

fn native_mapping_name(source: u16, target: u16) -> String {
    if source == target {
        "Use default action".into()
    } else {
        format!("Native action 0x{target:04X}")
    }
}

fn show_reporting(
    ui: &mut egui::Ui,
    read: &mut ReportingRead,
    inventory: &Inventory,
    ready: bool,
    can_stage: bool,
) -> Option<NativeMappingAction> {
    match &read.result {
        Some(Ok(current)) => {
            let reporting = &current.reporting;
            let mapping = reporting.mapped_to.map_or_else(
                || "Default control".into(),
                |target| format!("Mapped to control 0x{target:04X}"),
            );
            ui.horizontal_wrapped(|ui| {
                ui.label(mapping);
                if reporting.temporarily_diverted() {
                    ui.label("Temporarily diverted");
                }
                if reporting.persistently_diverted() {
                    ui.label("Persistently diverted");
                }
                if reporting.raw_movement_diverted() {
                    ui.label("Raw movement diverted");
                }
                if reporting.raw_wheel_reported() {
                    ui.label("Raw wheel reporting");
                }
            });
            let source = reporting.control_id;
            let available: Vec<_> = inventory.targets(source).collect();
            if reporting.is_diverted() || available.is_empty() {
                return None;
            }
            let current_target = reporting.mapped_to.unwrap_or(source);
            let target = read.target.get_or_insert(current_target);
            let label = |id| native_mapping_name(source, id);
            ui.horizontal_wrapped(|ui| {
                ui.add_enabled_ui(ready, |ui| {
                    egui::ComboBox::from_id_salt(("native_mapping", source))
                        .selected_text(label(*target))
                        .show_ui(ui, |ui| {
                            for control in &available {
                                ui.selectable_value(target, control.id, label(control.id));
                            }
                        });
                });
                let ready = ready && available.iter().any(|control| control.id == *target);
                if ui
                    .add_enabled(
                        ready && *target != current_target,
                        egui::Button::new("Apply button mapping"),
                    )
                    .clicked()
                {
                    Some(NativeMappingAction::Apply(Remap {
                        observation: current.observation,
                        target_id: *target,
                    }))
                } else if can_stage
                    && ui
                        .add_enabled(ready, egui::Button::new("Save mapping to draft"))
                        .clicked()
                {
                    Some(NativeMappingAction::Stage(*target))
                } else {
                    None
                }
            })
            .inner
        }
        Some(Err(message)) => {
            ui.colored_label(CAUTION, message);
            None
        }
        None => {
            ui.label("Reading mapping…");
            None
        }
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
