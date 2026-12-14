use super::*;
impl App {
    pub(super) fn presets(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.heading("Presets");
            widgets::segmented(
                ui,
                &mut self.presets_voice,
                &[(true, "Voice presets"), (false, "Software EQ")],
            );
        });
        ui.label(
            RichText::new("Choose a starting point, then shape it in a device profile.")
                .color(MUTED),
        );
        let devices: Vec<_> = self
            .editor
            .snapshot
            .devices
            .iter()
            .filter(|d| {
                if self.presets_voice {
                    matches!(d.kind.as_str(), "HEADSET" | "MICROPHONE")
                } else {
                    playback::playback_owner(&d.kind)
                }
            })
            .cloned()
            .collect();
        egui::ComboBox::from_id_salt("preset_device")
            .selected_text(
                devices
                    .iter()
                    .find(|d| Some(&d.id) == self.editor.selected_device.as_ref())
                    .map(|d| d.name.as_str())
                    .unwrap_or("Choose audio device"),
            )
            .show_ui(ui, |ui| {
                for d in &devices {
                    ui.selectable_value(
                        &mut self.editor.selected_device,
                        Some(d.id.clone()),
                        &d.name,
                    );
                }
            });
        ui.add_space(16.);
        if self.presets_voice {
            widgets::badge(ui, presentation::Support::Implemented);
            let presets = crate::dsp::bluevoice::presets();
            let columns = if ui.available_width() > 1000. { 3 } else { 2 };
            for row in presets.chunks(columns) {
                ui.columns(columns, |cols| {
                    for (i, p) in row.iter().enumerate() {
                        card().show(&mut cols[i], |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(title(&p.name, 16.));
                            ui.label(
                                RichText::new("PRO X 2 parameters · independent Rust processing")
                                    .small()
                                    .color(MUTED),
                            );
                            if ui.button("Use in device profile ›").clicked() {
                                if let (Some(profile), Some(id)) =
                                    (&mut self.editor.draft, &self.editor.selected_device)
                                {
                                    if devices.iter().any(|d| &d.id == id) {
                                        let voice = &mut profile
                                            .devices
                                            .entry(id.clone())
                                            .or_default()
                                            .voice;
                                        voice.blue_voice = Some(p.settings.clone());
                                        voice.bypass = false;
                                        self.editor.dirty = true;
                                        self.page = Page::Device;
                                        self.tab = DeviceTab::Microphone;
                                    } else {
                                        self.notice =
                                            Some(("Choose an audio device first.".into(), true));
                                    }
                                } else {
                                    self.notice = Some((
                                        "Create a profile and choose an audio device first.".into(),
                                        true,
                                    ));
                                }
                            }
                        });
                    }
                });
                ui.add_space(12.);
            }
        } else {
            widgets::badge(ui, presentation::Support::Implemented);
            for (index, (name, description, _)) in headphones::PRESETS.iter().enumerate() {
                card().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(title(*name, 18.));
                    ui.label(*description);
                    if ui.button("Use in device profile ›").clicked()
                        && !self.apply_playback_preset(index)
                    {
                        self.notice = Some((
                            "Create a profile and choose an audio device first.".into(),
                            true,
                        ));
                    }
                });
                ui.add_space(12.);
            }
            ui.label(
                RichText::new("Original local curves. Save the profile, then explicitly Start or Update EQ in Headphones.")
                    .small()
                    .color(MUTED),
            );
        }
    }
    fn audio_output(&mut self, ui: &mut egui::Ui) {
        ui.label(title("Audio output", 14.));
        let outputs = self.editor.snapshot.audio.clone();
        if outputs.is_empty() {
            ui.label("No audio outputs could be read from the session audio server.");
            return;
        }
        if self.audio_selection.is_empty()
            && let Some(first) = outputs.first()
        {
            self.audio_selection = first.name.clone();
        }
        egui::ComboBox::from_id_salt("audio_output")
            .width(ui.available_width().min(360.))
            .selected_text(
                outputs
                    .iter()
                    .find(|s| s.name == self.audio_selection)
                    .map(|s| s.description.as_str())
                    .unwrap_or("Selected output unavailable"),
            )
            .show_ui(ui, |ui| {
                ui.set_max_width(360.);
                for sink in &outputs {
                    if ui
                        .selectable_label(self.audio_selection == sink.name, &sink.description)
                        .clicked()
                        && self.audio_selection != sink.name
                    {
                        self.audio_selection = sink.name.clone();
                        self.audio_volume = None;
                    }
                }
            });
        let Some(sink) = outputs
            .iter()
            .find(|sink| sink.name == self.audio_selection)
        else {
            ui.label("Choose an available output to change its volume.");
            return;
        };
        let mute = if sink.muted { " · muted" } else { "" };
        ui.label(
            RichText::new(format!("Current volume {}%{mute}", sink.volume))
                .small()
                .color(MUTED),
        );
        let Some(target) = sink.volume_target else {
            ui.label("Volume control unavailable for this output.");
            return;
        };
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().slider_width = 130.;
            let mut volume = self
                .audio_volume
                .filter(|(output, _)| *output == target)
                .map_or(sink.volume.min(100) as u8, |(_, volume)| volume);
            if widgets::value_slider(ui, &mut volume, 0..=100, " %", false) {
                self.audio_volume = Some((target, volume));
            }
            if ui
                .add_enabled(self.pending == 0, egui::Button::new("Apply volume"))
                .clicked()
            {
                self.send(Request::SetAudioVolume {
                    sink: self.audio_selection.clone(),
                    target,
                    percent: volume,
                });
            }
        });
    }
    pub(super) fn settings(&mut self, ui: &mut egui::Ui) {
        ui.heading("Settings");
        ui.label(
            RichText::new("Audio output, the background service and diagnostics.").color(MUTED),
        );
        ui.add_space(12.);
        self.device_access_card(ui);
        self.portable_audio_card(ui);
        ui.add_space(12.);
        ui.columns(2, |cols| {
            card().show(&mut cols[0], |ui| {
                ui.set_width(ui.available_width());
                self.audio_output(ui);
            });
            card().show(&mut cols[1], |ui| {
                ui.set_width(ui.available_width());
                ui.label(title("Background service", 14.));
                ui.colored_label(
                    if self.connected { OK } else { DANGER },
                    if self.connected {
                        "Connected"
                    } else {
                        "Unavailable"
                    },
                );
                ui.add(egui::Label::new(mono(self.state_dir.display().to_string(), 11.5)).wrap());
                if ui.button("Copy data directory").clicked() {
                    ui.ctx().copy_text(self.state_dir.display().to_string());
                }
                ui.label(
                    RichText::new("Keeps running when this window closes.")
                        .small()
                        .color(MUTED),
                );
            });
        });
        ui.add_space(16.);
        card().show(ui,|ui|{
ui.set_width(ui.available_width());
ui.horizontal_wrapped(|ui|{
ui.label(title("Diagnostics",14.));
ui.label(mono(format!("{} interfaces · {} device definitions",self.editor.snapshot.devices.len(),self.catalogue_models.len()),10.5));
if ui.button("Share diagnostics").clicked(){self.open_support_report();}
if ui.button("Run again").clicked(){
self.send(Request::Snapshot);
}
}
);
ui.separator();
if self.editor.snapshot.diagnostics.is_empty(){
ui.label(RichText::new("No service diagnostics reported.").color(MUTED));
}
for message in &self.editor.snapshot.diagnostics{
ui.add(egui::Label::new(message).wrap());
ui.separator();
}
ui.label(RichText::new("A device definition does not mean every control is implemented or hardware-tested. Device pages show per-feature support; live microphone processing is independent Rust DSP.").small().color(MUTED));
}
);
        ui.add_space(16.);
        card().show(ui,|ui|{
ui.set_width(ui.available_width());
ui.label(title(concat!("Logilux ",env!("CARGO_PKG_VERSION")),14.));
ui.label(RichText::new("An independent open-source project · GPL-3.0-or-later. Not an official vendor application.").small().color(MUTED));
ui.horizontal_wrapped(|ui|{
if ui.button("Open catalogue").clicked(){
self.page=Page::Catalogue;
}
ui.hyperlink_to("Source and support","https://github.com/jonasthim/logilux");});});
    }
}
