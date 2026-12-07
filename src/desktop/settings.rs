use super::*;
impl App {
    pub(super) fn presets(&mut self, ui: &mut egui::Ui) {
        ui.heading("Presets");
        ui.label(
            RichText::new(
                "Start a local EQ profile, then shape it for your listening preferences.",
            )
            .color(MUTED),
        );
        ui.add_space(16.);
        for (name, description, gains) in [
            ("Flat", "Keep every band at zero.", [0.; 10]),
            (
                "Bass lift",
                "Lift the low end with a gradual transition.",
                [4., 3., 2., 1., 0., 0., 0., 0., 0., 0.],
            ),
            (
                "Voice clarity",
                "Reduce low-frequency weight and lift speech presence.",
                [-3., -2., -1., 0., 1., 2., 3., 2., 0., -1.],
            ),
        ] {
            egui::Frame::new()
                .fill(PANEL)
                .inner_margin(18)
                .corner_radius(8)
                .show(ui, |ui| {
                    ui.label(RichText::new(name).size(20.).strong());
                    ui.label(description);
                    if ui.button("Use in selected device profile").clicked() {
                        if let (Some(profile), Some(id)) =
                            (&mut self.editor.draft, &self.editor.selected_device)
                        {
                            profile.devices.entry(id.clone()).or_default().eq = gains;
                            self.editor.dirty = true;
                            self.page = Page::Device;
                            self.tab = DeviceTab::Acoustics;
                        } else {
                            self.notice =
                                Some(("Create a profile and open a device first.".into(), true));
                        }
                    }
                });
            ui.add_space(10.);
        }
        ui.label(
            RichText::new(
                "These are original local curves. Live audio routing remains unfinished.",
            )
            .small()
            .color(MUTED),
        );
    }
    pub(super) fn community(&mut self, ui: &mut egui::Ui) {
        ui.heading("Community");
        ui.add_space(14.);
        ui.label("Community sign-in, browsing and publishing still require the vendor service integration.");
        ui.label("Local profile import and export are available now.");
        if ui.button("Open local profiles").clicked() {
            self.page = Page::Profiles;
        }
    }
    pub(super) fn settings(&mut self, ui: &mut egui::Ui) {
        ui.heading("Settings");
        ui.add_space(14.);
        ui.heading("Audio output");
        let outputs = self.editor.snapshot.audio.clone();
        if outputs.is_empty() {
            ui.label("No audio outputs could be read from the session audio server.");
        } else {
            if !outputs.iter().any(|s| s.name == self.audio_selection)
                && let Some(first) = outputs.first()
            {
                self.audio_selection = first.name.clone();
                self.audio_volume = first.volume;
            }
            let description = outputs
                .iter()
                .find(|s| s.name == self.audio_selection)
                .map(|s| s.description.clone())
                .unwrap_or_default();
            egui::ComboBox::from_id_salt("audio_output")
                .selected_text(description)
                .show_ui(ui, |ui| {
                    for sink in &outputs {
                        if ui
                            .selectable_label(self.audio_selection == sink.name, &sink.description)
                            .clicked()
                        {
                            self.audio_selection = sink.name.clone();
                            self.audio_volume = sink.volume;
                        }
                    }
                });
            ui.add(
                egui::Slider::new(&mut self.audio_volume, 0..=100)
                    .text("Volume")
                    .suffix("%"),
            );
            if ui
                .add_enabled(self.pending == 0, egui::Button::new("Apply output volume"))
                .clicked()
            {
                self.send(Request::SetAudioVolume {
                    sink: self.audio_selection.clone(),
                    percent: self.audio_volume,
                });
            }
        }
        ui.add_space(20.);
        ui.separator();
        ui.heading("Background service");
        ui.label("The device service keeps running when this window closes. Open the app again to reconnect.");
        ui.label(format!("Local data: {}", self.state_dir.display()));
        if ui.button("Copy data directory").clicked() {
            ui.ctx().copy_text(self.state_dir.display().to_string());
        }
        ui.add_space(20.);
        ui.heading("Diagnostics");
        ui.label(format!(
            "{} connected Logitech interfaces",
            self.editor.snapshot.devices.len()
        ));
        ui.label("150 device definitions recovered from G HUB 2026.8.1032159. A definition does not mean every control is implemented or hardware-tested.");
        ui.label("PRO X 2: Centurion battery, sidetone and sleep commands implemented with readback. Other model controls, firmware, pairing, automatic application switching, community and spatial playback remain in progress. Independent live microphone processing is available in Acoustics.");
        for message in &self.editor.snapshot.diagnostics {
            ui.colored_label(MUTED, message);
        }
        ui.add_space(12.);
        if ui.button("Refresh diagnostics").clicked() {
            self.send(Request::Snapshot);
        }
    }
}
