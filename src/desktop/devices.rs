use super::*;
use egui::{Color32, Sense, Vec2};
impl App {
    pub(super) fn home(&mut self, ui: &mut egui::Ui) {
        use presentation::{HomeView, Section};
        let devices = self.editor.snapshot.devices.clone();
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(title("Your gear", 24.));
                ui.label(RichText::new(format!("{} devices detected", devices.len())).color(MUTED));
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("↻  Refresh").clicked() {
                    self.send(Request::Snapshot);
                }
                let before = self.preferences.home_view;
                widgets::segmented(
                    ui,
                    &mut self.preferences.home_view,
                    &[(HomeView::Tile, "Tile"), (HomeView::List, "List")],
                );
                if before != self.preferences.home_view
                    && let Err(e) = self.preferences.save(&self.state_dir)
                {
                    self.notice = Some((format!("Could not save interface preference: {e}"), true));
                }
            });
        });
        ui.add_space(36.);
        if devices.is_empty() {
            ui.vertical_centered(|ui| {
                ui.add_space(36.);
                ui.label(title("Connect your gear", 28.));
                ui.label(
                    RichText::new("Plug in a USB device or wireless receiver, then refresh.")
                        .color(MUTED),
                );
                ui.add_space(20.);
                if ui.add(widgets::primary("Refresh devices")).clicked() {
                    self.send(Request::Snapshot);
                }
                ui.add_space(12.);
                ui.label(label(format!(
                    "{} models recognised in the catalogue",
                    self.catalogue_models.len()
                )));
            });
        } else if self.preferences.home_view == HomeView::List {
            for d in devices {
                egui::Frame::new()
                    .fill(PANEL)
                    .stroke(egui::Stroke::new(1., LINE))
                    .corner_radius(12)
                    .inner_margin(12)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            artwork::draw(ui, &d.kind, egui::vec2(80., 68.));
                            ui.vertical(|ui| {
                                ui.label(title(&d.name, 16.));
                                ui.label(label(&d.kind));
                                ui.label(RichText::new(&d.status).small().color(MUTED));
                            });
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui.button("Configure  ›").clicked() {
                                        self.open_device(d.id.clone(), Section::Overview);
                                    }
                                    widgets::badge(
                                        ui,
                                        presentation::device_support(
                                            &d,
                                            &self.readings,
                                            &self.editor.snapshot,
                                        ),
                                    );
                                },
                            );
                        });
                    });
                ui.add_space(10.);
            }
        } else {
            let available = ui.available_width();
            let width = if available >= 1080. {
                392.
            } else {
                ((available - 24.) / 2.).min(392.).max(250.)
            };
            for (row_index, row) in devices.chunks(2).enumerate() {
                ui.horizontal_top(|ui|{ui.spacing_mut().item_spacing.x=24.;
                    if devices.len()<=2&&available>=1080.{let used=row.len() as f32*width+216.+24.*row.len() as f32;ui.add_space(((available-used)/2.).max(0.));}
                    for d in row{ui.allocate_ui_with_layout(egui::vec2(width,476.),egui::Layout::top_down(egui::Align::Center),|ui|{
                        ui.spacing_mut().item_spacing=egui::vec2(10.,6.);
                        let stage=artwork::draw(ui,&d.kind,egui::vec2(width-24.,(width-24.)*0.86));if stage.interact(Sense::click()).clicked(){self.open_device(d.id.clone(),Section::Overview);}
                        ui.add_space(16.);ui.label(label(&d.kind));ui.add(egui::Label::new(title(&d.name,24.)).truncate());
                        let reading=if let Some(h)=self.readings.headsets.get(&d.id){format!("BATTERY {} % · RECEIVER",h.battery)}else if let Some(percent)=self.readings.hidpp.get(&d.id).and_then(|h|h.battery.as_ref()).and_then(|b|b.percent){format!("BATTERY {percent} %")}else if let Some(controls)=self.readings.cameras.get(&d.id){format!("USB · {} CONTROLS READ",controls.len())}else if d.hidpp.as_ref().is_some_and(|h|h.parent_id.is_some()){"LAST-OBSERVED RECEIVER UNIT".into()}else{"READ TO INSPECT".into()};
                        ui.label(mono(reading,10.5).color(MUTED));ui.add_space(12.);ui.horizontal(|ui|{widgets::badge(ui,presentation::device_support(d,&self.readings,&self.editor.snapshot));if ui.button("Configure  ›").clicked(){self.open_device(d.id.clone(),Section::Overview);}});
                    });}
                    if available>=1080.&&row_index==devices.len().div_ceil(2)-1{egui::Frame::new().stroke(egui::Stroke::new(1.,LINE_STRONG)).corner_radius(16).inner_margin(20).show(ui,|ui|{ui.set_width(174.);ui.set_min_height(276.);ui.vertical_centered(|ui|{ui.add_space(70.);ui.label(title("Connect a device",14.));ui.add_space(12.);ui.label(RichText::new("Plug in a USB device or wireless receiver, then refresh.").small().color(MUTED));ui.add_space(18.);if ui.link(RichText::new(format!("{} models recognised",self.catalogue_models.len())).color(ACCENT)).clicked(){self.page=Page::Catalogue;}});});}
                });
                ui.add_space(24.);
            }
        }
    }
    fn hidpp_device_status(&mut self, ui: &mut egui::Ui, device: &crate::devices::Device) {
        let live = self.editor.snapshot.hidpp_states.get(&device.id).cloned();
        ui.horizontal_wrapped(|ui| {
            if let Some(parent_id) = device.hidpp.as_ref().and_then(|a| a.parent_id.as_ref())
                && ui
                    .add_enabled(self.pending == 0, egui::Button::new("Rescan receiver"))
                    .clicked()
            {
                self.send(Request::ProbeDevice {
                    device_id: parent_id.clone(),
                });
            }
            if ui
                .add_enabled(self.pending == 0, egui::Button::new("Read live settings"))
                .clicked()
            {
                self.send(Request::ProbeDevice {
                    device_id: device.id.clone(),
                });
            }
            if let Some(state) = &live {
                if let Some(b) = &state.battery {
                    if let Some(percent) = b.percent {
                        ui.label(format!(
                            "Last battery: {percent}%{}",
                            if b.charging { " · charging" } else { "" }
                        ));
                    } else {
                        ui.label(format!(
                            "Battery level: {} (exact percentage unavailable)",
                            match b.level {
                                Some(1) => "Critical",
                                Some(2) => "Low",
                                Some(4) => "Good",
                                Some(8) => "Full",
                                _ => "Unknown",
                            }
                        ));
                    }
                }
                if let Some(rate) = &state.report_rate {
                    ui.label(format!("Last report rate: {} Hz", rate.current));
                }
                if state.onboard_mode.is_some() || state.lighting.is_some() {
                    ui.label(if state.onboard_mode == Some(1) {
                        "Onboard control"
                    } else if state.onboard_mode == Some(2) {
                        "Software control"
                    } else {
                        "Lighting control"
                    });
                    for (label, enabled) in [
                        ("Enable software control", true),
                        ("Return control to device", false),
                    ] {
                        if ui
                            .add_enabled(self.pending == 0, egui::Button::new(label))
                            .clicked()
                        {
                            self.send(Request::SetHostControl {
                                device_id: device.id.clone(),
                                enabled,
                            });
                        }
                    }
                }
            } else {
                ui.label(
                    RichText::new("Read to discover controls and receiver endpoints.")
                        .small()
                        .color(MUTED),
                );
            }
        });
        let children: Vec<_> = self
            .editor
            .snapshot
            .devices
            .iter()
            .filter(|d| d.hidpp.as_ref().and_then(|a| a.parent_id.as_ref()) == Some(&device.id))
            .cloned()
            .collect();
        if !children.is_empty() {
            ui.horizontal_wrapped(|ui| {
                ui.label("Paired devices:");
                for child in children {
                    if ui.button(&child.name).clicked() {
                        self.editor.selected_device = Some(child.id);
                        self.tab = if child.kind == "MOUSE" {
                            DeviceTab::Sensitivity
                        } else {
                            DeviceTab::Lighting
                        };
                    }
                }
            });
        }
        if let Some(state) = &live {
            for diagnostic in &state.diagnostics {
                ui.label(RichText::new(diagnostic).small().color(MUTED));
            }
        }
        ui.label(
            RichText::new(
                "Last-observed feature readings; physical verification pending for this device.",
            )
            .small()
            .color(MUTED),
        );
        ui.add_space(12.);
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
            if self.editor.dirty {
                ui.label("Your unsaved profile edits are still available.");
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(self.pending == 0, super::widgets::primary("Save profile"))
                        .clicked()
                    {
                        self.save();
                    }
                    if ui.button("Discard draft").clicked() {
                        self.editor.discard();
                    }
                });
            }
            if ui.button("All devices").clicked() {
                self.page = Page::Devices;
            }
            return;
        };
        if self.tab == DeviceTab::Overview {
            self.overview(ui, &device);
            return;
        }
        if device.kind == "CAMERA" && self.tab != DeviceTab::Identity {
            self.camera_controls(ui, &device);
            return;
        }
        if device.hidpp.is_some() {
            self.hidpp_device_status(ui, &device);
        }
        if self.tab == DeviceTab::Identity {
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
        let settings = profile.devices.entry(device.id.clone()).or_default();
        let mut changed = false;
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
                ui.heading(if device.kind == "MOUSE" {
                    "Sensitivity"
                } else {
                    "Report rate"
                });
                let live = self.editor.snapshot.hidpp_states.get(&device.id);
                if device.kind == "MOUSE" {
                    let dpi = live.and_then(|s| s.dpi.as_ref());
                    if let Some(dpi) = dpi {
                        ui.label(format!(
                            "Last read: {} DPI · {}–{} advertised ({} values)",
                            dpi.current,
                            dpi.values.first().unwrap_or(&0),
                            dpi.values.last().unwrap_or(&0),
                            dpi.values.len()
                        ));
                        ui.label(RichText::new("Apply sets the selected stage as active DPI. Onboard stage storage is not programmed.").small().color(MUTED));
                        if ui.button("Use current DPI").clicked() {
                            settings.dpi[settings.active_dpi] = dpi.current;
                            changed = true;
                        }
                        if !dpi.values.contains(&settings.dpi[settings.active_dpi]) {
                            ui.colored_label(
                                egui::Color32::YELLOW,
                                "Selected DPI is outside this device’s advertised values.",
                            );
                        }
                    } else {
                        ui.label(RichText::new("Read live settings to discover hardware DPI support. Saved stages remain available as preferences.").color(MUTED));
                    }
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
                }
                egui::ComboBox::from_id_salt("report_rate")
                    .selected_text(format!("{} Hz", settings.report_rate))
                    .show_ui(ui, |ui| {
                        for rate in [125, 142, 166, 200, 250, 333, 500, 1000, 2000, 4000, 8000] {
                            if live
                                .and_then(|s| s.report_rate.as_ref())
                                .is_some_and(|s| !s.values.contains(&rate))
                            {
                                continue;
                            }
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
                if let Some(lighting) = self
                    .editor
                    .snapshot
                    .hidpp_states
                    .get(&device.id)
                    .and_then(|s| s.lighting.as_ref())
                {
                    ui.label(format!(
                        "{} lighting zones discovered · Apply writes active RAM only",
                        lighting.zones.len()
                    ));
                    ui.label(RichText::new("Enable software control first. Off, Static, Breathing and Cycle can be applied when every zone advertises the effect. Other effects remain preferences.").small().color(MUTED));
                } else {
                    ui.label(RichText::new("Read live settings to discover zone lighting support. These preferences are saved until Apply.").color(MUTED));
                }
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
            DeviceTab::Overview
            | DeviceTab::Identity
            | DeviceTab::Image
            | DeviceTab::SoftwareEq => {}
        }
        if changed {
            self.editor.draft = Some(profile);
            self.editor.dirty = true;
        }
    }
}

pub(super) fn illustration(ui: &mut egui::Ui, kind: &str, color: Color32, size: Vec2) {
    super::artwork::draw_tinted(ui, kind, size, Some(color));
}
