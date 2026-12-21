use super::*;
use presentation::{Feature, Section, Support};

fn lighting_summary(settings: &DeviceSettings) -> String {
    let zones = match settings.lighting_zones.len() {
        0 if !settings.signature_lighting.is_empty() => String::new(),
        0 => format!("Saved {:?}", settings.lighting.effect),
        1 => "1 zone override".into(),
        count => format!("{count} zone overrides"),
    };
    if settings.signature_lighting.is_empty() {
        zones
    } else {
        let effects = if settings.signature_lighting.len() == 1 {
            "1 lifecycle effect".into()
        } else {
            format!("{} lifecycle effects", settings.signature_lighting.len())
        };
        if zones.is_empty() {
            effects
        } else {
            format!("{zones} · {effects}")
        }
    }
}
impl App {
    pub(super) fn can_refresh_device(&self) -> bool {
        self.connected && !self.topology_pending && self.foreground_idle()
    }

    pub(super) fn read_device(&mut self, d: &crate::devices::Device) {
        if !self.can_refresh_device() {
            return;
        }
        if d.kind == "CAMERA" {
            self.send(Request::CameraControls {
                device_id: d.id.clone(),
            });
        } else if d.supports_centurion_read() || d.hidpp.is_some() {
            self.send(Request::ProbeDevice {
                device_id: d.id.clone(),
            });
        } else {
            self.notice = Some((
                "This device is recognised; a hardware adapter is not implemented yet.".into(),
                true,
            ));
        }
    }
    pub(super) fn overview(&mut self, ui: &mut egui::Ui, d: &crate::devices::Device) {
        ui.spacing_mut().item_spacing.y = 6.;
        ui.label(label(format!(
            "{} · USB {}",
            d.kind,
            d.usb_id.to_uppercase()
        )));
        ui.horizontal(|ui| {
            ui.add_sized(
                [(ui.available_width() - 156.).max(180.), 48.],
                egui::Label::new(title(
                    &d.name,
                    if ui.available_width() > 780. {
                        40.
                    } else {
                        30.
                    },
                ))
                .truncate(),
            );
            let can_read = d.supports_centurion_read() || d.kind == "CAMERA" || d.hidpp.is_some();
            if ui
                .add_enabled(
                    can_read && self.can_refresh_device(),
                    egui::Button::new(if d.kind == "CAMERA" {
                        "Refresh camera"
                    } else if d.kind == "HEADSET" {
                        "Refresh headset"
                    } else {
                        "Refresh device"
                    }),
                )
                .clicked()
            {
                self.read_device(d);
            }
        });
        ui.add_space(10.);
        let adapter = presentation::device_support(d, &self.readings, &self.editor.snapshot);
        let catalogue_only = matches!(adapter, Support::Recognised | Support::Detected)
            && !matches!(
                d.kind.as_str(),
                "HEADSET"
                    | "MICROPHONE"
                    | "SPEAKER"
                    | "EARBUDS"
                    | "MOUSE"
                    | "KEYBOARD"
                    | "CAMERA"
                    | "ILLUMINATION_LIGHT"
            );
        if catalogue_only {
            card().show(ui, |ui| {
                widgets::badge(ui, adapter);
                ui.label(if adapter == Support::Detected {
                    "Logilux found this device. Open Catalogue to search by its USB ID."
                } else {
                    "This model is recognised. Its hardware controls are still in development."
                });
                ui.horizontal(|ui| {
                    if ui.button("Open catalogue").clicked() {
                        self.catalogue_query = d.usb_id.clone();
                        self.catalogue_kind = None;
                        self.catalogue_selected =
                            (!d.model_id.is_empty()).then(|| d.model_id.clone());
                        self.page = Page::Catalogue;
                    }
                    if ui.button("Report this device").clicked() {
                        ui.ctx().open_url(egui::OpenUrl::new_tab(
                            "https://github.com/jonasthim/logilux/issues/new?template=device-support.yml",
                        ));
                    }
                });
            });
            ui.add_space(16.);
        }
        let width = ui.available_width();
        let height = if width > 780. { 476. } else { 340. };
        let (stage, _) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
        artwork::grid(ui.painter(), stage);
        let chip_width = if width > 780. { 170. } else { 140. };
        let image_rect = if catalogue_only {
            stage
        } else {
            stage.shrink2(egui::vec2(chip_width + 16., 12.))
        };
        artwork::paint(ui, &d.kind, image_rect);
        let config = self
            .editor
            .draft
            .as_ref()
            .and_then(|p| p.devices.get(&d.id));
        let headset = self.readings.headsets.get(&d.id);
        let hidpp = self.readings.hidpp.get(&d.id);
        let mut items: Vec<(&str, String, Section, Feature)> = Vec::new();
        if !catalogue_only {
            match d.kind.as_str() {
                "EARBUDS" | "SPEAKER" => {
                    items.push((
                        "PLAYBACK EQ",
                        "Stereo software EQ".into(),
                        Section::Headphones,
                        Feature::SoftwareEq,
                    ));
                    if crate::audio_device::capture_kind(&d.kind) {
                        items.push((
                            "MICROPHONE",
                            "Voice processing".into(),
                            Section::Microphone,
                            Feature::Voice,
                        ));
                    }
                }
                "MICROPHONE" => {
                    items.push((
                        "MICROPHONE",
                        "Voice processing".into(),
                        Section::Microphone,
                        Feature::Voice,
                    ));
                }
                "HEADSET" => {
                    items.push((
                        "SIDETONE",
                        headset
                            .and_then(|h| h.sidetone)
                            .map(|v| format!("{v}%"))
                            .unwrap_or_else(|| "Not read".into()),
                        Section::Headphones,
                        Feature::Sidetone,
                    ));
                    items.push((
                        "AUTO-SLEEP",
                        headset
                            .and_then(|h| h.sleep_minutes)
                            .map(|v| format!("{v} min"))
                            .unwrap_or_else(|| "Not read".into()),
                        Section::Headphones,
                        Feature::Sleep,
                    ));
                    items.push((
                        "EQUALIZER",
                        if headset.is_some_and(|h| h.onboard_eq.is_some()) {
                            "Five bands read"
                        } else if headset.is_some_and(|h| h.onboard_parametric_eq.is_some()) {
                            "Ten bands read"
                        } else if headset.is_some_and(|h| h.onboard_parametric_slots.is_some()) {
                            "EQ slots read"
                        } else {
                            "Not read"
                        }
                        .into(),
                        Section::Headphones,
                        Feature::OnboardEq,
                    ));
                    let preset = config
                        .and_then(|c| c.voice.blue_voice.as_ref())
                        .and_then(|settings| {
                            crate::dsp::bluevoice::presets()
                                .iter()
                                .find(|p| &p.settings == settings)
                        })
                        .map(|p| p.name.clone())
                        .unwrap_or_else(|| "Choose voice preset".into());
                    items.push(("MICROPHONE", preset, Section::Microphone, Feature::Voice));
                }
                "ILLUMINATION_LIGHT" => {
                    let state = hidpp.and_then(|state| state.illumination);
                    items.push((
                        "WHITE LIGHT",
                        state
                            .map(|light| {
                                if light.current.enabled {
                                    format!(
                                        "{} lm · {} K",
                                        light.current.brightness_lm,
                                        light.current.temperature_kelvin
                                    )
                                } else {
                                    "Off".into()
                                }
                            })
                            .unwrap_or_else(|| "Not read".into()),
                        Section::Lighting,
                        Feature::Lighting,
                    ));
                }
                "MOUSE" => {
                    items.push((
                        "SENSITIVITY",
                        hidpp
                            .and_then(|h| h.dpi.as_ref())
                            .map(|v| format!("{} DPI", v.current))
                            .unwrap_or_else(|| "Saved preferences".into()),
                        Section::Sensitivity,
                        Feature::Dpi,
                    ));
                    items.push((
                        "ASSIGNMENTS",
                        format!(
                            "{} saved bindings",
                            self.editor
                                .draft
                                .as_ref()
                                .map(|p| p.bindings.len())
                                .unwrap_or(0)
                        ),
                        Section::Assignments,
                        Feature::Assignments,
                    ));
                    items.push((
                        "LIGHTING",
                        config
                            .map(lighting_summary)
                            .unwrap_or_else(|| "Choose an effect".into()),
                        Section::Lighting,
                        Feature::Lighting,
                    ));
                }
                "KEYBOARD" => {
                    items.push((
                        "ASSIGNMENTS",
                        format!(
                            "{} saved bindings",
                            self.editor
                                .draft
                                .as_ref()
                                .map(|p| p.bindings.len())
                                .unwrap_or(0)
                        ),
                        Section::Assignments,
                        Feature::Assignments,
                    ));
                    items.push((
                        "LIGHTING",
                        config
                            .map(lighting_summary)
                            .unwrap_or_else(|| "Choose an effect".into()),
                        Section::Lighting,
                        Feature::Lighting,
                    ));
                    if let Some(rate) = hidpp.and_then(|h| h.report_rate.as_ref()) {
                        items.push((
                            "REPORT RATE",
                            format!("{} Hz", rate.current),
                            Section::ReportRate,
                            Feature::ReportRate,
                        ));
                    }
                }
                "CAMERA" => {
                    for name in ["Exposure", "Focus", "White balance"] {
                        let value = self
                            .readings
                            .cameras
                            .get(&d.id)
                            .and_then(|controls| {
                                controls.iter().find(|c| {
                                    c.name.to_lowercase().contains(&name.to_lowercase())
                                        && !c.name.to_lowercase().contains("auto")
                                })
                            })
                            .and_then(|c| c.current)
                            .map(|v| v.to_string())
                            .unwrap_or_else(|| "Not read".into());
                        items.push((name, value, Section::Image, Feature::Image));
                    }
                }
                _ => {}
            }
        }
        let slots = [
            egui::vec2(20., height * 0.38),
            egui::vec2(width - chip_width - 20., height * 0.17),
            egui::vec2(width - chip_width - 20., height * 0.40),
            egui::vec2(20., height * 0.75),
        ];
        for (index, (name, value, section, feature)) in items.into_iter().enumerate() {
            let rect = egui::Rect::from_min_size(
                stage.min + slots[index % slots.len()],
                egui::vec2(chip_width, 52.),
            );
            let end = stage.center()
                + egui::vec2(
                    if rect.center().x < stage.center().x {
                        -60.
                    } else {
                        60.
                    },
                    (rect.center().y - stage.center().y) * 0.45,
                );
            ui.painter()
                .line_segment([rect.center(), end], egui::Stroke::new(1., FAINT));
            ui.painter().circle_filled(end, 4.5, ACCENT);
            let response = ui.interact(
                rect,
                ui.scope_id().with(("device_hotspot", &d.id, name)),
                egui::Sense::click(),
            );
            response.widget_info(|| {
                egui::WidgetInfo::labeled(egui::Role::Button, true, format!("{name}: {value}"))
            });
            ui.painter()
                .rect_filled(rect, 10, if response.hovered() { HOVER } else { PANEL });
            ui.painter().rect_stroke(
                rect,
                10,
                egui::Stroke::new(
                    1.,
                    if response.has_focus() {
                        ACCENT
                    } else {
                        LINE_STRONG
                    },
                ),
                egui::StrokeKind::Inside,
            );
            // The hotspot owns the entire rectangle. Child label widgets can
            // cover its click target, so paint both text lines directly.
            let content = rect.shrink2(egui::vec2(12., 7.));
            let painter = ui.painter().with_clip_rect(content);
            painter.text(
                content.min,
                egui::Align2::LEFT_TOP,
                name,
                egui::FontId::monospace(10.5),
                FAINT,
            );
            let mut value_layout = egui::text::LayoutJob::simple_singleline(
                value,
                egui::FontId::new(13., egui::FontFamily::Name("Inter SemiBold".into())),
                TEXT,
            );
            value_layout.wrap = egui::text::TextWrapping::truncate_at_width(content.width());
            let value_galley = painter.layout_job(value_layout);
            painter.galley(content.min + egui::vec2(0., 18.), value_galley, TEXT);
            if response
                .on_hover_text(
                    presentation::feature_support(
                        d,
                        feature,
                        &self.readings,
                        &self.editor.snapshot,
                    )
                    .label(),
                )
                .clicked()
            {
                self.open_device(d.id.clone(), section);
            }
        }
        ui.add_space(12.);
        self.readout(ui, d);
    }
    fn readout(&self, ui: &mut egui::Ui, d: &crate::devices::Device) {
        let headset = self.readings.headsets.get(&d.id);
        let battery = headset.and_then(|h| h.battery).or_else(|| {
            self.readings
                .hidpp
                .get(&d.id)
                .and_then(|h| h.battery.as_ref())
                .and_then(|b| b.percent)
        });
        let profile = self
            .editor
            .draft
            .as_ref()
            .map(|p| p.name.clone())
            .unwrap_or_else(|| "None".into());
        let support = presentation::device_support(d, &self.readings, &self.editor.snapshot);
        let mut entries = Vec::new();
        if d.kind == "HEADSET" || battery.is_some() {
            entries.push((
                "BATTERY",
                battery.map(|v| format!("{v}%")).unwrap_or_else(|| {
                    if headset.is_some() {
                        "Unavailable"
                    } else {
                        "Not read"
                    }
                    .into()
                }),
            ));
        }
        if d.kind == "CAMERA" {
            entries.push((
                "CONTROLS",
                self.readings
                    .cameras
                    .get(&d.id)
                    .map(|c| c.len().to_string())
                    .unwrap_or_else(|| "Not read".into()),
            ));
        }
        entries.extend([
            (
                "LINK",
                if d.hidpp.as_ref().is_some_and(|a| a.bluetooth) {
                    "Bluetooth"
                } else if d.kind == "HEADSET" {
                    "Receiver"
                } else {
                    "USB"
                }
                .into(),
            ),
            ("PROFILE", profile),
            ("SUPPORT", support.label().into()),
            ("LAST READ", self.readings.time_label(&d.id)),
        ]);
        let columns = if ui.available_width() < 760. { 3 } else { 5 };
        let available = ui.available_width();
        egui::Frame::new()
            .fill(CHROME)
            .stroke(egui::Stroke::new(1., LINE))
            .corner_radius(12)
            .inner_margin(12)
            .show(ui, |ui| {
                ui.set_width(available - 24.);
                let cell = (available - 24. - (columns - 1) as f32 * 12.) / columns as f32;
                for row in entries.chunks(columns) {
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 12.;
                        for (name, value) in row {
                            ui.allocate_ui_with_layout(
                                egui::vec2(cell, 56.),
                                egui::Layout::top_down(egui::Align::LEFT),
                                |ui| {
                                    ui.set_width(cell);
                                    ui.label(label(*name));
                                    if *name == "SUPPORT" {
                                        widgets::badge(ui, support);
                                    } else {
                                        ui.add(
                                            egui::Label::new(mono(
                                                value,
                                                if cell > 150. { 22. } else { 13. },
                                            ))
                                            .truncate(),
                                        );
                                    }
                                },
                            );
                        }
                    });
                }
            });
    }
}
