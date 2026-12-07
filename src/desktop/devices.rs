use super::*;
use egui::{Color32, Sense, Vec2};
impl App {
    pub(super) fn home(&mut self, ui: &mut egui::Ui) {
        ui.add_space(18.);
        ui.vertical_centered(|ui| {
            ui.label(title("Your gear", 34.));
            ui.label(RichText::new("Select a device to make it yours.").color(MUTED));
        });
        ui.add_space(28.);
        let mut devices = self.editor.snapshot.devices.clone();
        devices.sort_by_key(|d| if d.kind == "HEADSET" { 0 } else { 1 });
        if devices.is_empty() {
            ui.vertical_centered(|ui| {
                ui.add_space(90.);
                ui.heading(if self.connected {
                    "Connect your Logitech gear"
                } else {
                    "Connecting to your devices"
                });
                ui.label("Plug in a USB device or LIGHTSPEED receiver, then refresh.");
            });
            return;
        }
        let width = ((ui.available_width() - 30.) / 2.).max(300.);
        let single = devices.len() == 1;
        ui.horizontal_wrapped(|ui| {
            if single {
                ui.add_space(((ui.available_width() - width) * 0.5).max(0.));
            }
            for device in devices {
                ui.allocate_ui_with_layout(
                    Vec2::new(width, 415.),
                    egui::Layout::top_down(egui::Align::Center),
                    |ui| {
                        let art = super::artwork::draw(ui, &device.kind, Vec2::new(width, 285.));
                        ui.label(title(&device.name, 22.));
                        let status = if device.kind == "HEADSET" {
                            "Receiver detected"
                        } else {
                            "Connected"
                        };
                        ui.label(RichText::new(status).small().color(MUTED));
                        ui.add_space(6.);
                        if ui
                            .add_sized([150., 34.], super::widgets::primary("Configure"))
                            .clicked()
                            || art.interact(Sense::click()).clicked()
                        {
                            self.editor.selected_device = Some(device.id.clone());
                            self.page = Page::Device;
                            self.tab = match device.kind.as_str() {
                                "HEADSET" | "SPEAKER" | "MICROPHONE" => DeviceTab::Acoustics,
                                "MOUSE" => DeviceTab::Sensitivity,
                                _ => DeviceTab::Overview,
                            };
                            if self.pending == 0 {
                                if device.usb_id == "046d:0af7" {
                                    self.send(Request::ProbeDevice {
                                        device_id: device.id.clone(),
                                    });
                                } else if device.kind == "CAMERA" {
                                    self.send(Request::CameraControls {
                                        device_id: device.id.clone(),
                                    });
                                }
                            }
                        }
                    },
                );
            }
        });
        ui.add_space(20.);
        ui.separator();
        ui.add_space(12.);
        ui.horizontal(|ui| {
            if self.editor.snapshot.profiles.is_empty() {
                ui.label("Start with a profile to save your settings.");
                if ui.button("Create Desktop profile").clicked() {
                    self.new_profile = "Desktop".into();
                    self.new_profile();
                }
            } else {
                ui.label(RichText::new("Profiles keep your settings together.").color(MUTED));
                if ui.button("Games & profiles").clicked() {
                    self.page = Page::Profiles;
                }
            }
        });
    }
    pub(super) fn device(&mut self, ui: &mut egui::Ui) {
        let Some(device) = self
            .editor
            .snapshot
            .devices
            .iter()
            .find(|d| Some(&d.id) == self.editor.selected_device.as_ref())
            .cloned()
        else {
            ui.heading("Device disconnected");
            ui.label("Reconnect it or choose another device. Saved profile settings are kept.");
            return;
        };
        if device.kind == "CAMERA" {
            self.camera_controls(ui, &device);
            return;
        }
        if self.tab == DeviceTab::Overview {
            ui.horizontal(|ui| {
                illustration(ui, &device.kind, ACCENT, Vec2::new(280., 240.));
                ui.vertical(|ui| {
                    ui.label(format!("USB {}", device.usb_id));
                    ui.label(format!("Model {}", device.model_id));
                    if let Some(path) = &device.hid_path {
                        ui.label(
                            RichText::new(path.display().to_string())
                                .small()
                                .color(MUTED),
                        );
                    }
                    if ui
                        .add_enabled(
                            device.usb_id == "046d:0af7" && self.pending == 0,
                            egui::Button::new("Read live settings"),
                        )
                        .clicked()
                    {
                        self.send(Request::ProbeDevice {
                            device_id: device.id.clone(),
                        });
                    }
                    ui.label(
                        RichText::new(
                            "Firmware updates and pairing are not enabled in this build.",
                        )
                        .small()
                        .color(MUTED),
                    );
                });
            });
            ui.collapsing("Device capability definitions", |ui| {
                for capability in &device.capabilities {
                    ui.label(capability);
                }
            });
            return;
        }
        let Some(mut profile) = self.editor.draft.clone() else {
            ui.add_space(20.);
            ui.heading("Create a profile first");
            ui.label("A profile keeps your device settings together.");
            if ui.button("Create Desktop profile").clicked() {
                self.new_profile = "Desktop".into();
                self.new_profile();
            }
            return;
        };
        let added = !profile.devices.contains_key(&device.id);
        let settings = profile.devices.entry(device.id.clone()).or_default();
        let mut changed = added;
        match self.tab {
            DeviceTab::Acoustics => self.headphone_controls(ui, &device, settings, &mut changed),
            DeviceTab::Microphone => self.voice_controls(
                ui,
                &device.id,
                profile.id,
                &mut settings.voice,
                &mut changed,
            ),
            DeviceTab::Sensitivity => {
                ui.heading("Sensitivity");
                ui.label(RichText::new("DPI stages and polling rate are profile preferences. Hardware writes for this model remain unverified.").color(MUTED));
                for (i, dpi) in settings.dpi.iter_mut().enumerate() {
                    ui.horizontal(|ui| {
                        if ui
                            .radio(settings.active_dpi == i, format!("Stage {}", i + 1))
                            .clicked()
                        {
                            settings.active_dpi = i;
                            changed = true;
                        }
                        changed |= ui
                            .add(
                                egui::DragValue::new(dpi)
                                    .range(50..=44000)
                                    .speed(50.)
                                    .suffix(" DPI"),
                            )
                            .changed();
                    });
                }
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(settings.dpi.len() < 5, egui::Button::new("Add stage"))
                        .clicked()
                    {
                        settings.dpi.push(3200);
                        changed = true;
                    }
                    if ui
                        .add_enabled(
                            settings.dpi.len() > 1,
                            egui::Button::new("Remove last stage"),
                        )
                        .clicked()
                    {
                        settings.dpi.pop();
                        settings.active_dpi = settings.active_dpi.min(settings.dpi.len() - 1);
                        changed = true;
                    }
                });
                egui::ComboBox::from_id_salt("report_rate")
                    .selected_text(format!("{} Hz", settings.report_rate))
                    .show_ui(ui, |ui| {
                        for rate in [125, 250, 500, 1000, 2000, 4000, 8000] {
                            changed |= ui
                                .selectable_value(
                                    &mut settings.report_rate,
                                    rate,
                                    format!("{rate} Hz"),
                                )
                                .changed();
                        }
                    });
            }
            DeviceTab::Lighting => {
                ui.heading("LIGHTSYNC profile");
                ui.label(RichText::new("Edit a lighting preference. Device effects are not being transmitted in this build.").color(MUTED));
                let before = settings.lighting.effect;
                egui::ComboBox::from_id_salt("lighting_effect")
                    .selected_text(format!("{:?}", settings.lighting.effect))
                    .show_ui(ui, |ui| {
                        for effect in [
                            LightingEffect::Off,
                            LightingEffect::Static,
                            LightingEffect::Breathing,
                            LightingEffect::Cycle,
                            LightingEffect::Wave,
                            LightingEffect::Reactive,
                            LightingEffect::Audio,
                            LightingEffect::Screen,
                        ] {
                            ui.selectable_value(
                                &mut settings.lighting.effect,
                                effect,
                                format!("{effect:?}"),
                            );
                        }
                    });
                changed |= before != settings.lighting.effect;
                changed |= ui
                    .color_edit_button_srgb(&mut settings.lighting.color)
                    .changed();
                changed |= ui
                    .add(
                        egui::Slider::new(&mut settings.lighting.brightness, 0..=100)
                            .text("Brightness")
                            .suffix("%"),
                    )
                    .changed();
                changed |= ui
                    .add(
                        egui::Slider::new(&mut settings.lighting.period_ms, 100..=10000)
                            .text("Period")
                            .suffix(" ms"),
                    )
                    .changed();
                illustration(
                    ui,
                    &device.kind,
                    Color32::from_rgb(
                        settings.lighting.color[0],
                        settings.lighting.color[1],
                        settings.lighting.color[2],
                    ),
                    Vec2::new(340., 220.),
                );
                ui.label(RichText::new("Color preview").small().color(MUTED));
            }
            DeviceTab::Assignments => {
                ui.heading("Assignments");
                ui.label("Saved bindings are part of this profile. Physical button diversion and G-SHIFT are not connected yet.");
                let bindings: Vec<_> = profile
                    .bindings
                    .iter()
                    .map(|(k, v)| (*k, v.clone()))
                    .collect();
                for (key, action) in bindings {
                    ui.horizontal(|ui| {
                        ui.label(format!("Key {key}: {action:?}"));
                        if ui.small_button("Remove").clicked() {
                            profile.bindings.remove(&key);
                            changed = true;
                        }
                    });
                }
                ui.horizontal(|ui| {
                    ui.label("Key");
                    ui.add(egui::DragValue::new(&mut self.key_code).range(1..=767));
                    if ui.button("Add Space assignment").clicked() {
                        profile.bindings.insert(self.key_code, Assignment::Key(57));
                        changed = true;
                    }
                });
            }
            DeviceTab::Overview => {}
        }
        if changed {
            self.editor.draft = Some(profile);
            self.editor.dirty = true;
        }
    }
    pub(super) fn device_footer(&mut self, ui: &mut egui::Ui) {
        if self.page != Page::Device {
            return;
        }
        let Some(device) = self
            .editor
            .snapshot
            .devices
            .iter()
            .find(|d| Some(&d.id) == self.editor.selected_device.as_ref())
            .cloned()
        else {
            return;
        };
        if self.tab == DeviceTab::Overview && device.kind != "CAMERA" {
            return;
        }
        let Some(profile) = self.editor.draft.clone() else {
            return;
        };
        let can_apply = profile
            .devices
            .get(&device.id)
            .is_some_and(|s| device.kind != "CAMERA" || !s.camera.is_empty());
        egui::Panel::bottom("device_actions")
            .exact_size(62.)
            .resizable(false)
            .frame(egui::Frame::new().fill(BASE).inner_margin(egui::Margin {
                left: 24,
                right: 28,
                top: 12,
                bottom: 12,
            }))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.add_sized(
                        [210., 34.],
                        egui::Label::new(
                            RichText::new(format!("Profile: {}", profile.name)).color(MUTED),
                        )
                        .truncate()
                        .halign(egui::Align::Min),
                    );
                    if ui
                        .add_enabled(
                            self.editor.dirty && self.pending == 0,
                            super::widgets::primary("Save profile"),
                        )
                        .clicked()
                    {
                        self.save();
                    }
                    if self.tab != DeviceTab::Microphone
                        && ui
                            .add_enabled(
                                can_apply && !self.editor.dirty && self.pending == 0,
                                egui::Button::new(if device.kind == "CAMERA" {
                                    "Apply to camera"
                                } else {
                                    "Apply to device"
                                }),
                            )
                            .clicked()
                    {
                        self.send(Request::ApplyDevice {
                            device_id: device.id,
                            profile_id: profile.id,
                        });
                    }
                    if ui
                        .add_enabled(self.editor.dirty, egui::Button::new("Discard"))
                        .clicked()
                    {
                        self.editor.discard();
                    }
                });
            });
    }
}
pub(super) fn illustration(ui: &mut egui::Ui, kind: &str, color: Color32, size: Vec2) {
    super::artwork::draw_tinted(ui, kind, size, Some(color));
}
