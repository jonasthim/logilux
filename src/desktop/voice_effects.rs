//! Controls write only the profile draft; the running chain changes on explicit restart.
use super::*;
use crate::dsp::bluevoice::{BandCompressorSettings, BlueVoiceSettings};
fn parameter(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    unit: &str,
) -> bool {
    let draw = |ui: &mut egui::Ui| {
        ui.label(RichText::new(label).small().color(MUTED));
        ui.spacing_mut().slider_width = (ui.available_width() - 90.).clamp(60., 160.);
        widgets::value_slider(ui, value, range, unit, false)
    };
    if ui.layout().main_dir().is_horizontal() {
        let columns = if ui.max_rect().width() > 600. { 3. } else { 2. };
        ui.allocate_ui_with_layout(
            egui::vec2((ui.max_rect().width() - 20.) / columns, 62.),
            egui::Layout::top_down(egui::Align::LEFT),
            draw,
        )
        .inner
    } else {
        draw(ui)
    }
}
fn band_details(
    ui: &mut egui::Ui,
    settings: &mut BandCompressorSettings,
    frequency: std::ops::RangeInclusive<f32>,
) -> bool {
    let mut changed = false;
    changed |= parameter(ui, "Frequency", &mut settings.frequency, frequency, " Hz");
    changed |= parameter(ui, "Width", &mut settings.width, 0.25..=20.0, "");
    changed |= parameter(
        ui,
        "Maximum attenuation",
        &mut settings.max_attenuation,
        -60.0..=0.0,
        " dB",
    );
    changed |= parameter(ui, "Attack", &mut settings.attack, 0.0..=200.0, " ms");
    changed |= parameter(ui, "Release", &mut settings.release, 20.0..=1000.0, " ms");
    changed
}
pub(super) fn more(
    ui: &mut egui::Ui,
    index: usize,
    selected: &mut Option<usize>,
) -> egui::Response {
    let r = ui.add(
        egui::Button::new(
            RichText::new(if *selected == Some(index) {
                "Less"
            } else {
                "More"
            })
            .size(11.5),
        )
        .wrap_mode(egui::TextWrapMode::Extend),
    );
    if r.clicked() {
        *selected = if *selected == Some(index) {
            None
        } else {
            Some(index)
        };
    }
    r
}
pub(super) fn controls(
    ui: &mut egui::Ui,
    s: &mut BlueVoiceSettings,
    cleanup: bool,
    selected: &mut Option<usize>,
) -> bool {
    let mut changed = false;
    ui.spacing_mut().item_spacing.y = 6.;
    if !cleanup {
        ui.horizontal_wrapped(|ui| {
            changed |= widgets::toggle(ui, &mut s.high_pass_filter.enabled, "High-pass").changed();
            changed |= ui
                .add(
                    egui::DragValue::new(&mut s.high_pass_filter.frequency)
                        .range(20.0..=400.0)
                        .suffix(" Hz"),
                )
                .changed();
            changed |= widgets::toggle(ui, &mut s.multi_band_eq.enabled, "Voice EQ").changed();
        });
        graphs::eq(ui, &graphs::voice_response(s), 170.);
        ui.label(
            RichText::new("Calculated filter response · 48 kHz · 20 Hz–20 kHz")
                .small()
                .color(MUTED),
        );
        ui.columns(3, |cols| {
            for (i, (name, band, frequency)) in [
                ("Low", &mut s.multi_band_eq.low_band_filter, 5.0..=500.0),
                ("Mid", &mut s.multi_band_eq.mid_band_filter, 400.0..=5000.0),
                (
                    "High",
                    &mut s.multi_band_eq.high_band_filter,
                    1000.0..=12000.0,
                ),
            ]
            .into_iter()
            .enumerate()
            {
                card().show(&mut cols[i], |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(title(name, 14.));
                    changed |= ui
                        .add(
                            egui::DragValue::new(&mut band.gain)
                                .range(-12.0..=12.0)
                                .suffix(" dB"),
                        )
                        .changed();
                    ui.label(label("FREQUENCY"));
                    changed |= ui
                        .add(
                            egui::DragValue::new(&mut band.frequency)
                                .range(frequency)
                                .suffix(" Hz"),
                        )
                        .changed();
                    ui.label(label("Q"));
                    changed |= ui
                        .add(
                            egui::DragValue::new(&mut band.q)
                                .range(0.5..=10.0)
                                .speed(0.05),
                        )
                        .changed();
                });
            }
        });
    } else {
        let names = [
            "Noise reduction",
            "Noise gate",
            "Compressor",
            "De-esser",
            "De-popper",
            "Limiter",
        ];
        let columns = if ui.available_width() > 620. { 3 } else { 2 };
        for row in (0..6).collect::<Vec<_>>().chunks(columns) {
            ui.columns(columns, |cols| {
                for (col, i) in row.iter().enumerate() {
                    card().show(&mut cols[col], |ui| {
                        ui.set_width(ui.available_width());
                        let (enabled, value, range, label, unit) = match i {
                            0 => (
                                &mut s.noise_reduction.enabled,
                                &mut s.noise_reduction.sensitivity,
                                0.0..=40.0,
                                "Sensitivity",
                                " dB",
                            ),
                            1 => (
                                &mut s.gating_compressor.noise_gate_enabled,
                                &mut s.gating_compressor.noise_gate_threshold,
                                -80.0..=-6.0,
                                "Threshold",
                                " dB",
                            ),
                            2 => (
                                &mut s.gating_compressor.compressor_enabled,
                                &mut s.gating_compressor.compressor_threshold,
                                -40.0..=0.0,
                                "Threshold",
                                " dB",
                            ),
                            3 => (
                                &mut s.de_esser.enabled,
                                &mut s.de_esser.threshold,
                                -50.0..=0.0,
                                "Threshold",
                                " dB",
                            ),
                            4 => (
                                &mut s.de_popper.enabled,
                                &mut s.de_popper.threshold,
                                -50.0..=0.0,
                                "Threshold",
                                " dB",
                            ),
                            _ => (
                                &mut s.hard_limiter.enabled,
                                &mut s.hard_limiter.boost,
                                -20.0..=20.0,
                                "Boost",
                                " dB",
                            ),
                        };
                        ui.push_id(i, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing.x = 6.;
                                changed |= widgets::toggle(ui, enabled, names[*i]).changed();
                                ui.scope(|ui| {
                                    ui.spacing_mut().button_padding = egui::vec2(6., 4.);
                                    more(ui, *i, selected);
                                });
                            });
                            ui.add_enabled_ui(*enabled, |ui| {
                                changed |= parameter(ui, label, value, range, unit);
                            });
                        });
                    });
                }
            });
            ui.add_space(6.);
        }
        if let Some(i) = *selected {
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(title(format!("{} · advanced", names[i]), 14.));
                    if ui.small_button("×").clicked() {
                        *selected = None;
                    }
                });
                ui.horizontal_wrapped(|ui| match i {
                    0 => {
                        let c = &mut s.noise_reduction;
                        changed |= parameter(ui, "Bias", &mut c.bias, 0.0..=5.0, " dB");
                        changed |= parameter(
                            ui,
                            "Maximum attenuation",
                            &mut c.max_attenuation,
                            -60.0..=0.0,
                            " dB",
                        );
                        changed |= parameter(ui, "Release", &mut c.release, 0.0..=1000.0, " ms");
                    }
                    1 => {
                        let c = &mut s.gating_compressor;
                        changed |= parameter(
                            ui,
                            "Maximum attenuation",
                            &mut c.noise_gate_max_attenuation,
                            -60.0..=0.0,
                            " dB",
                        );
                        changed |=
                            parameter(ui, "Attack", &mut c.noise_gate_attack, 0.0..=200.0, " ms");
                        changed |= parameter(
                            ui,
                            "Release",
                            &mut c.noise_gate_release,
                            50.0..=1000.0,
                            " ms",
                        );
                        changed |=
                            parameter(ui, "Hold", &mut c.noise_gate_hold_time, 0.0..=200.0, " ms");
                    }
                    2 => {
                        let c = &mut s.gating_compressor;
                        changed |= parameter(ui, "Ratio", &mut c.compressor_ratio, 1.0..=20.0, "");
                        changed |= parameter(
                            ui,
                            "Pre gain",
                            &mut c.compressor_pre_gain,
                            -12.0..=12.0,
                            " dB",
                        );
                        changed |= parameter(
                            ui,
                            "Post gain",
                            &mut c.compressor_post_gain,
                            -12.0..=12.0,
                            " dB",
                        );
                        changed |=
                            parameter(ui, "Attack", &mut c.compressor_attack, 0.0..=200.0, " ms");
                        changed |= parameter(
                            ui,
                            "Release",
                            &mut c.compressor_release,
                            50.0..=1000.0,
                            " ms",
                        );
                    }
                    3 => changed |= band_details(ui, &mut s.de_esser, 1000.0..=10000.0),
                    4 => changed |= band_details(ui, &mut s.de_popper, 60.0..=1000.0),
                    _ => {
                        let c = &mut s.hard_limiter;
                        changed |= parameter(ui, "Attack", &mut c.attack, 0.0..=10.0, " ms");
                        changed |= parameter(ui, "Release", &mut c.release, 10.0..=500.0, " ms");
                    }
                });
            });
        }
    }
    changed
}
