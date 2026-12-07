use super::*;
impl App {
    pub(super) fn camera_controls(&mut self, ui: &mut egui::Ui, device: &crate::devices::Device) {
        ui.horizontal(|ui| {
            super::devices::illustration(ui, "CAMERA", ACCENT, egui::vec2(210., 145.));
            ui.vertical(|ui| {
                ui.heading("Image & camera");
                ui.label("Read the camera's current settings and supported ranges.");
                if ui
                    .add_enabled(self.pending == 0, egui::Button::new("Read camera controls"))
                    .clicked()
                {
                    self.send(Request::CameraControls {
                        device_id: device.id.clone(),
                    });
                }
                ui.label(
                    RichText::new("Reading controls does not capture video or change settings.")
                        .small()
                        .color(MUTED),
                );
            });
        });
        let Some(controls) = self
            .live_camera
            .as_ref()
            .filter(|(id, _)| id == &device.id)
            .map(|(_, controls)| controls.clone())
        else {
            ui.label("Read camera controls to show available settings.");
            return;
        };
        let Some(mut profile) = self.editor.draft.clone() else {
            ui.label("Create a profile to edit camera preferences.");
            if ui.button("Create Desktop profile").clicked() {
                self.new_profile = "Desktop".into();
                self.new_profile();
            }
            return;
        };
        let settings = profile.devices.entry(device.id.clone()).or_default();
        let mut changed = false;
        ui.horizontal(|ui| {
            if ui.button("Use current controls in draft").clicked() {
                for c in &controls {
                    if c.writable()
                        && let Some(value) = c.current
                    {
                        settings.camera.insert(c.id, value);
                    }
                }
                changed = true;
            }
            if ui.button("Use camera defaults in draft").clicked() {
                for c in &controls {
                    if c.writable() {
                        settings.camera.insert(c.id, c.default);
                    }
                }
                changed = true;
            }
        });
        ui.add_space(10.);
        ui.label(RichText::new("Values below are the last readings. Change an automatic setting, save and apply it, then read again to unlock its manual controls.").small().color(MUTED));
        ui.separator();
        for control in &controls {
            let mut value = settings
                .camera
                .get(&control.id)
                .copied()
                .or(control.current)
                .unwrap_or(control.default);
            let before = value;
            ui.push_id(control.id, |ui| {
                ui.horizontal(|ui| {
                    ui.add_sized([245., 34.], egui::Label::new(&control.name));
                    ui.add_enabled_ui(control.writable(), |ui| {
                        if control.kind == 2 {
                            let mut checked = value != 0;
                            if ui.checkbox(&mut checked, "Enabled").changed() {
                                value = i32::from(checked);
                            }
                        } else if matches!(control.kind, 3 | 9) {
                            egui::ComboBox::from_id_salt(("camera_control", control.id))
                                .selected_text(
                                    control
                                        .menu
                                        .get(&value)
                                        .cloned()
                                        .unwrap_or_else(|| "Choose value".into()),
                                )
                                .width(230.)
                                .show_ui(ui, |ui| {
                                    for (option, label) in &control.menu {
                                        ui.selectable_value(&mut value, *option, label);
                                    }
                                });
                        } else {
                            ui.add(
                                egui::Slider::new(&mut value, control.minimum..=control.maximum)
                                    .step_by(f64::from(control.step.max(1))),
                            );
                        }
                    });
                    if !control.writable() {
                        ui.label(
                            RichText::new(if control.flags & 0x10 != 0 {
                                "Automatic"
                            } else {
                                "Unavailable"
                            })
                            .small()
                            .color(MUTED),
                        );
                    }
                });
            });
            if value != before {
                settings.camera.insert(control.id, value);
                changed = true;
            }
        }
        let has_settings = !settings.camera.is_empty();
        if changed {
            self.editor.draft = Some(profile);
            self.editor.dirty = true;
        }
        ui.add_space(12.);
        ui.horizontal(|ui| {
            if ui
                .add_enabled(self.pending == 0, egui::Button::new("Save profile"))
                .clicked()
            {
                self.save();
            }
            if ui
                .add_enabled(
                    has_settings && !self.editor.dirty && self.pending == 0,
                    egui::Button::new("Apply to camera"),
                )
                .clicked()
                && let Some(profile) = &self.editor.draft
            {
                self.send(Request::ApplyDevice {
                    device_id: device.id.clone(),
                    profile_id: profile.id,
                });
            }
            if self.editor.dirty && ui.button("Discard edits").clicked() {
                self.editor.discard();
            }
        });
        ui.add_space(10.);
        ui.label(RichText::new("Camera preview, HDR and electronic stabilization still need separate implementation.").small().color(MUTED));
    }
}
