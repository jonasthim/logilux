use super::*;
use crate::camera::CameraControl;
fn group(c: &CameraControl) -> usize {
    let n = c.name.to_lowercase();
    if n.contains("exposure") || n == "gain" {
        1
    } else if n.contains("white") || n.contains("focus") || n.contains("temperature") {
        2
    } else if n.contains("zoom") || n.contains("power") || n.contains("pan") || n.contains("tilt") {
        3
    } else {
        0
    }
}
fn control(ui: &mut egui::Ui, c: &CameraControl, settings: &mut DeviceSettings) -> bool {
    let mut value = settings
        .camera
        .get(&c.id)
        .copied()
        .or(c.current)
        .unwrap_or(c.default);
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
        let s = profile.devices.entry(d.id.clone()).or_default();
        let mut changed = false;
        ui.horizontal_wrapped(|ui| {
            if ui.button("Use current values").clicked() {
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
                for c in &controls {
                    if c.writable() {
                        s.camera.insert(c.id, c.default);
                    }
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
                                changed |= control(ui, c, s);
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
                        changed |= control(ui, c, s);
                    }
                });
                ui.add_space(12.);
            }
        }
        ui.label(RichText::new("Automatic controls unlock after you turn the automatic mode off, save, apply and read again. Reading never captures video.").small().color(MUTED));
        if changed {
            self.editor.draft = Some(profile);
            self.editor.dirty = true;
        }
    }
}
