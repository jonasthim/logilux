use super::*;
use presentation::{Feature, Section, Support};
impl App {
    pub(super) fn headphone_controls(
        &mut self,
        ui: &mut egui::Ui,
        d: &crate::devices::Device,
        settings: &mut DeviceSettings,
        changed: &mut bool,
    ) {
        ui.spacing_mut().item_spacing.y = 6.;
        let width = ui.available_width();
        let inspector = if width > 800. { INSPECTOR - 36. } else { 208. };
        let main = (width - inspector - 24.).max(260.);
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(
                egui::vec2(main, 520.),
                egui::Layout::top_down(egui::Align::LEFT),
                |ui| {
                    ui.set_width(main);
                    self.onboard_equalizer(ui, d, settings, changed);
                },
            );
            ui.add_space(14.);
            card().show(ui, |ui| {
                ui.vertical(|ui| {
                    ui.set_width(inspector - 32.);
                    ui.spacing_mut().slider_width = (inspector - 120.).max(80.);
                    self.headphone_inspector(ui, d, settings, changed);
                });
            });
        });
    }
    fn onboard_equalizer(
        &mut self,
        ui: &mut egui::Ui,
        d: &crate::devices::Device,
        s: &mut DeviceSettings,
        changed: &mut bool,
    ) {
        ui.horizontal_wrapped(|ui| {
            ui.heading("Headphones");
            if ui
                .add_enabled(
                    self.pending == 0 && d.usb_id == "046d:0af7",
                    egui::Button::new("Refresh headset"),
                )
                .clicked()
            {
                self.read_device(d);
            }
        });
        ui.label(RichText::new("Playback tuning stored in your profile.").color(MUTED));
        ui.add_space(16.);
        ui.horizontal_wrapped(|ui| {
            ui.label(label("01 · ONBOARD EQUALIZER"));
            widgets::badge(
                ui,
                presentation::feature_support(
                    d,
                    Feature::OnboardEq,
                    &self.readings,
                    &self.editor.snapshot,
                ),
            );
        });
        let bands = self
            .readings
            .headsets
            .get(&d.id)
            .and_then(|h| h.onboard_eq.clone());
        if let Some(bands) = bands {
            let mut included = s.onboard_eq.is_some();
            if widgets::toggle(ui, &mut included, "Include when applying").changed() {
                s.onboard_eq = included.then(|| bands.each_ref().map(|b| b.gain));
                *changed = true;
            }
            let mut gains = s
                .onboard_eq
                .unwrap_or_else(|| bands.each_ref().map(|b| b.gain));
            let points = bands
                .iter()
                .zip(gains)
                .map(|(b, g)| (f32::from(b.frequency), f32::from(g)))
                .collect::<Vec<_>>();
            graphs::eq(ui, &points, 240.);
            let mut gains_changed = false;
            ui.add_enabled_ui(included, |ui| {
                ui.horizontal_wrapped(|ui| {
                    for (i, gain) in gains.iter_mut().enumerate() {
                        ui.push_id(i, |ui| {
                            ui.vertical(|ui| {
                                ui.label(label(format!("{} HZ", bands[i].frequency)));
                                gains_changed |= ui
                                    .add(egui::DragValue::new(gain).range(-12..=12).suffix(" dB"))
                                    .changed();
                            });
                        });
                    }
                });
            });
            if gains_changed {
                s.onboard_eq = Some(gains);
                *changed = true;
            }
            ui.horizontal_wrapped(|ui| {
                if ui.button("Flat").clicked() {
                    s.onboard_eq = Some([0; 5]);
                    *changed = true;
                }
                if ui.button("Use current gains").clicked() {
                    s.onboard_eq = Some(bands.each_ref().map(|b| b.gain));
                    *changed = true;
                }
            });
            ui.label(RichText::new("Band gain guides · ±12 dB. Apply changes active EQ; headset flash persistence is not available.").small().color(MUTED));
        } else {
            card().show(ui, |ui| {
                ui.set_min_height(210.);
                ui.label(title(if self.readings.status(&d.id).is_some_and(|s|s.starts_with("Reading")){"Reading headset settings…"}else{"Headset settings unavailable"},18.));
                ui.label("Logilux reads the headset's band frequencies and current gains automatically. Refresh headset to retry.");
                if widgets::action(
                    ui,
                    d.usb_id == "046d:0af7" && self.pending == 0,
                    "Refresh headset",
                )
                .clicked()
                {
                    self.read_device(d);
                }
            });
        }
        ui.add_space(16.);
        ui.separator();
        if ui.button("02   Software equalizer  ›").clicked() {
            self.open_device(d.id.clone(), Section::SoftwareEq);
        }
        widgets::badge(ui, Support::SavedOnly);
        ui.separator();
        ui.label("03   Surround sound");
        widgets::badge(ui, Support::NotBuilt);
    }
    fn headphone_inspector(
        &mut self,
        ui: &mut egui::Ui,
        d: &crate::devices::Device,
        s: &mut DeviceSettings,
        changed: &mut bool,
    ) {
        ui.label(label("SIDETONE"));
        widgets::badge(
            ui,
            presentation::feature_support(
                d,
                Feature::Sidetone,
                &self.readings,
                &self.editor.snapshot,
            ),
        );
        ui.label(
            RichText::new("Hear your microphone in the headset.")
                .small()
                .color(MUTED),
        );
        ui.add_enabled_ui(d.usb_id == "046d:0af7", |ui| {
            *changed |= widgets::value_slider(ui, &mut s.headset.sidetone, 0..=100, " %", false);
        });
        ui.separator();
        ui.label(label("AUTO-SLEEP"));
        widgets::badge(
            ui,
            presentation::feature_support(d, Feature::Sleep, &self.readings, &self.editor.snapshot),
        );
        ui.label(
            RichText::new("Power down when idle. 0 keeps it on.")
                .small()
                .color(MUTED),
        );
        ui.add_enabled_ui(d.usb_id == "046d:0af7", |ui| {
            *changed |=
                widgets::value_slider(ui, &mut s.headset.sleep_minutes, 0..=60, " min", false);
        });
        ui.separator();
        ui.label(label(format!(
            "LAST READ · {}",
            self.readings.time_label(&d.id)
        )));
        if let Some(h) = self.readings.headsets.get(&d.id) {
            ui.label(mono(
                format!(
                    "Sidetone  {}",
                    h.sidetone
                        .map(|v| format!("{v}%"))
                        .unwrap_or("Unavailable".into())
                ),
                11.5,
            ));
            ui.label(mono(
                format!(
                    "Sleep     {}",
                    h.sleep_minutes
                        .map(|v| format!("{v} min"))
                        .unwrap_or("Unavailable".into())
                ),
                11.5,
            ));
            ui.label(mono(format!("Battery   {}%", h.battery), 11.5));
            if ui.button("Use live values in draft").clicked() {
                if let Some(v) = h.sidetone {
                    s.headset.sidetone = v;
                }
                if let Some(v) = h.sleep_minutes {
                    s.headset.sleep_minutes = v.min(60);
                }
                *changed = true;
            }
        } else {
            ui.label("Not read");
        }
        ui.label(
            RichText::new("A snapshot of the headset, not a continuous sync.")
                .small()
                .color(MUTED),
        );
    }
    pub(super) fn software_eq(
        &mut self,
        ui: &mut egui::Ui,
        s: &mut DeviceSettings,
        changed: &mut bool,
    ) {
        ui.heading("Software equalizer");
        let support = self
            .current_device()
            .as_ref()
            .map(|d| {
                presentation::feature_support(
                    d,
                    Feature::SoftwareEq,
                    &self.readings,
                    &self.editor.snapshot,
                )
            })
            .unwrap_or(Support::SavedOnly);
        widgets::badge(ui, support);
        ui.label(
            RichText::new(
                "Ten bands stored in the profile. Playback processing is not connected yet.",
            )
            .color(MUTED),
        );
        ui.add_space(20.);
        *changed |= graphs::playback_eq(ui, &mut s.eq, 260.).changed();
        let columns = ((ui.available_width() + 8.) / 68.).floor().clamp(1., 10.) as usize;
        egui::Grid::new("playback-gains")
            .min_col_width(60.)
            .spacing([8., 6.])
            .show(ui, |ui| {
                for (i, gain) in s.eq.iter_mut().enumerate() {
                    // The save footer changes ancestor auto IDs when the draft
                    // first becomes dirty; keep text editing focused through it.
                    let id = ui.make_persistent_id(("playback-gain", i));
                    ui.scope_builder(egui::UiBuilder::new().scope_id(id), |ui| {
                        ui.vertical(|ui| {
                            ui.set_width(60.);
                            ui.label(label(format!("{} HZ", crate::dsp::FREQUENCIES[i])));
                            *changed |= ui
                                .add(egui::DragValue::new(gain).range(-12.0..=12.0).suffix(" dB"))
                                .changed();
                        });
                    });
                    if (i + 1) % columns == 0 {
                        ui.end_row();
                    }
                }
            });
        if ui.button("Reset curve").clicked() {
            s.eq = [0.; 10];
            *changed = true;
        }
    }
}
