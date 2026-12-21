use super::*;
use egui::Sense;
impl App {
    fn refresh_gear(&mut self) {
        self.refresh_device_access();
        self.send(Request::Snapshot);
    }

    pub(super) fn restart_service(&mut self, peer: crate::client::upgrade::ServicePeer) {
        if self.tx.restart_service(peer).is_ok() {
            self.pending += 1;
            // The worker returns a Snapshot reply for this command.
            self.snapshot_pending += 1;
        } else {
            self.notice = Some((
                "Device service worker stopped. Relaunch the app.".into(),
                true,
            ));
        }
    }

    pub(super) fn home(&mut self, ui: &mut egui::Ui) {
        use presentation::{HomeView, Section};
        let devices = self.editor.snapshot.devices.clone();
        let inventory_label = match (self.connected, devices.len()) {
            (true, 1) => "1 device detected".into(),
            (true, count) => format!("{count} devices detected"),
            (false, _) => "Waiting for device inventory".into(),
        };
        let connect_hint = "Plug in a USB device or wireless receiver. Gear updates automatically.";
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(title("Your gear", 24.));
                ui.label(RichText::new(inventory_label).color(MUTED));
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("↻  Refresh").clicked() {
                    self.refresh_gear();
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
        if self.upgrade.is_none() && !self.device_access.status.installed() {
            ui.add_space(16.);
            self.device_access_banner(ui);
            ui.add_space(16.);
        } else {
            ui.add_space(36.);
        }
        if !self.connected {
            ui.vertical_centered(|ui| {
                ui.add_space(36.);
                ui.label(title(
                    if self.upgrade.is_some() {
                        "Service upgrade required"
                    } else if self.notice.is_some() {
                        "Service unavailable"
                    } else {
                        "Connecting to service…"
                    },
                    28.,
                ));
                let message = self
                    .upgrade
                    .as_ref()
                    .map(|u| u.reason.as_str())
                    .or_else(|| self.notice.as_ref().map(|n| n.0.as_str()))
                    .unwrap_or("Starting the private background service.");
                ui.add(egui::Label::new(RichText::new(message).color(MUTED)).wrap());
                ui.add_space(20.);
                if let Some(notice) = self.upgrade.clone() {
                    if notice.can_restart
                        && ui
                            .add_enabled(
                                self.pending == 0,
                                widgets::primary(if self.pending == 0 {
                                    "Restart service · stops active work"
                                } else {
                                    "Restarting service…"
                                }),
                            )
                            .clicked()
                    {
                        self.restart_service(notice.peer);
                    }
                } else if ui.button("Retry connection").clicked() {
                    self.refresh_gear();
                }
            });
        } else if devices.is_empty() {
            ui.vertical_centered(|ui| {
                ui.add_space(36.);
                ui.label(title("Connect your gear", 28.));
                ui.label(RichText::new(connect_hint).color(MUTED));
                ui.add_space(20.);
                if ui.add(widgets::primary("Refresh devices")).clicked() {
                    self.refresh_gear();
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
                ((available - 24.) / 2.).clamp(250., 392.)
            };
            for (row_index, row) in devices.chunks(2).enumerate() {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 24.;
                    if devices.len() <= 2 && available >= 1080. {
                        let used = row.len() as f32 * width + 216. + 24. * row.len() as f32;
                        ui.add_space(((available - used) / 2.).max(0.));
                    }
                    for d in row {
                        ui.allocate_ui_with_layout(
                            egui::vec2(width, 476.),
                            egui::Layout::top_down(egui::Align::Center),
                            |ui| {
                                ui.spacing_mut().item_spacing = egui::vec2(10., 6.);
                                let stage = artwork::draw(
                                    ui,
                                    &d.kind,
                                    egui::vec2(width - 24., (width - 24.) * 0.86),
                                );
                                if stage.interact(Sense::click()).clicked() {
                                    self.open_device(d.id.clone(), Section::Overview);
                                }
                                ui.add_space(16.);
                                ui.label(label(&d.kind));
                                ui.add(egui::Label::new(title(&d.name, 24.)).truncate());
                                let reading = if let Some(h) = self.readings.headsets.get(&d.id) {
                                    h.battery
                                        .map(|percent| format!("BATTERY {percent} % · RECEIVER"))
                                        .unwrap_or_else(|| "BATTERY UNAVAILABLE".into())
                                } else if let Some(percent) = self
                                    .readings
                                    .hidpp
                                    .get(&d.id)
                                    .and_then(|h| h.battery.as_ref())
                                    .and_then(|b| b.percent)
                                {
                                    format!("BATTERY {percent} %")
                                } else if let Some(controls) = self.readings.cameras.get(&d.id) {
                                    format!("USB · {} CONTROLS READ", controls.len())
                                } else if d.hidpp.as_ref().is_some_and(|h| h.parent_id.is_some()) {
                                    "LAST-OBSERVED RECEIVER UNIT".into()
                                } else {
                                    "READ TO INSPECT".into()
                                };
                                ui.label(mono(reading, 10.5).color(MUTED));
                                ui.add_space(12.);
                                ui.horizontal(|ui| {
                                    widgets::badge(
                                        ui,
                                        presentation::device_support(
                                            d,
                                            &self.readings,
                                            &self.editor.snapshot,
                                        ),
                                    );
                                    if ui.button("Configure  ›").clicked() {
                                        self.open_device(d.id.clone(), Section::Overview);
                                    }
                                });
                            },
                        );
                    }
                    if available >= 1080. && row_index == devices.len().div_ceil(2) - 1 {
                        egui::Frame::new()
                            .stroke(egui::Stroke::new(1., LINE_STRONG))
                            .corner_radius(16)
                            .inner_margin(20)
                            .show(ui, |ui| {
                                ui.set_width(174.);
                                ui.set_min_height(276.);
                                ui.vertical_centered(|ui| {
                                    ui.add_space(70.);
                                    ui.label(title("Connect a device", 14.));
                                    ui.add_space(12.);
                                    ui.label(RichText::new(connect_hint).small().color(MUTED));
                                    ui.add_space(18.);
                                    if ui
                                        .link(
                                            RichText::new(format!(
                                                "{} models recognised",
                                                self.catalogue_models.len()
                                            ))
                                            .color(ACCENT),
                                        )
                                        .clicked()
                                    {
                                        self.page = Page::Catalogue;
                                    }
                                });
                            });
                    }
                });
                ui.add_space(24.);
            }
        }
    }
    fn hidpp_device_status(&mut self, ui: &mut egui::Ui, device: &crate::devices::Device) {
        let live = self.readings.hidpp.get(&device.id).cloned();
        let display = live
            .as_ref()
            .or_else(|| self.readings.stale_hidpp.get(&device.id))
            .cloned();
        ui.horizontal_wrapped(|ui| {
            if let Some(parent_id) = device.hidpp.as_ref().and_then(|a| a.parent_id.as_ref())
                && ui
                    .add_enabled(
                        self.can_refresh_device(),
                        egui::Button::new("Rescan receiver"),
                    )
                    .clicked()
            {
                self.send(Request::ProbeDevice {
                    device_id: parent_id.clone(),
                });
            }
            if ui
                .add_enabled(
                    self.can_refresh_device(),
                    egui::Button::new("Read live settings"),
                )
                .clicked()
            {
                self.send(Request::ProbeDevice {
                    device_id: device.id.clone(),
                });
            }
            if let Some(state) = &display {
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
                            .add_enabled(
                                live.is_some() && self.device_action_ready(&device.id),
                                egui::Button::new(label),
                            )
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
                        .add_enabled(
                            self.can_save_profile(ui.ctx()),
                            super::widgets::primary("Save profile"),
                        )
                        .clicked()
                    {
                        self.save(ui.ctx());
                    }
                    if ui
                        .add_enabled(
                            self.can_discard_profile(),
                            egui::Button::new("Discard draft"),
                        )
                        .clicked()
                    {
                        self.discard_profile();
                    }
                });
            }
            if ui.button("All devices").clicked() {
                self.page = Page::Devices;
            }
            return;
        };
        if device.kind == "CAMERA" && self.tab == DeviceTab::Image {
            self.camera_controls(ui, &device);
            return;
        }
        if self.automatic.paused(&device.id) {
            ui.label(
                RichText::new(
                    "Automatic reads paused. Read live settings or reconnect the receiver.",
                )
                .small()
                .color(MUTED),
            );
        }
        if let Some(status) = self.readings.status(&device.id) {
            ui.label(
                RichText::new(status).color(if status.starts_with("Reading") {
                    MUTED
                } else {
                    DANGER
                }),
            );
            if let Some(error) = self.readings.error_detail(&device.id) {
                ui.label(RichText::new(error).small().color(DANGER));
            }
            if self.readings.last_read(&device.id).is_some() {
                ui.label(
                    RichText::new(format!(
                        "Last successful read: {}",
                        self.readings.time_label(&device.id)
                    ))
                    .small()
                    .color(MUTED),
                );
            }
            ui.add_space(8.);
        }
        if self.tab == DeviceTab::Overview {
            self.overview(ui, &device);
            return;
        }
        if device.hidpp.is_some() {
            self.hidpp_device_status(ui, &device);
        }
        if self.tab == DeviceTab::Identity {
            self.identity(ui, &device);
            return;
        }
        let Some(mut profile) = self.editor.draft.clone() else {
            if self.tab == DeviceTab::Microphone && crate::headset_mic::supported(&device) {
                ui.heading("Microphone");
                self.receiver_microphone(ui, &device);
            }
            if self.tab == DeviceTab::Assignments {
                ui.heading("Assignments");
                self.assignment_controls(ui, &device, None);
            }
            ui.add_space(20.);
            ui.heading("Create a profile first");
            ui.label("A profile keeps your device settings together.");
            if ui.button("Create Desktop profile").clicked() {
                self.new_profile = "Desktop".into();
                self.new_profile();
            }
            return;
        };
        let settings = profile.devices.entry(device.id.clone()).or_insert_with(|| {
            let mut s = DeviceSettings::default();
            if let Some(h) = self.readings.headsets.get(&device.id) {
                if let Some(v) = h.sidetone {
                    s.headset.sidetone = v;
                }
                if let Some(v) = h.sleep_minutes {
                    s.headset.sleep_minutes = v.min(device.headset_sleep_limit());
                }
            }
            s
        });
        let mut changed = false;
        match self.tab {
            DeviceTab::Acoustics => self.headphone_controls(ui, &device, settings, &mut changed),
            DeviceTab::Microphone => {
                self.voice_controls(ui, &device, profile.id, &mut settings.voice, &mut changed)
            }
            DeviceTab::Sensitivity => self.sensitivity(ui, &device, settings, &mut changed),
            DeviceTab::Lighting => self.lighting(ui, &device, settings, &mut changed),
            DeviceTab::Assignments => self.assignments(ui, &device, &mut profile, &mut changed),
            DeviceTab::Overview | DeviceTab::Identity | DeviceTab::Image => {}
        }
        if changed {
            self.editor.draft = Some(profile);
            self.editor.dirty = true;
        }
    }
}
