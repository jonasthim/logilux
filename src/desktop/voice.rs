use super::*;
impl App {
    pub(super) fn voice_controls(
        &mut self,
        ui: &mut egui::Ui,
        device_id: &str,
        profile_id: uuid::Uuid,
        config: &mut crate::dsp::VoiceConfig,
        changed: &mut bool,
    ) {
        ui.heading("Microphone processing");
        ui.label(RichText::new("Rust high-pass, EQ, noise gate and compressor. High-pass verified against synthetic native output; full Blue VO!CE reconstruction is in progress.").small().color(MUTED));
        *changed |= ui
            .checkbox(&mut config.bypass, "Bypass processing")
            .changed();
        ui.add_enabled_ui(!config.bypass, |ui| {
            *changed |= ui
                .checkbox(&mut config.high_pass.enabled, "High-pass filter")
                .changed();
            ui.add_enabled_ui(config.high_pass.enabled, |ui| {
                *changed |= ui
                    .add(
                        egui::Slider::new(&mut config.high_pass.cutoff_hz, 20.0..=400.0)
                            .text("High-pass cutoff")
                            .suffix(" Hz"),
                    )
                    .changed();
            });
            *changed |= ui
                .add(
                    egui::Slider::new(&mut config.gate_db, -90.0..=0.0)
                        .text("Noise gate")
                        .suffix(" dB"),
                )
                .changed();
            *changed |= ui
                .add(
                    egui::Slider::new(&mut config.threshold_db, -60.0..=0.0)
                        .text("Compressor threshold")
                        .suffix(" dB"),
                )
                .changed();
            *changed |= ui
                .add(egui::Slider::new(&mut config.ratio, 1.0..=20.0).text("Compressor ratio"))
                .changed();
            ui.collapsing("Microphone EQ", |ui| {
                for (i, frequency) in crate::dsp::FREQUENCIES.iter().enumerate() {
                    *changed |= ui
                        .add(
                            egui::Slider::new(&mut config.eq[i], -12.0..=12.0)
                                .text(format!("{frequency} Hz"))
                                .suffix(" dB"),
                        )
                        .changed();
                }
            });
        });
        let sources: Vec<_> = self
            .editor
            .snapshot
            .audio_sources
            .iter()
            .filter(|s| !s.monitor && !s.processed)
            .cloned()
            .collect();
        if !sources.iter().any(|s| s.name == self.microphone_selection) {
            self.microphone_selection = sources.first().map(|s| s.name.clone()).unwrap_or_default();
        }
        let label = sources
            .iter()
            .find(|s| s.name == self.microphone_selection)
            .map(|s| s.description.as_str())
            .unwrap_or("No microphone available");
        egui::ComboBox::from_id_salt("microphone_input")
            .selected_text(label)
            .show_ui(ui, |ui| {
                for source in &sources {
                    ui.selectable_value(
                        &mut self.microphone_selection,
                        source.name.clone(),
                        &source.description,
                    );
                }
            });
        let status = self.editor.snapshot.voice.clone();
        let running = matches!(status.phase.as_str(), "Processing" | "Waiting for audio");
        ui.label(format!(
            "Status: {}",
            if status.phase.is_empty() {
                "Stopped"
            } else {
                &status.phase
            }
        ));
        if running {
            ui.add(egui::ProgressBar::new(status.peak.clamp(0., 1.)).text("Processed signal"));
            ui.label(
                "Choose G HUB Linux Microphone as the input in your calling or recording app.",
            );
            ui.label(RichText::new("The running processor uses the settings from Start. Save changes, then Stop and Start to update it.").small().color(MUTED));
        }
        let has_error = status.error.is_some();
        if let Some(error) = status.error {
            ui.colored_label(MUTED, error);
        }
        ui.horizontal(|ui| {
            if ui
                .add_enabled(
                    !running
                        && !self.editor.dirty
                        && !*changed
                        && self.pending == 0
                        && !sources.is_empty(),
                    egui::Button::new("Start microphone processing"),
                )
                .clicked()
            {
                self.send(Request::StartMicrophone {
                    source: self.microphone_selection.clone(),
                    profile_id,
                    device_id: device_id.into(),
                });
            }
            if ui
                .add_enabled(
                    (running || has_error) && self.pending == 0,
                    egui::Button::new("Stop microphone processing"),
                )
                .clicked()
            {
                self.send(Request::StopMicrophone);
            }
        });
        ui.label(RichText::new("Start captures the selected microphone and creates a virtual input. Your default microphone is kept. Save the profile before starting.").small().color(MUTED));
    }
}
