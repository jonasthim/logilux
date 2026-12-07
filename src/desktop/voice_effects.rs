//! Controls for the supported voice stages; all values feed the saved processor.
use super::*;
use crate::dsp::bluevoice::{BandCompressorSettings, BlueVoiceSettings};
fn parameter(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    unit: &str,
) -> bool {
    ui.label(RichText::new(label).small().color(MUTED));
    ui.add(egui::Slider::new(value, range).suffix(unit))
        .changed()
}
fn band_cleanup(
    ui: &mut egui::Ui,
    label: &str,
    settings: &mut BandCompressorSettings,
    frequency: std::ops::RangeInclusive<f32>,
) -> bool {
    let mut changed = false;
    egui::Frame::new()
        .fill(PANEL)
        .inner_margin(12)
        .corner_radius(6)
        .show(ui, |ui| {
            ui.vertical(|ui| {
                ui.set_min_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 6.;
                changed |= ui.checkbox(&mut settings.enabled, label).changed();
                ui.add_enabled_ui(settings.enabled, |ui| {
                    changed |=
                        parameter(ui, "Threshold", &mut settings.threshold, -50.0..=0.0, " dB");
                    super::widgets::advanced(ui, label, |ui| {
                        changed |=
                            parameter(ui, "Frequency", &mut settings.frequency, frequency, " Hz");
                        changed |= parameter(ui, "Width", &mut settings.width, 0.25..=20.0, "");
                        changed |= parameter(
                            ui,
                            "Maximum attenuation",
                            &mut settings.max_attenuation,
                            -60.0..=0.0,
                            " dB",
                        );
                        changed |=
                            parameter(ui, "Attack", &mut settings.attack, 0.0..=200.0, " ms");
                        changed |=
                            parameter(ui, "Release", &mut settings.release, 20.0..=1000.0, " ms");
                    });
                });
            });
        });
    changed
}
pub(super) fn controls(ui: &mut egui::Ui, settings: &mut BlueVoiceSettings, cleanup: bool) -> bool {
    let mut changed = false;
    if !cleanup {
        ui.horizontal(|ui| {
            changed |= ui
                .checkbox(&mut settings.high_pass_filter.enabled, "High-pass")
                .changed();
            ui.add_enabled_ui(settings.high_pass_filter.enabled, |ui| {
                changed |= ui
                    .add(
                        egui::Slider::new(&mut settings.high_pass_filter.frequency, 20.0..=400.0)
                            .suffix(" Hz"),
                    )
                    .changed();
            });
        });
        ui.add_space(20.);
        changed |= ui
            .checkbox(&mut settings.multi_band_eq.enabled, "Voice EQ")
            .changed();
        ui.add_space(14.);
        let width = (ui.available_width() - 32.) / 3.;
        ui.add_enabled_ui(settings.multi_band_eq.enabled, |ui| {
            ui.horizontal_top(|ui| {
                for (name, band, frequency) in [
                    (
                        "Low",
                        &mut settings.multi_band_eq.low_band_filter,
                        5.0..=500.0,
                    ),
                    (
                        "Mid",
                        &mut settings.multi_band_eq.mid_band_filter,
                        400.0..=5000.0,
                    ),
                    (
                        "High",
                        &mut settings.multi_band_eq.high_band_filter,
                        1000.0..=12000.0,
                    ),
                ] {
                    ui.allocate_ui_with_layout(
                        egui::vec2(width, 330.),
                        egui::Layout::top_down(egui::Align::Center),
                        |ui| {
                            ui.label(title(name, 17.));
                            ui.label(
                                RichText::new(format!("{:.0} Hz", band.frequency)).color(MUTED),
                            );
                            ui.add_space(8.);
                            changed |= ui
                                .add_sized(
                                    [30., 190.],
                                    egui::Slider::new(&mut band.gain, -12.0..=12.0)
                                        .vertical()
                                        .show_value(false),
                                )
                                .changed();
                            changed |= ui
                                .add(
                                    egui::DragValue::new(&mut band.gain)
                                        .range(-12.0..=12.0)
                                        .suffix(" dB"),
                                )
                                .changed();
                            ui.add_space(8.);
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("Hz").small().color(MUTED));
                                changed |= ui
                                    .add(
                                        egui::DragValue::new(&mut band.frequency)
                                            .range(frequency)
                                            .speed(10.),
                                    )
                                    .changed();
                            });
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("Q").small().color(MUTED));
                                changed |= ui
                                    .add(
                                        egui::DragValue::new(&mut band.q)
                                            .range(0.5..=10.0)
                                            .speed(0.05),
                                    )
                                    .changed();
                            });
                        },
                    );
                }
            });
        });
    } else {
        ui.columns(2, |cols| {
            egui::Frame::new()
                .fill(PANEL)
                .inner_margin(12)
                .corner_radius(6)
                .show(&mut cols[0], |ui| {
                    ui.vertical(|ui| {
                        ui.set_min_width(ui.available_width());
                        ui.spacing_mut().item_spacing.y = 6.;
                        let c = &mut settings.noise_reduction;
                        changed |= ui.checkbox(&mut c.enabled, "Noise reduction").changed();
                        ui.add_enabled_ui(c.enabled, |ui| {
                            changed |=
                                parameter(ui, "Sensitivity", &mut c.sensitivity, 0.0..=40.0, " dB");
                            super::widgets::advanced(ui, "noise_reduction", |ui| {
                                changed |= parameter(ui, "Bias", &mut c.bias, 0.0..=5.0, " dB");
                                changed |= parameter(
                                    ui,
                                    "Maximum attenuation",
                                    &mut c.max_attenuation,
                                    -60.0..=0.0,
                                    " dB",
                                );
                                changed |=
                                    parameter(ui, "Release", &mut c.release, 0.0..=1000.0, " ms");
                            });
                        });
                    });
                });
            egui::Frame::new()
                .fill(PANEL)
                .inner_margin(12)
                .corner_radius(6)
                .show(&mut cols[1], |ui| {
                    ui.vertical(|ui| {
                        ui.set_min_width(ui.available_width());
                        ui.spacing_mut().item_spacing.y = 6.;
                        let c = &mut settings.gating_compressor;
                        changed |= ui
                            .checkbox(&mut c.noise_gate_enabled, "Noise gate")
                            .changed();
                        ui.add_enabled_ui(c.noise_gate_enabled, |ui| {
                            changed |= parameter(
                                ui,
                                "Threshold",
                                &mut c.noise_gate_threshold,
                                -80.0..=-6.0,
                                " dB",
                            );
                            super::widgets::advanced(ui, "noise_gate", |ui| {
                                changed |= parameter(
                                    ui,
                                    "Maximum attenuation",
                                    &mut c.noise_gate_max_attenuation,
                                    -60.0..=0.0,
                                    " dB",
                                );
                                changed |= parameter(
                                    ui,
                                    "Attack",
                                    &mut c.noise_gate_attack,
                                    0.0..=200.0,
                                    " ms",
                                );
                                changed |= parameter(
                                    ui,
                                    "Release",
                                    &mut c.noise_gate_release,
                                    50.0..=1000.0,
                                    " ms",
                                );
                                changed |= parameter(
                                    ui,
                                    "Hold",
                                    &mut c.noise_gate_hold_time,
                                    0.0..=200.0,
                                    " ms",
                                );
                            });
                        });
                    });
                });
        });
        ui.add_space(12.);
        ui.columns(2, |cols| {
            egui::Frame::new()
                .fill(PANEL)
                .inner_margin(12)
                .corner_radius(6)
                .show(&mut cols[0], |ui| {
                    ui.vertical(|ui| {
                        ui.set_min_width(ui.available_width());
                        ui.spacing_mut().item_spacing.y = 6.;
                        let c = &mut settings.gating_compressor;
                        changed |= ui
                            .checkbox(&mut c.compressor_enabled, "Compressor")
                            .changed();
                        ui.add_enabled_ui(c.compressor_enabled, |ui| {
                            changed |= parameter(
                                ui,
                                "Threshold",
                                &mut c.compressor_threshold,
                                -40.0..=0.0,
                                " dB",
                            );
                            super::widgets::advanced(ui, "compressor", |ui| {
                                changed |=
                                    parameter(ui, "Ratio", &mut c.compressor_ratio, 1.0..=20.0, "");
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
                                changed |= parameter(
                                    ui,
                                    "Attack",
                                    &mut c.compressor_attack,
                                    0.0..=200.0,
                                    " ms",
                                );
                                changed |= parameter(
                                    ui,
                                    "Release",
                                    &mut c.compressor_release,
                                    50.0..=1000.0,
                                    " ms",
                                );
                            });
                        });
                    });
                });
            changed |= band_cleanup(
                &mut cols[1],
                "De-esser",
                &mut settings.de_esser,
                1000.0..=10000.0,
            );
        });
        ui.add_space(12.);
        ui.columns(2, |cols| {
            changed |= band_cleanup(
                &mut cols[0],
                "De-popper",
                &mut settings.de_popper,
                60.0..=1000.0,
            );
            egui::Frame::new()
                .fill(PANEL)
                .inner_margin(12)
                .corner_radius(6)
                .show(&mut cols[1], |ui| {
                    ui.vertical(|ui| {
                        ui.set_min_width(ui.available_width());
                        ui.spacing_mut().item_spacing.y = 6.;
                        let c = &mut settings.hard_limiter;
                        changed |= ui.checkbox(&mut c.enabled, "Limiter").changed();
                        ui.add_enabled_ui(c.enabled, |ui| {
                            changed |= parameter(ui, "Boost", &mut c.boost, -20.0..=20.0, " dB");
                            super::widgets::advanced(ui, "limiter", |ui| {
                                changed |=
                                    parameter(ui, "Attack", &mut c.attack, 0.0..=10.0, " ms");
                                changed |=
                                    parameter(ui, "Release", &mut c.release, 10.0..=500.0, " ms");
                            });
                        });
                    });
                });
        });
    }
    changed
}
