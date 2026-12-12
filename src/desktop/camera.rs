use super::*;
use crate::camera::CameraControl;
fn group(c: &CameraControl) -> usize {
    let n = c.name.to_lowercase();
    if n.contains("exposure") || n == "gain" {
        1
    } else if n.contains("white") || n.contains("focus") || n.contains("temperature") {
        2
    } else if n.contains("zoom")
        || n.contains("power")
        || n.contains("pan")
        || n.contains("tilt")
        || n == "field of view"
    {
        3
    } else {
        0
    }
}
pub(super) fn display_value(c: &CameraControl, settings: &DeviceSettings, edited: bool) -> i32 {
    if edited {
        settings.camera.get(&c.id).copied().or(c.current)
    } else {
        c.current.or_else(|| settings.camera.get(&c.id).copied())
    }
    .unwrap_or(c.default)
}
fn default_edits(controls: &[CameraControl]) -> Vec<(u32, i32)> {
    let mut edits: Vec<_> = controls
        .iter()
        .filter(|c| c.validate_value(c.default).is_ok())
        .map(|c| (c.id, c.default))
        .collect();
    edits.sort_by_key(|(id, _)| matches!(*id, 0x0098090c | 0x009a0901 | 0x009a090c));
    edits
}
fn control(
    ui: &mut egui::Ui,
    c: &CameraControl,
    settings: &mut DeviceSettings,
    edited: bool,
) -> bool {
    let mut value = display_value(c, settings, edited);
    let before = value;
    ui.push_id(c.id, |ui| {
        ui.spacing_mut().item_spacing.y = 4.;
        ui.horizontal_wrapped(|ui| {
            let label_width = (ui.available_width() * 0.38).clamp(130., 220.);
            ui.add_sized([label_width, 32.], egui::Label::new(&c.name).truncate());
            ui.add_enabled_ui(c.writable(), |ui| {
                if c.kind == 2 {
                    let mut checked = value != 0;
                    if widgets::toggle(ui, &mut checked, "Enabled").changed() {
                        value = i32::from(checked);
                    }
                } else if matches!(c.kind, 3 | 9) {
                    egui::ComboBox::from_id_salt("value")
                        .width(ui.available_width().min(250.))
                        .selected_text(
                            c.menu
                                .get(&value)
                                .map(String::as_str)
                                .unwrap_or("Choose value"),
                        )
                        .show_ui(ui, |ui| {
                            for (option, label) in &c.menu {
                                ui.selectable_value(&mut value, *option, label);
                            }
                        });
                } else {
                    ui.spacing_mut().slider_width = (ui.available_width() - 90.).clamp(70., 220.);
                    widgets::value_slider_step(
                        ui,
                        &mut value,
                        c.minimum..=c.maximum,
                        "",
                        false,
                        Some(f64::from(c.step.max(1))),
                    );
                }
            });
        });
        if !c.writable() {
            ui.label(
                RichText::new(if c.flags & 0x10 != 0 {
                    "Automatic"
                } else {
                    "Unavailable"
                })
                .small()
                .color(FAINT),
            );
        }
        ui.separator();
    });
    if value != before {
        settings.camera.insert(c.id, value);
        true
    } else {
        false
    }
}
impl App {
    pub(super) fn camera_controls(&mut self, ui: &mut egui::Ui, d: &crate::devices::Device) {
        ui.horizontal_wrapped(|ui| {
            ui.heading("Image");
            let read_action = if self.readings.cameras.contains_key(&d.id) {
                "Refresh controls"
            } else {
                "Retry camera read"
            };
            if ui
                .add_enabled(self.pending == 0, egui::Button::new(read_action))
                .clicked()
            {
                self.read_device(d);
            }
        });
        if ui.available_width() < 850.
            && let Some(controls) = self.readings.cameras.get(&d.id)
        {
            ui.label(
                RichText::new(format!("{} controls read", controls.len()))
                    .small()
                    .color(MUTED),
            );
        }
        let eligible = self.camera_preview_device(ui.ctx()).as_deref() == Some(&d.id);
        ui.add_space(12.);
        if ui.available_width() >= 850. {
            let controls_height = ui.available_height();
            ui.columns(2, |columns| {
                self.preview.show(&mut columns[0], d, eligible, false);
                egui::ScrollArea::vertical()
                    .id_salt(("camera-controls", &d.id))
                    .max_height(controls_height)
                    .auto_shrink([false, false])
                    .show(&mut columns[1], |ui| self.camera_hardware_controls(ui, d));
            });
        } else {
            self.preview.show(ui, d, eligible, true);
            ui.add_space(12.);
            egui::ScrollArea::vertical()
                .id_salt(("camera-controls", &d.id))
                .max_height(ui.available_height().max(1.))
                .auto_shrink([false, false])
                .show(ui, |ui| self.camera_hardware_controls(ui, d));
        }
    }
    fn camera_hardware_controls(&mut self, ui: &mut egui::Ui, d: &crate::devices::Device) {
        ui.horizontal(|ui| {
            widgets::badge(
                ui,
                presentation::feature_support(
                    d,
                    presentation::Feature::Image,
                    &self.readings,
                    &self.editor.snapshot,
                ),
            );
        });
        let Some(controls) = self.readings.cameras.get(&d.id).cloned() else {
            ui.add_space(24.);
            card().show(ui, |ui| {
                ui.set_min_height(90.);
                ui.label(title(
                    if self
                        .readings
                        .status(&d.id)
                        .is_some_and(|s| s.starts_with("Reading"))
                    {
                        "Reading camera controls…"
                    } else {
                        "Camera controls unavailable"
                    },
                    18.,
                ));
                ui.label(
                    "Controls are read automatically. Use Retry camera read above to try again.",
                );
                if widgets::action(ui, self.pending == 0, "Retry camera read").clicked() {
                    self.read_device(d);
                }
            });
            return;
        };
        if let Some(error) = self.camera_live.error.as_ref() {
            ui.colored_label(DANGER, error);
        } else if self.camera_live.has_history() {
            ui.label(
                RichText::new("Previewing changes · Save keeps them; Discard restores the camera.")
                    .color(ACCENT),
            );
        } else {
            ui.label(
                RichText::new("Changes preview immediately. Save keeps them in your profile.")
                    .small()
                    .color(MUTED),
            );
        }
        ui.label(
            RichText::new(format!(
                "{} controls read at {}. Ranges come from the camera itself.",
                controls.len(),
                self.readings.time_label(&d.id)
            ))
            .color(MUTED),
        );
        if controls.is_empty() {
            card().show(ui, |ui| {
                ui.label(title("Camera returned no controls", 18.));
                ui.label("No editable hardware controls were reported. Saved profile settings are kept. Use Refresh controls to try again.");
            });
            return;
        }
        let Some(mut profile) = self.editor.draft.clone() else {
            ui.label("Create a profile to edit camera preferences.");
            return;
        };
        let context = self.camera_context(&d.id);
        let edit_ready = self.camera_edit_ready(&d.id);
        let editable = edit_ready
            && context
                .as_ref()
                .is_some_and(|c| self.camera_live.editable(c));
        if !edit_ready {
            ui.label("Waiting for linked camera settings to release…");
        }
        let s = profile.devices.entry(d.id.clone()).or_default();
        let mut changed = false;
        let mut edits = Vec::new();
        ui.add_enabled_ui(editable, |ui| {
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add_enabled(
                        !self.camera_live.busy(),
                        egui::Button::new("Use current values"),
                    )
                    .clicked()
                {
                    for c in &controls {
                        if c.writable()
                            && let Some(v) = c.current
                        {
                            s.camera.insert(c.id, v);
                        }
                    }
                    changed = true;
                }
                if ui.button("Use defaults").clicked() {
                    for (id, value) in default_edits(&controls) {
                        s.camera.insert(id, value);
                        edits.push((id, value));
                    }
                    changed = true;
                }
            });
            ui.add_space(8.);
            let names = [
                "IMAGE",
                "EXPOSURE",
                "WHITE BALANCE AND FOCUS",
                "FRAMING AND POWER",
            ];
            let wide = ui.available_width() > 760.;
            if wide {
                ui.columns(2, |cols| {
                    for (column, groups) in [[0, 3], [1, 2]].iter().enumerate() {
                        for g in groups {
                            card().show(&mut cols[column], |ui| {
                                ui.set_width(ui.available_width());
                                ui.label(label(names[*g]));
                                for c in controls.iter().filter(|c| group(c) == *g) {
                                    if control(
                                        ui,
                                        c,
                                        s,
                                        context
                                            .as_ref()
                                            .is_some_and(|ctx| self.camera_live.touched(ctx, c.id)),
                                    ) {
                                        changed = true;
                                        edits.push((c.id, s.camera[&c.id]));
                                    }
                                }
                            });
                            cols[column].add_space(12.);
                        }
                    }
                });
            } else {
                for (g, name) in names.iter().enumerate() {
                    card().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(label(*name));
                        for c in controls.iter().filter(|c| group(c) == g) {
                            if control(
                                ui,
                                c,
                                s,
                                context
                                    .as_ref()
                                    .is_some_and(|ctx| self.camera_live.touched(ctx, c.id)),
                            ) {
                                changed = true;
                                edits.push((c.id, s.camera[&c.id]));
                            }
                        }
                    });
                    ui.add_space(12.);
                }
            }
        });
        ui.label(RichText::new("Turn an automatic mode off to unlock its manual controls after camera readback. Reading controls never captures video.").small().color(MUTED));
        if changed {
            self.editor.draft = Some(profile);
            self.editor.dirty = true;
            let now = std::time::Instant::now();
            for (id, value) in edits {
                self.queue_camera_change(&d.id, id, value, now);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn c(id: u32, value: i32) -> CameraControl {
        CameraControl {
            id,
            name: "Generated control".into(),
            kind: 1,
            minimum: 0,
            maximum: 255,
            step: 1,
            default: 30,
            current: Some(value),
            flags: 0,
            menu: Default::default(),
        }
    }
    #[test]
    fn unchanged_rows_show_hardware_while_newer_gestures_keep_their_draft() {
        let mut settings = DeviceSettings::default();
        settings.camera.insert(1, 90);
        assert_eq!(display_value(&c(1, 40), &settings, false), 40);
        assert_eq!(display_value(&c(1, 40), &settings, true), 90);
    }
    #[test]
    fn defaults_send_manual_values_before_modes_and_skip_unwritable_controls() {
        let auto = 0x009a0901;
        let manual = 0x009a0902;
        let mut blocked = c(3, 10);
        blocked.flags = 0x10;
        let mut unknown_default = c(4, 78);
        unknown_default.kind = 3;
        unknown_default.minimum = 65;
        unknown_default.maximum = 90;
        unknown_default.default = -1;
        unknown_default.menu.insert(78, "78°".into());
        let edits = default_edits(&[c(auto, 1), c(manual, 10), blocked, unknown_default]);
        assert_eq!(edits, vec![(manual, 30), (auto, 30)]);
    }
}
