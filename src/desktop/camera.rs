use super::*;
use crate::camera::control::unreadable_mode_dependency;
use crate::camera::{
    BACKLIGHT_COMPENSATION, CameraControl, HDR_BACKLIGHT_NAME, HDR_SENSOR_MODE,
    IMAGE_STABILIZATION, SHOW_MODE, WIDE_DYNAMIC_RANGE,
};
const PROCESSING_GROUP: usize = 4;

fn group(c: &CameraControl) -> usize {
    if matches!(
        c.id,
        WIDE_DYNAMIC_RANGE | IMAGE_STABILIZATION | HDR_SENSOR_MODE
    ) || (c.id == BACKLIGHT_COMPENSATION && c.kind == 2 && c.name == HDR_BACKLIGHT_NAME)
    {
        return PROCESSING_GROUP;
    }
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
        || c.id == SHOW_MODE
    {
        3
    } else {
        0
    }
}
pub(super) fn display_value(
    c: &CameraControl,
    settings: &DeviceSettings,
    edited: bool,
) -> Option<i32> {
    let current = c.current?;
    Some(if edited {
        settings.camera.get(&c.id).copied().unwrap_or(current)
    } else {
        current
    })
}

fn read_count(controls: &[CameraControl]) -> String {
    let read = controls.iter().filter(|c| c.current.is_some()).count();
    if read == controls.len() {
        format!("{read} controls read")
    } else {
        format!("{read} of {} current values read", controls.len())
    }
}

fn default_edits(controls: &[CameraControl]) -> Vec<(u32, i32)> {
    let mut edits: Vec<_> = controls
        .iter()
        .filter(|c| {
            c.current.is_some()
                && c.validate_value(c.default).is_ok()
                && unreadable_mode_dependency(controls, c.id).is_none()
        })
        .map(|c| (c.id, c.default))
        .collect();
    edits.sort_by_key(|(id, _)| {
        (
            *id != SHOW_MODE,
            matches!(*id, 0x0098090c | 0x009a0901 | 0x009a090c),
        )
    });
    edits
}
fn control(
    ui: &mut egui::Ui,
    c: &CameraControl,
    settings: &mut DeviceSettings,
    edited: bool,
    blocked_dependency: Option<&str>,
    show_framing_readback: bool,
) -> bool {
    let mut value = display_value(c, settings, edited);
    let before = value;
    ui.push_id(c.id, |ui| {
        ui.spacing_mut().item_spacing.y = 4.;
        ui.horizontal_wrapped(|ui| {
            let label_width = (ui.available_width() * 0.38).clamp(130., 220.);
            let name = egui::WidgetText::from(c.name.as_str()).into_galley(
                ui,
                Some(egui::TextWrapMode::Wrap),
                label_width,
                egui::FontSelection::Default,
            );
            ui.add_sized([label_width, 32.], egui::Label::new(name));
            let Some(value) = value.as_mut() else {
                ui.label(RichText::new("Value unreadable").small().color(FAINT));
                return;
            };
            ui.add_enabled_ui(c.writable() && blocked_dependency.is_none(), |ui| {
                if c.kind == 2 {
                    let mut checked = *value != 0;
                    if widgets::state_toggle(ui, &mut checked, &c.name).changed() {
                        *value = i32::from(checked);
                    }
                } else if matches!(c.kind, 3 | 9) {
                    egui::ComboBox::from_id_salt("value")
                        .width(ui.available_width().min(250.))
                        .selected_text(
                            c.menu
                                .get(value)
                                .map(String::as_str)
                                .unwrap_or("Choose value"),
                        )
                        .show_ui(ui, |ui| {
                            for (option, label) in &c.menu {
                                ui.selectable_value(value, *option, label);
                            }
                        });
                } else {
                    ui.spacing_mut().slider_width = (ui.available_width() - 90.).clamp(70., 220.);
                    widgets::value_slider_step(
                        ui,
                        value,
                        c.minimum..=c.maximum,
                        "",
                        false,
                        Some(f64::from(c.step.max(1))),
                    );
                }
            });
        });
        if let Some(dependency) = blocked_dependency {
            ui.label(
                RichText::new(format!("Read {dependency} first"))
                    .small()
                    .color(FAINT),
            );
        } else if before.is_some() && !c.writable() {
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
        if show_framing_readback
            && edited
            && let Some(current) = c.current
            && before != Some(current)
        {
            let observed = match c.kind {
                2 => if current == 0 { "Off" } else { "On" }.to_owned(),
                3 | 9 => c
                    .menu
                    .get(&current)
                    .cloned()
                    .unwrap_or_else(|| current.to_string()),
                _ => current.to_string(),
            };
            ui.label(
                RichText::new(format!("Camera currently {observed}"))
                    .small()
                    .color(MUTED),
            );
        }
        ui.separator();
    });
    if let Some(value) = value
        && Some(value) != before
    {
        settings.camera.insert(c.id, value);
        true
    } else {
        false
    }
}
impl App {
    pub(super) fn camera_controls(&mut self, ui: &mut egui::Ui, d: &crate::devices::Device) {
        let compact = ui.available_width() < 850.;
        ui.horizontal_wrapped(|ui| {
            ui.heading("Image");
            let read_action = if self.readings.cameras.contains_key(&d.id) {
                "Refresh controls"
            } else {
                "Retry camera read"
            };
            if ui
                .add_enabled(self.can_refresh_device(), egui::Button::new(read_action))
                .clicked()
            {
                self.read_device(d);
            }
            if compact && let Some(controls) = self.readings.cameras.get(&d.id) {
                ui.label(RichText::new(read_count(controls)).small().color(MUTED));
            }
        });
        let eligible = self.camera_preview_device(ui.ctx()).as_deref() == Some(&d.id);
        let previous_appearance = self
            .preferences
            .camera_preview
            .get(&d.id)
            .copied()
            .unwrap_or_default();
        let mut appearance = previous_appearance;
        ui.add_space(12.);
        if !compact {
            let controls_height = ui.available_height();
            ui.columns(2, |columns| {
                self.preview
                    .show(&mut columns[0], d, eligible, false, &mut appearance);
                egui::ScrollArea::vertical()
                    .id_salt(("camera-controls", &d.id))
                    .max_height(controls_height)
                    .auto_shrink([false, false])
                    .show(&mut columns[1], |ui| self.camera_hardware_controls(ui, d));
            });
        } else {
            self.preview.show(ui, d, eligible, true, &mut appearance);
            ui.add_space(12.);
            egui::ScrollArea::vertical()
                .id_salt(("camera-controls", &d.id))
                .max_height(ui.available_height().max(1.))
                .auto_shrink([false, false])
                .show(ui, |ui| self.camera_hardware_controls(ui, d));
        }
        if appearance != previous_appearance {
            if appearance == Default::default() {
                self.preferences.camera_preview.remove(&d.id);
            } else {
                self.preferences
                    .camera_preview
                    .insert(d.id.clone(), appearance);
            }
            if let Err(error) = self.preferences.save(&self.state_dir) {
                self.notice = Some((
                    format!("Could not save interface preference: {error}"),
                    true,
                ));
            }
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
                if let Some(error) = self.readings.error_detail(&d.id) {
                    ui.colored_label(DANGER, error);
                } else {
                    ui.label("The camera’s hardware controls are read automatically.");
                }
                if self.readings.last_read(&d.id).is_some() {
                    ui.label(
                        RichText::new(format!(
                            "Last successful read: {}",
                            self.readings.time_label(&d.id)
                        ))
                        .small()
                        .color(MUTED),
                    );
                }
                if widgets::action(ui, self.can_refresh_device(), "Retry camera read").clicked() {
                    self.read_device(d);
                }
            });
            return;
        };
        let any_read = controls.iter().any(|c| c.current.is_some());
        if let Some(error) = self.camera_live.error.as_ref() {
            ui.colored_label(DANGER, error);
        } else if self.camera_live.has_history() {
            ui.label(
                RichText::new("Previewing changes · Save keeps them; Discard restores the camera.")
                    .color(ACCENT),
            );
        } else if any_read {
            ui.label(
                RichText::new("Changes preview immediately. Save keeps them in your profile.")
                    .small()
                    .color(MUTED),
            );
        }
        if controls.iter().any(|c| c.current.is_none()) {
            ui.label(
                RichText::new("Use Refresh controls to retry unreadable values.")
                    .small()
                    .color(MUTED),
            );
        }
        ui.label(
            RichText::new(format!(
                "{} at {}. Ranges come from the camera itself.",
                read_count(&controls),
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
        let current_values_available = controls.iter().any(|c| c.current.is_some() && c.writable());
        let observe_framing = crate::camera::control::show_mode_present(&controls)
            && !self.camera_live.busy()
            && ui.ctx().dragged_id().is_none();
        let defaults = default_edits(&controls);
        ui.add_enabled_ui(editable, |ui| {
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add_enabled(
                        current_values_available && !self.camera_live.busy(),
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
                if ui
                    .add_enabled(!defaults.is_empty(), egui::Button::new("Use defaults"))
                    .clicked()
                {
                    for (id, value) in defaults {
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
                "IMAGE PROCESSING",
            ];
            let wide = ui.available_width() > 760.;
            let mut show_group = |ui: &mut egui::Ui, index| {
                let mut matching = controls.iter().filter(|c| group(c) == index).peekable();
                if matching.peek().is_none() {
                    return;
                }
                card().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(label(names[index]));
                    for c in matching {
                        if control(
                            ui,
                            c,
                            s,
                            context
                                .as_ref()
                                .is_some_and(|ctx| self.camera_live.touched(ctx, c.id)),
                            unreadable_mode_dependency(&controls, c.id)
                                .map(|dependent| dependent.name.as_str()),
                            observe_framing
                                && (c.id == SHOW_MODE
                                    || crate::camera::control::camera_dependency(c.id, true)
                                        == Some(SHOW_MODE)),
                        ) {
                            changed = true;
                            edits.push((c.id, s.camera[&c.id]));
                        }
                    }
                });
                ui.add_space(12.);
            };
            if wide {
                ui.columns(2, |columns| {
                    for index in [0, 3, PROCESSING_GROUP] {
                        show_group(&mut columns[0], index);
                    }
                    for index in [1, 2] {
                        show_group(&mut columns[1], index);
                    }
                });
            } else {
                for index in 0..names.len() {
                    show_group(ui, index);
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
        assert_eq!(display_value(&c(1, 40), &settings, false), Some(40));
        assert_eq!(display_value(&c(1, 40), &settings, true), Some(90));
        let mut unreadable = c(1, 40);
        unreadable.current = None;
        assert_eq!(display_value(&unreadable, &settings, false), None);
        assert_eq!(display_value(&unreadable, &settings, true), None);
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
        let mut unreadable = c(5, 65);
        unreadable.current = None;
        let edits = default_edits(&[
            c(auto, 1),
            c(manual, 10),
            blocked,
            unknown_default,
            unreadable,
        ]);
        assert_eq!(edits, vec![(manual, 30), (auto, 30)]);
    }

    #[test]
    fn defaults_skip_automatic_modes_with_unreadable_manual_baselines() {
        let auto = 0x009a0901;
        let mut manual = c(0x009a0902, 10);
        manual.current = None;
        let unrelated = c(1, 25);
        assert_eq!(
            default_edits(&[c(auto, 1), manual.clone(), unrelated.clone()]),
            vec![(unrelated.id, unrelated.default)]
        );
        manual.flags = 0x10;
        assert_eq!(
            default_edits(&[c(auto, 1), manual, unrelated]),
            vec![(1, 30), (auto, 30)]
        );
    }
}
