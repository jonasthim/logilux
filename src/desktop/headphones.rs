use super::*;
use presentation::Feature;
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum Mode {
    #[default]
    Playback,
    Onboard,
}
pub(super) const PRESETS: [(&str, &str, [f32; 10]); 3] = [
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
];
impl App {
    pub(super) fn playback_page(&self) -> bool {
        self.page == Page::Device
            && self.tab == DeviceTab::Acoustics
            && self.headphone_mode == Mode::Playback
    }
    pub(super) fn apply_playback_preset(&mut self, index: usize) -> bool {
        let Some((_, _, gains)) = PRESETS.get(index) else {
            return false;
        };
        let Some(device) = self.editor.selected_device.as_ref().and_then(|id| {
            self.editor
                .snapshot
                .devices
                .iter()
                .find(|d| d.id == *id && playback::playback_owner(&d.kind))
        }) else {
            return false;
        };
        let Some(profile) = &mut self.editor.draft else {
            return false;
        };
        profile.devices.entry(device.id.clone()).or_default().eq = *gains;
        self.editor.dirty = true;
        self.page = Page::Device;
        self.tab = DeviceTab::Acoustics;
        self.headphone_mode = Mode::Playback;
        true
    }
    pub(super) fn headphone_controls(
        &mut self,
        ui: &mut egui::Ui,
        d: &crate::devices::Device,
        settings: &mut DeviceSettings,
        changed: &mut bool,
    ) {
        if !playback::playback_owner(&d.kind) {
            ui.label("Playback EQ requires a headset, earbuds or speaker.");
            return;
        }
        ui.spacing_mut().item_spacing.y = 6.;
        ui.horizontal_wrapped(|ui| {
            ui.heading(presentation::Section::Headphones.label(&d.kind));
            if d.supports_centurion_read()
                && ui
                    .add_enabled(
                        self.can_refresh_device(),
                        egui::Button::new("Refresh headset"),
                    )
                    .clicked()
            {
                self.read_device(d);
            }
        });
        if d.kind != "HEADSET" {
            self.headphone_mode = Mode::Playback;
        } else {
            widgets::segmented(
                ui,
                &mut self.headphone_mode,
                &[
                    (Mode::Playback, "Playback EQ"),
                    (Mode::Onboard, "Onboard EQ"),
                ],
            );
        }
        ui.add_space(12.);
        let width = ui.available_width();
        if d.kind != "HEADSET" {
            self.playback_equalizer(ui, settings, changed);
            return;
        }
        let inspector = if width > 800. { INSPECTOR - 36. } else { 208. };
        let main = (width - inspector - 24.).max(260.);
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(
                egui::vec2(main, 520.),
                egui::Layout::top_down(egui::Align::LEFT),
                |ui| {
                    ui.set_width(main);
                    match self.headphone_mode {
                        Mode::Playback => self.playback_equalizer(ui, settings, changed),
                        Mode::Onboard => self.onboard_equalizer(ui, d, settings, changed),
                    }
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
        if d.is_g522() {
            self.parametric_onboard_equalizer(ui, d, s, changed);
            return;
        }
        let bands = self
            .readings
            .headsets
            .get(&d.id)
            .and_then(|h| h.onboard_eq.clone());
        if let Some(bands) = bands {
            ui.label(
                RichText::new(
                    "Saved profile gains. Use current gains to copy the last device read.",
                )
                .small()
                .color(MUTED),
            );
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
            let height = if ui.available_width() < 500. {
                200.
            } else {
                240.
            };
            graphs::eq(ui, &points, height);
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
                ui.label(if d.has_pro_x2_hid() { "Logilux reads this headset's band frequencies and current gains automatically. Refresh headset to retry." } else { "This model has no implemented onboard EQ adapter. Playback EQ runs independently in Logilux." });
                if widgets::action(
                    ui,
                    d.has_pro_x2_hid() && self.can_refresh_device(),
                    "Refresh headset",
                )
                .clicked()
                {
                    self.read_device(d);
                }
            });
        }
    }
    fn parametric_onboard_equalizer(
        &mut self,
        ui: &mut egui::Ui,
        d: &crate::devices::Device,
        settings: &mut DeviceSettings,
        changed: &mut bool,
    ) {
        let state = self.readings.headsets.get(&d.id);
        let slots = state.and_then(|h| h.onboard_parametric_slots);
        let live = state.and_then(|h| h.onboard_parametric_eq);
        let Some(slots) = slots else {
            card().show(ui, |ui| {
                ui.set_min_height(210.);
                ui.label(title("Parametric EQ unavailable", 18.));
                ui.label("Refresh headset to read its EQ slot inventory.");
                if widgets::action(ui, self.can_refresh_device(), "Refresh headset").clicked() {
                    self.read_device(d);
                }
            });
            return;
        };
        let slot_description = |slot: u8| {
            format!(
                "{} slot {}",
                if slots.is_custom(slot) {
                    "Custom"
                } else {
                    "Factory"
                },
                u16::from(slot) + 1
            )
        };
        let device_name =
            |slot: u8| state.and_then(|headset| headset.onboard_parametric_names.get(&slot));
        let slot_name = |slot: u8| match device_name(slot) {
            Some(name) => format!("{} · {}", name, slot_description(slot)),
            None => slot_description(slot),
        };
        let active_description = slot_description(slots.active).to_lowercase();
        let active_name = device_name(slots.active).map_or_else(
            || active_description.clone(),
            |name| format!("{name} · {active_description}"),
        );
        let custom = slots.is_custom(slots.active);
        let mut selected = settings.onboard_parametric_slot;
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(format!(
                    "Active {} · {}",
                    active_name,
                    if live.is_some() {
                        "10 bands"
                    } else {
                        "Bands unavailable"
                    }
                ))
                .small()
                .color(MUTED),
            );
            if slots.count() > 1 || selected.is_some() {
                egui::ComboBox::from_id_salt("onboard-parametric-eq-slot")
                    .selected_text(selected.map_or_else(|| "Follow device".into(), slot_name))
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut selected, None, "Follow device");
                        for slot in 0..slots.count() {
                            ui.selectable_value(&mut selected, Some(slot), slot_name(slot));
                        }
                    });
            }
        });
        if selected != settings.onboard_parametric_slot {
            settings.onboard_parametric_slot = selected;
            settings.onboard_eq = None;
            if settings
                .onboard_parametric_eq
                .is_some_and(|eq| eq.slot != selected.unwrap_or(slots.active))
            {
                settings.onboard_parametric_eq = None;
            }
            *changed = true;
        }
        if selected.is_some_and(|slot| slot >= slots.count()) {
            ui.label(
                RichText::new("Saved EQ slot is unavailable. Select an advertised slot.")
                    .small()
                    .color(FAINT),
            );
            return;
        }
        if selected.is_some_and(|slot| slot != slots.active) {
            ui.label(
                RichText::new("Save and apply to switch slots and read its bands.")
                    .small()
                    .color(MUTED),
            );
            return;
        }
        if !custom {
            ui.label(
                RichText::new("Factory preset · read-only bands")
                    .small()
                    .color(MUTED),
            );
            if settings.onboard_parametric_eq.is_some() {
                ui.horizontal_wrapped(|ui| {
                    ui.label("This profile still includes a saved custom curve.");
                    if ui.button("Remove saved custom curve").clicked() {
                        settings.onboard_parametric_eq = None;
                        *changed = true;
                    }
                });
            }
        }
        let Some(live) = live else {
            ui.label(
                RichText::new("The active EQ bands could not be read.")
                    .small()
                    .color(FAINT),
            );
            return;
        };
        let mut included = custom && settings.onboard_parametric_eq.is_some();
        if custom {
            ui.horizontal_wrapped(|ui| {
                if widgets::toggle(ui, &mut included, "Include when applying").changed() {
                    settings.onboard_parametric_eq = included.then_some(live);
                    if included {
                        settings.onboard_eq = None;
                    }
                    *changed = true;
                }
                let mut draft = settings.onboard_parametric_eq.unwrap_or(live);
                if ui
                    .add_enabled(draft.slot == live.slot, egui::Button::new("Flat"))
                    .clicked()
                {
                    for band in &mut draft.bands {
                        band.gain_steps = 0;
                    }
                    settings.onboard_parametric_eq = Some(draft);
                    settings.onboard_eq = None;
                    included = true;
                    *changed = true;
                }
                if ui.button("Use current bands").clicked() {
                    settings.onboard_parametric_eq = Some(live);
                    settings.onboard_eq = None;
                    included = true;
                    *changed = true;
                }
            });
        }
        let mut draft = if custom {
            settings.onboard_parametric_eq.unwrap_or(live)
        } else {
            live
        };
        if draft.slot != live.slot {
            ui.label(
                RichText::new("Active EQ slot changed. Use current bands before applying.")
                    .small()
                    .color(FAINT),
            );
        }
        let can_edit = custom && included && draft.slot == live.slot;
        let height = if ui.available_width() < 500. {
            190.
        } else {
            205.
        };
        let before = draft;
        ui.add_enabled_ui(can_edit, |ui| {
            graphs::parametric_onboard_eq(ui, &mut draft.bands, height);
            let column_count = if ui.available_width() >= 600. { 2 } else { 1 };
            let bands_per_column = draft.bands.len().div_ceil(column_count);
            ui.columns(column_count, |columns| {
                for (column, (ui, bands)) in columns
                    .iter_mut()
                    .zip(draft.bands.chunks_mut(bands_per_column))
                    .enumerate()
                {
                    egui::Grid::new(("onboard-parametric-eq-bands", column))
                        .striped(true)
                        .show(ui, |ui| {
                            for heading in ["Band", "Frequency", "Gain", "Q"] {
                                ui.label(label(heading));
                            }
                            ui.end_row();
                            for (index, band) in bands.iter_mut().enumerate() {
                                ui.label((column * bands_per_column + index + 1).to_string());
                                ui.add(
                                    egui::DragValue::new(&mut band.frequency_hz)
                                        .range(20..=20000)
                                        .suffix(" Hz"),
                                );
                                let mut gain = f32::from(band.gain_steps) / 20.;
                                if ui
                                    .add(
                                        egui::DragValue::new(&mut gain)
                                            .range(-6.0..=6.0)
                                            .speed(0.05)
                                            .max_decimals(2)
                                            .suffix(" dB"),
                                    )
                                    .changed()
                                {
                                    band.gain_steps = (gain * 20.).round() as i16;
                                }
                                let mut q = f32::from(band.q_steps) / 32.;
                                if ui
                                    .add(
                                        egui::DragValue::new(&mut q)
                                            .range((1. / 32.)..=(255. / 32.))
                                            .speed(1. / 32.)
                                            .max_decimals(3),
                                    )
                                    .changed()
                                {
                                    band.q_steps = (q * 32.).round() as u8;
                                }
                                ui.end_row();
                            }
                        });
                }
            });
        });
        if draft != before && can_edit {
            settings.onboard_parametric_eq = Some(draft);
            *changed = true;
        }
        if custom {
            ui.label(RichText::new("Gain guides · ±6 dB. Drag bands or edit frequency, gain and Q. Save then Apply to device to update the active custom slot.").small().color(MUTED));
        }
    }

    fn headset_prompt_controls(
        &self,
        ui: &mut egui::Ui,
        device: &crate::devices::Device,
        settings: &mut crate::model::HeadsetSettings,
        changed: &mut bool,
    ) {
        use crate::model::{HeadsetPromptFrequency as Frequency, HeadsetPromptSound as Sound};
        let frequency_label = |value| match value {
            Frequency::Disabled => "Disabled",
            Frequency::Enabled => "Enabled",
            Frequency::Partial => "Partially enabled",
        };
        let sound_label = |value| match value {
            Sound::Tones => "Tones only",
            Sound::EnglishVoice1 => "English voice 1",
            Sound::EnglishVoice2 => "English voice 2",
        };
        let reading = self.readings.headsets.get(&device.id);
        let frequency = reading.and_then(|state| state.prompt_frequency);
        let sound = reading.and_then(|state| state.prompt_sound.as_ref());
        if frequency.is_none()
            && sound.is_none()
            && settings.prompt_frequency.is_none()
            && settings.prompt_sound.is_none()
        {
            return;
        }
        ui.separator();
        ui.label(label("AUDIO PROMPTS"));
        if self.readings.verified(&device.id, Feature::AudioPrompts) {
            widgets::badge(ui, presentation::Support::VerifiedRead);
        }
        if let Some(live) = frequency {
            ui.label("Prompt frequency");
            let before = settings.prompt_frequency;
            egui::ComboBox::from_id_salt("headset-prompt-frequency")
                .selected_text(before.map_or("Follow device", frequency_label))
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut settings.prompt_frequency, None, "Follow device");
                    for frequency in [Frequency::Disabled, Frequency::Enabled, Frequency::Partial] {
                        ui.selectable_value(
                            &mut settings.prompt_frequency,
                            Some(frequency),
                            frequency_label(frequency),
                        );
                    }
                });
            *changed |= settings.prompt_frequency != before;
            ui.label(mono(format!("Device: {}", frequency_label(live)), 11.5));
        } else if settings.prompt_frequency.is_some()
            && ui.button("Remove saved prompt frequency").clicked()
        {
            settings.prompt_frequency = None;
            *changed = true;
        }
        if let Some(live) = sound {
            ui.label("Sound type");
            let before = settings.prompt_sound;
            egui::ComboBox::from_id_salt("headset-prompt-sound")
                .selected_text(before.map_or("Follow device", sound_label))
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut settings.prompt_sound, None, "Follow device");
                    for &sound in &live.available {
                        ui.selectable_value(
                            &mut settings.prompt_sound,
                            Some(sound),
                            sound_label(sound),
                        );
                    }
                });
            *changed |= settings.prompt_sound != before;
            ui.label(mono(format!("Device: {}", sound_label(live.current)), 11.5));
            if before.is_some_and(|sound| !live.available.contains(&sound)) {
                ui.label(
                    RichText::new("Saved sound is unavailable")
                        .small()
                        .color(MUTED),
                );
            }
        } else if settings.prompt_sound.is_some()
            && ui.button("Remove saved prompt sound").clicked()
        {
            settings.prompt_sound = None;
            *changed = true;
        }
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
        ui.add_enabled_ui(
            d.has_pro_x2_hid()
                || (d.supports_centurion_read()
                    && self.readings.verified(&d.id, Feature::Sidetone)),
            |ui| {
                *changed |=
                    widgets::value_slider(ui, &mut s.headset.sidetone, 0..=100, " %", false);
            },
        );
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
        ui.add_enabled_ui(
            d.has_pro_x2_hid()
                || (d.supports_centurion_read() && self.readings.verified(&d.id, Feature::Sleep)),
            |ui| {
                *changed |= widgets::value_slider(
                    ui,
                    &mut s.headset.sleep_minutes,
                    0..=d.headset_sleep_limit(),
                    " min",
                    false,
                );
            },
        );
        if d.is_g522() {
            ui.separator();
            ui.label(label("BATTERY SAVER"));
            let live = self
                .readings
                .headsets
                .get(&d.id)
                .and_then(|state| state.battery_saver);
            if let Some(live) = live {
                widgets::badge(ui, presentation::Support::VerifiedRead);
                let mut included = s.headset.battery_saver.is_some();
                if widgets::toggle(ui, &mut included, "Include battery saver").changed() {
                    s.headset.battery_saver = included.then_some(live);
                    *changed = true;
                }
                let mut enabled = s.headset.battery_saver.unwrap_or(live);
                if ui
                    .add_enabled_ui(included, |ui| {
                        widgets::toggle(ui, &mut enabled, "Battery saver enabled")
                    })
                    .inner
                    .changed()
                {
                    s.headset.battery_saver = Some(enabled);
                    *changed = true;
                }
                ui.label(mono(
                    format!("Device: {}", if live { "On" } else { "Off" }),
                    11.5,
                ));
            } else {
                ui.label(
                    RichText::new("Battery saver unavailable")
                        .small()
                        .color(MUTED),
                );
                if s.headset.battery_saver.is_some()
                    && ui.button("Remove saved battery saver").clicked()
                {
                    s.headset.battery_saver = None;
                    *changed = true;
                }
            }
        }
        if d.is_g522() {
            let live = self
                .readings
                .headsets
                .get(&d.id)
                .and_then(|state| state.mic_led);
            if live.is_some() || s.headset.mic_led.is_some() {
                ui.separator();
                ui.label(label("MICROPHONE LED"));
                if let Some(live) = live {
                    widgets::badge(ui, presentation::Support::VerifiedRead);
                    let before = s.headset.mic_led;
                    egui::ComboBox::from_id_salt("headset-mic-led")
                        .selected_text(match before {
                            Some(true) => "Enabled",
                            Some(false) => "Disabled",
                            None => "Follow device",
                        })
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut s.headset.mic_led, None, "Follow device");
                            ui.selectable_value(&mut s.headset.mic_led, Some(true), "Enabled");
                            ui.selectable_value(&mut s.headset.mic_led, Some(false), "Disabled");
                        });
                    *changed |= before != s.headset.mic_led;
                    ui.label(mono(
                        format!("Device: {}", if live { "On" } else { "Off" }),
                        11.5,
                    ));
                } else {
                    ui.label(
                        RichText::new("Microphone LED unavailable")
                            .small()
                            .color(MUTED),
                    );
                    if ui.button("Remove saved microphone LED").clicked() {
                        s.headset.mic_led = None;
                        *changed = true;
                    }
                }
            }
            self.headset_prompt_controls(ui, d, &mut s.headset, changed);
        }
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
            let battery = h.battery.map(|value| format!("{value}%"));
            ui.label(mono(
                format!("Battery   {}", battery.as_deref().unwrap_or("Unavailable")),
                11.5,
            ));
            if !h.diagnostics.is_empty() {
                ui.collapsing("Headset read details", |ui| {
                    for message in &h.diagnostics {
                        ui.label(RichText::new(message).small().color(MUTED));
                    }
                });
            }
            if ui
                .add_enabled(
                    h.sidetone.is_some() || h.sleep_minutes.is_some(),
                    egui::Button::new("Use live values in draft"),
                )
                .clicked()
            {
                if let Some(v) = h.sidetone {
                    s.headset.sidetone = v;
                }
                if let Some(v) = h.sleep_minutes {
                    s.headset.sleep_minutes = v.min(d.headset_sleep_limit());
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
        if let Some(report) = self
            .editor
            .draft
            .as_ref()
            .and_then(|profile| self.last_apply.get(&(profile.id, d.id.clone())))
        {
            ui.separator();
            ui.collapsing("Last hardware attempt", |ui| {
                ui.label(
                    RichText::new(
                        "Historical result; this does not confirm the current saved revision.",
                    )
                    .small()
                    .color(MUTED),
                );
                for line in &report.applied {
                    ui.label(RichText::new(line).small());
                }
                for line in report.unavailable.iter().chain(&report.errors) {
                    ui.label(RichText::new(line).small().color(DANGER));
                }
            });
        }
    }
    fn playback_equalizer(
        &mut self,
        ui: &mut egui::Ui,
        s: &mut DeviceSettings,
        changed: &mut bool,
    ) {
        ui.horizontal_wrapped(|ui| {
            ui.label(label("PLAYBACK EQUALIZER"));
            if let Some(device) = self.current_device() {
                widgets::badge(
                    ui,
                    presentation::feature_support(
                        &device,
                        Feature::SoftwareEq,
                        &self.readings,
                        &self.editor.snapshot,
                    ),
                );
            }
        });
        ui.horizontal_wrapped(|ui| {
            for (name, description, gains) in PRESETS {
                if ui
                    .selectable_label(s.eq == gains, name)
                    .on_hover_text(description)
                    .clicked()
                {
                    s.eq = gains;
                    *changed = true;
                }
            }
        });
        self.playback_output_controls(ui, s.playback_layout);
        ui.add_space(8.);
        let height = if ui.available_width() < 500. {
            220.
        } else {
            240.
        };
        *changed |= graphs::playback_eq(ui, &mut s.eq, height).changed();
        let columns = ((ui.available_width() + 8.) / 64.).floor().clamp(1., 10.) as usize;
        egui::Grid::new("playback-gains")
            .min_col_width(56.)
            .spacing([8., 6.])
            .show(ui, |ui| {
                for (i, gain) in s.eq.iter_mut().enumerate() {
                    // The save footer changes ancestor auto IDs when the draft
                    // first becomes dirty; keep text editing focused through it.
                    let id = ui.make_persistent_id(("playback-gain", i));
                    ui.scope_builder(egui::UiBuilder::new().scope_id(id), |ui| {
                        ui.vertical(|ui| {
                            ui.set_width(56.);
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
        ui.horizontal_wrapped(|ui| {
            if ui.button("Reset curve").clicked() {
                s.eq = [0.; 10];
                *changed = true;
            }
            if self
                .current_device()
                .is_some_and(|device| device.kind == "HEADSET")
            {
                use crate::model::PlaybackLayout;
                let previous = s.playback_layout;
                ui.label(label("PLAYBACK FORMAT"));
                egui::ComboBox::from_id_salt("playback-format")
                    .selected_text(super::playback::layout_label(s.playback_layout))
                    .show_ui(ui, |ui| {
                        for layout in [
                            PlaybackLayout::Stereo,
                            PlaybackLayout::Surround51,
                            PlaybackLayout::Surround71,
                        ] {
                            ui.selectable_value(
                                &mut s.playback_layout,
                                layout,
                                super::playback::layout_label(layout),
                            );
                        }
                    });
                *changed |= previous != s.playback_layout;
                if s.playback_layout == PlaybackLayout::Stereo {
                    use crate::model::StereoPresentation;
                    let previous = s.stereo_presentation;
                    let choices = [
                        (StereoPresentation::Off, "Off"),
                        (StereoPresentation::Front, "Super Stereo Front"),
                        (StereoPresentation::Wide, "Super Stereo Wide"),
                        (StereoPresentation::Traditional, "Traditional"),
                    ];
                    let description = ui.label("Stereo presentation");
                    egui::ComboBox::from_id_salt("stereo-presentation")
                        .selected_text(
                            choices
                                .iter()
                                .find(|(mode, _)| *mode == previous)
                                .unwrap()
                                .1,
                        )
                        .show_ui(ui, |ui| {
                            for (mode, name) in choices {
                                ui.selectable_value(&mut s.stereo_presentation, mode, name);
                            }
                        })
                        .response
                        .labelled_by(description.id);
                    *changed |= previous != s.stereo_presentation;
                }
            } else if s.playback_layout != crate::model::PlaybackLayout::Stereo {
                ui.label("This device uses stereo playback.");
                if ui.button("Use stereo").clicked() {
                    s.playback_layout = crate::model::PlaybackLayout::Stereo;
                    *changed = true;
                }
            }
        });
        let channel_count = match s.playback_layout {
            crate::model::PlaybackLayout::Stereo => 0,
            crate::model::PlaybackLayout::Surround51 => 6,
            crate::model::PlaybackLayout::Surround71 => 8,
        };
        if channel_count > 0 {
            ui.add_space(12.);
            use crate::model::SurroundRoom;
            ui.horizontal_wrapped(|ui| {
                let previous = s.surround_room;
                let choices = [
                    (SurroundRoom::Entertainment, "Entertainment"),
                    (SurroundRoom::Gaming, "Gaming"),
                    (SurroundRoom::Sports, "Sports"),
                ];
                let description = ui.label("Room preset");
                egui::ComboBox::from_id_salt("surround-room")
                    .selected_text(
                        choices
                            .iter()
                            .find(|(room, _)| *room == previous)
                            .unwrap()
                            .1,
                    )
                    .show_ui(ui, |ui| {
                        for (room, name) in choices {
                            ui.selectable_value(&mut s.surround_room, room, name);
                        }
                    })
                    .response
                    .labelled_by(description.id);
                *changed |= previous != s.surround_room;
            });
            ui.add_space(8.);
            ui.heading("Surround speaker levels");
            ui.label("0 mutes the channel. 10 keeps the room level.");
            let slider_width = (ui.available_width() - 150.).clamp(72., 240.);
            egui::Grid::new("surround-speaker-levels")
                .spacing([16., 8.])
                .show(ui, |ui| {
                    let names = [
                        "Front left",
                        "Front right",
                        "Center",
                        "Subwoofer",
                        "Rear left",
                        "Rear right",
                        "Side left",
                        "Side right",
                    ];
                    for (name, level) in names
                        .into_iter()
                        .zip(&mut s.surround_levels.0[..channel_count])
                    {
                        let description = ui.label(name);
                        let id = ui.make_persistent_id(("surround-level", name));
                        ui.scope_builder(egui::UiBuilder::new().scope_id(id), |ui| {
                            ui.spacing_mut().slider_width = slider_width;
                            *changed |= ui
                                .add(egui::Slider::new(level, 0..=11))
                                .labelled_by(description.id)
                                .changed();
                        });
                        ui.end_row();
                    }
                });
            if ui.button("Reset speaker levels").clicked() {
                let levels = &mut s.surround_levels.0[..channel_count];
                *changed |= levels.iter().any(|level| *level != 10);
                levels.fill(10);
            }
        }
    }
}
