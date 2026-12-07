use super::*;
use egui::{Color32, Pos2, Rect, Sense, Shape, Stroke, Vec2};
impl App {
    pub(super) fn home(&mut self, ui: &mut egui::Ui) {
        ui.heading("Your gear");
        ui.label(RichText::new("Select a device to configure its profile.").color(MUTED));
        ui.add_space(20.);
        let devices = self.editor.snapshot.devices.clone();
        if devices.is_empty() {
            egui::Frame::new().fill(PANEL).inner_margin(28).corner_radius(10).show(ui,|ui|{ui.heading(if self.connected{"Connect your Logitech gear"}else{"Connecting to your devices"});ui.label("Plug in a USB device or LIGHTSPEED receiver, then refresh. A detected receiver does not necessarily mean its wireless device is powered on.");});
            return;
        }
        let width = ((ui.available_width() - 18.) / 2.).max(280.);
        ui.horizontal_wrapped(|ui| {
            for device in devices {
                egui::Frame::new()
                    .fill(PANEL)
                    .inner_margin(22)
                    .corner_radius(10)
                    .stroke(Stroke::new(1., LINE))
                    .show(ui, |ui| {
                        ui.set_width(width - 44.);
                        ui.vertical(|ui| {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(&device.name).size(20.).strong());
                                if let Some(b) = device.battery {
                                    ui.colored_label(ACCENT, format!("{b}%"));
                                }
                            });
                            illustration(ui, &device.kind, ACCENT, Vec2::new(width - 44., 170.));
                            ui.add_sized(
                                [width - 44., 42.],
                                egui::Label::new(
                                    RichText::new(&device.status).small().color(MUTED),
                                )
                                .wrap(),
                            );
                            ui.add_space(10.);
                            if ui
                                .add_sized([width - 44., 36.], egui::Button::new("Configure"))
                                .clicked()
                            {
                                self.editor.selected_device = Some(device.id.clone());
                                self.page = Page::Device;
                                self.tab = match device.kind.as_str() {
                                    "HEADSET" | "SPEAKER" | "MICROPHONE" => DeviceTab::Acoustics,
                                    "MOUSE" => DeviceTab::Sensitivity,
                                    _ => DeviceTab::Overview,
                                };
                            }
                        });
                    });
            }
        });
        ui.add_space(22.);
        if self.editor.snapshot.profiles.is_empty() {
            ui.horizontal(|ui| {
                ui.label("Start with a profile to save your settings.");
                if ui.button("Create Desktop profile").clicked() {
                    self.new_profile = "Desktop".into();
                    self.new_profile();
                }
            });
        } else {
            let name = self
                .editor
                .draft
                .as_ref()
                .map(|p| p.name.as_str())
                .unwrap_or("None");
            ui.label(RichText::new(format!("Editing profile: {name}")).color(MUTED));
        }
    }
    pub(super) fn device(&mut self, ui: &mut egui::Ui) {
        if ui.button("‹ All devices").clicked() {
            self.page = Page::Devices;
        }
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
        ui.add_space(6.);
        ui.heading(&device.name);
        ui.label(RichText::new(&device.status).color(MUTED));
        ui.add_space(12.);
        ui.horizontal(|ui| {
            let tabs = match device.kind.as_str() {
                "HEADSET" | "SPEAKER" | "MICROPHONE" => vec![
                    (DeviceTab::Acoustics, "Acoustics"),
                    (DeviceTab::Overview, "Device"),
                ],
                "MOUSE" => vec![
                    (DeviceTab::Sensitivity, "Sensitivity"),
                    (DeviceTab::Assignments, "Assignments"),
                    (DeviceTab::Lighting, "LIGHTSYNC"),
                    (DeviceTab::Overview, "Device"),
                ],
                "KEYBOARD" => vec![
                    (DeviceTab::Assignments, "Assignments"),
                    (DeviceTab::Lighting, "LIGHTSYNC"),
                    (DeviceTab::Overview, "Device"),
                ],
                _ => vec![(DeviceTab::Overview, "Device")],
            };
            for (tab, label) in tabs {
                if ui.selectable_label(self.tab == tab, label).clicked() {
                    self.tab = tab;
                }
            }
        });
        ui.separator();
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
            DeviceTab::Acoustics => {
                ui.horizontal(|ui|{illustration(ui,&device.kind,ACCENT,Vec2::new(250.,220.));ui.vertical(|ui|{ui.heading("Headset controls");ui.label(RichText::new("Changes are saved to your profile before applying them to the headset.").color(MUTED));ui.add_space(8.);ui.add_enabled_ui(device.usb_id=="046d:0af7",|ui|{changed|=ui.add(egui::Slider::new(&mut settings.headset.sidetone,0..=100).text("Sidetone").suffix("%" )).changed();changed|=ui.add(egui::Slider::new(&mut settings.headset.sleep_minutes,0..=60).text("Auto-sleep").suffix(" min")).changed();});if device.usb_id!="046d:0af7"{ui.label(RichText::new("Hardware controls for this model are not connected yet.").color(MUTED));}
if ui.add_enabled(self.pending==0&&device.usb_id=="046d:0af7",egui::Button::new("Read live settings")).clicked(){self.send(Request::ProbeDevice{device_id:device.id.clone()});}
     if let Some((id,state))=&self.live_headset&& id==&device.id{ui.label(format!("Battery {}%{}",state.battery,if state.charging{" · charging"}else{""}));if let Some(v)=state.sidetone{ui.label(format!("Live sidetone {v}%"));}
if let Some(v)=state.sleep_minutes{ui.label(format!("Live auto-sleep {v} min"));}
if ui.button("Use live sidetone and sleep in draft").clicked(){if let Some(v)=state.sidetone{settings.headset.sidetone=v;}
if let Some(v)=state.sleep_minutes{settings.headset.sleep_minutes=v.min(60);}changed=true;}}
    });});
                ui.separator();
                if device.usb_id == "046d:0af7" {
                    ui.label(RichText::new("Onboard equalizer").size(20.).strong());
                    ui.label(RichText::new("Five-band hardware EQ. Apply writes the active settings and checks parameter readback; it does not save to headset flash.").small().color(MUTED));
                    let live = self
                        .live_headset
                        .as_ref()
                        .filter(|(id, _)| id == &device.id)
                        .and_then(|(_, state)| state.onboard_eq.as_ref());
                    if let Some(bands) = live {
                        let mut enabled = settings.onboard_eq.is_some();
                        if ui
                            .checkbox(
                                &mut enabled,
                                "Include onboard EQ when applying this profile",
                            )
                            .changed()
                        {
                            settings.onboard_eq =
                                enabled.then(|| std::array::from_fn(|i| bands[i].gain));
                            changed = true;
                        }
                        if let Some(gains) = &mut settings.onboard_eq {
                            ui.horizontal(|ui| {
                                for (i, band) in bands.iter().enumerate() {
                                    ui.vertical(|ui| {
                                        changed |= ui
                                            .add_sized(
                                                [68., 120.],
                                                egui::Slider::new(&mut gains[i], -12..=12)
                                                    .vertical()
                                                    .suffix(" dB"),
                                            )
                                            .changed();
                                        ui.label(format!("{} Hz", band.frequency));
                                    });
                                }
                            });
                            ui.horizontal(|ui| {
                                if ui.button("Use current gains").clicked() {
                                    *gains = std::array::from_fn(|i| bands[i].gain);
                                    changed = true;
                                }
                                if ui.button("Flat").clicked() {
                                    *gains = [0; 5];
                                    changed = true;
                                }
                            });
                        }
                        ui.label(
                            RichText::new(format!(
                                "Last reading: {:?} dB",
                                bands.each_ref().map(|b| b.gain)
                            ))
                            .small()
                            .color(MUTED),
                        );
                    } else {
                        ui.label("Read live settings to load this headset's EQ bands.");
                        if let Some(gains) = settings.onboard_eq {
                            ui.label(format!("Saved gains: {gains:?} dB"));
                        }
                    }
                }
                ui.collapsing("Software equalizer preferences", |ui| {
                    ui.label(
                        RichText::new(
                            "This curve is saved locally. Live audio routing is not connected yet.",
                        )
                        .small()
                        .color(MUTED),
                    );
                    ui.horizontal(|ui| {
                        for (i, frequency) in crate::dsp::FREQUENCIES.iter().enumerate() {
                            ui.vertical(|ui| {
                                changed |= ui
                                    .add_sized(
                                        [58., 100.],
                                        egui::Slider::new(&mut settings.eq[i], -12.0..=12.0)
                                            .vertical()
                                            .suffix(" dB"),
                                    )
                                    .changed();
                                ui.label(if *frequency >= 1000. {
                                    format!("{}k", frequency / 1000.)
                                } else {
                                    format!("{frequency:.0}")
                                });
                            });
                        }
                    });
                    if ui.button("Reset software curve").clicked() {
                        settings.eq = [0.; 10];
                        changed = true;
                    }
                });
                ui.add_space(10.);
                ui.collapsing("Microphone processing", |ui| {
                    self.voice_controls(
                        ui,
                        &device.id,
                        profile.id,
                        &mut settings.voice,
                        &mut changed,
                    );
                });
                ui.collapsing("Spatial audio", |ui| {
                    ui.label("DTS spatial playback is not implemented yet. The vendor playback processor is being reconstructed separately from microphone effects.");
                });
            }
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
        ui.add_space(14.);
        ui.separator();
        ui.horizontal(|ui| {
            ui.label(format!(
                "Profile: {}",
                self.editor
                    .draft
                    .as_ref()
                    .map(|p| p.name.as_str())
                    .unwrap_or("")
            ));
            if ui
                .add_enabled(self.pending == 0, egui::Button::new("Save profile"))
                .clicked()
            {
                self.save();
            }
            if ui
                .add_enabled(
                    !self.editor.dirty && self.pending == 0,
                    egui::Button::new("Apply to device"),
                )
                .clicked()
                && let Some(p) = &self.editor.draft
            {
                self.send(Request::ApplyDevice {
                    device_id: device.id.clone(),
                    profile_id: p.id,
                });
            }
            if self.editor.dirty && ui.button("Discard").clicked() {
                self.editor.discard();
            }
        });
    }
}
pub(super) fn illustration(ui: &mut egui::Ui, kind: &str, color: Color32, size: Vec2) {
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let p = ui.painter_at(rect);
    let center = rect.center();
    let body = Color32::from_rgb(55, 69, 85);
    let edge = Color32::from_rgb(108, 129, 148);
    let line = Stroke::new(3., edge);
    match kind {
        "HEADSET" | "MICROPHONE" | "EARBUDS" => {
            let points: Vec<Pos2> = (0..=40)
                .map(|i| {
                    let a = std::f32::consts::PI + i as f32 / 40. * std::f32::consts::PI;
                    center + egui::vec2(a.cos() * 66., a.sin() * 67. - 8.)
                })
                .collect();
            p.add(Shape::line(points, Stroke::new(13., body)));
            for direction in [-1., 1.] {
                let ear = Rect::from_center_size(
                    center + egui::vec2(direction * 65., 22.),
                    egui::vec2(33., 71.),
                );
                p.rect_filled(ear, 12, body);
                p.rect_stroke(ear, 12, line, egui::StrokeKind::Inside);
                p.line_segment(
                    [
                        ear.left_top() + egui::vec2(7., 10.),
                        ear.left_bottom() + egui::vec2(7., -10.),
                    ],
                    Stroke::new(2., color),
                );
            }
            p.line_segment(
                [
                    center + egui::vec2(-68., 42.),
                    center + egui::vec2(-28., 67.),
                ],
                Stroke::new(5., edge),
            );
            p.circle_filled(center + egui::vec2(-25., 68.), 5., body);
        }
        "MOUSE" => {
            let points: Vec<Pos2> = (0..=48)
                .map(|i| {
                    let a = i as f32 / 48. * std::f32::consts::TAU;
                    center + egui::vec2(a.cos() * 44., a.sin() * 70.)
                })
                .collect();
            p.add(Shape::convex_polygon(points, body, line));
            p.line_segment(
                [center + egui::vec2(0., -65.), center + egui::vec2(0., -10.)],
                Stroke::new(2., edge),
            );
            p.rect_filled(
                Rect::from_center_size(center + egui::vec2(0., -38.), egui::vec2(10., 23.)),
                4,
                color,
            );
            p.line_segment(
                [
                    center + egui::vec2(-33., 40.),
                    center + egui::vec2(33., 40.),
                ],
                Stroke::new(2., color),
            );
        }
        "KEYBOARD" => {
            let base = Rect::from_center_size(center, egui::vec2(230., 91.));
            p.rect_filled(base, 8, body);
            p.rect_stroke(base, 8, line, egui::StrokeKind::Inside);
            for row in 0..4 {
                for col in 0..12 {
                    let top = base.min + egui::vec2(9. + col as f32 * 17.7, 9. + row as f32 * 18.);
                    p.rect_filled(
                        Rect::from_min_size(top, egui::vec2(13., 13.)),
                        2,
                        if row == 0 {
                            color
                        } else {
                            Color32::from_rgb(85, 101, 119)
                        },
                    );
                }
            }
        }
        "CAMERA" => {
            let base = Rect::from_center_size(center, egui::vec2(115., 87.));
            p.rect_filled(base, 14, body);
            p.rect_stroke(base, 14, line, egui::StrokeKind::Inside);
            p.circle_filled(center, 31., BASE);
            p.circle_stroke(center, 25., Stroke::new(3., edge));
            p.circle_filled(center, 13., Color32::from_rgb(36, 68, 85));
            p.circle_filled(center + egui::vec2(-5., -6.), 5., color);
            p.rect_filled(
                Rect::from_center_size(center + egui::vec2(0., 57.), egui::vec2(65., 13.)),
                5,
                body,
            );
        }
        _ => {
            p.circle_stroke(center, 58., Stroke::new(12., body));
            p.circle_stroke(center, 38., Stroke::new(3., color));
        }
    }
}
