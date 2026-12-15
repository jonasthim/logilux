use super::*;
use egui::{Color32, Pos2, Stroke, Vec2};
#[derive(Clone, Copy)]
pub(super) enum Icon {
    Home,
    Profiles,
    Macro,
    Presets,
    Community,
    Settings,
    Search,
    Minimize,
    Maximize,
    Close,
}
pub(super) fn icon_button(
    ui: &mut egui::Ui,
    icon: Icon,
    label: &str,
    selected: bool,
) -> egui::Response {
    let r = ui.add_sized(
        [44., 44.],
        egui::Button::new("")
            .fill(if selected {
                RAISED
            } else {
                Color32::TRANSPARENT
            })
            .corner_radius(10)
            .stroke(Stroke::NONE),
    );
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), label));
    paint_icon(
        ui.painter(),
        r.rect.center(),
        icon,
        if selected {
            ACCENT
        } else if r.hovered() {
            TEXT
        } else {
            MUTED
        },
    );
    r.on_hover_text(label)
}
pub(super) fn paint_icon(p: &egui::Painter, c: Pos2, icon: Icon, color: Color32) {
    let (name, source) = match icon {
        Icon::Home => ("home", include_str!("../../assets/design/icons/home.svg")),
        Icon::Profiles => (
            "profiles",
            include_str!("../../assets/design/icons/profiles.svg"),
        ),
        Icon::Macro => (
            "macros",
            include_str!("../../assets/design/icons/macros.svg"),
        ),
        Icon::Presets => (
            "sliders",
            include_str!("../../assets/design/icons/sliders.svg"),
        ),
        Icon::Community => (
            "catalogue",
            include_str!("../../assets/design/icons/catalogue.svg"),
        ),
        Icon::Settings => (
            "settings",
            include_str!("../../assets/design/icons/settings.svg"),
        ),
        Icon::Search => (
            "search",
            include_str!("../../assets/design/icons/search.svg"),
        ),
        Icon::Minimize => ("min", include_str!("../../assets/design/icons/min.svg")),
        Icon::Maximize => ("max", include_str!("../../assets/design/icons/max.svg")),
        Icon::Close => ("x", include_str!("../../assets/design/icons/x.svg")),
    };
    let key = egui::Id::unique(("svg_icon", name, color));
    let handle = if let Some(h) = p.ctx().data(|d| d.get_temp::<egui::TextureHandle>(key)) {
        h
    } else {
        let source = source.replace(
            "#F4F4F5",
            &format!("#{:02X}{:02X}{:02X}", color.r(), color.g(), color.b()),
        );
        let image = egui_extras::image::load_svg_bytes_with_size(
            source.as_bytes(),
            egui::SizeHint::Width(40),
            &Default::default(),
        )
        .expect("bundled icon renders");
        let texture = p.ctx().load_texture(
            format!("icon-{name}-{color:?}"),
            image,
            egui::TextureOptions::LINEAR,
        );
        p.ctx().data_mut(|d| d.insert_temp(key, texture.clone()));
        texture
    };
    p.image(
        handle.id(),
        egui::Rect::from_center_size(c, Vec2::splat(20.)),
        egui::Rect::from_min_max(Pos2::ZERO, Pos2::new(1., 1.)),
        Color32::WHITE,
    );
}
pub(super) fn small_icon(ui: &mut egui::Ui, icon: Icon, name: &str) -> egui::Response {
    let response = ui.add_sized(
        [32., 32.],
        egui::Button::new("")
            .fill(Color32::TRANSPARENT)
            .stroke(Stroke::NONE),
    );
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), name));
    paint_icon(
        ui.painter(),
        response.rect.center(),
        icon,
        if response.hovered() { TEXT } else { MUTED },
    );
    response.on_hover_text(name)
}
pub(super) fn badge(ui: &mut egui::Ui, support: super::presentation::Support) -> egui::Response {
    use super::presentation::Support;
    let (text, fill) = match support {
        Support::VerifiedRead => (OK, VERIFIED_BG),
        Support::Implemented => (TEXT, RAISED),
        Support::SavedOnly => (CAUTION, CAUTION_BG),
        _ => (FAINT, Color32::TRANSPARENT),
    };
    egui::Frame::new()
        .fill(fill)
        .corner_radius(6)
        .inner_margin(egui::Margin::symmetric(7, 3))
        .stroke(
            if matches!(
                support,
                Support::Recognised | Support::Detected | Support::NotBuilt
            ) {
                Stroke::new(1., LINE_STRONG)
            } else {
                Stroke::NONE
            },
        )
        .show(ui, |ui| {
            ui.add(egui::Label::new(title(support.label(), 11.).color(text)).truncate())
        })
        .inner
        .on_hover_text(support.label())
}
pub(super) fn primary(label: &str) -> egui::Button<'_> {
    egui::Button::new(egui::RichText::new(label).color(ACCENT_INK)).fill(ACCENT)
}
pub(super) fn profile_picker(
    ui: &mut egui::Ui,
    label: &str,
    profiles: &[Profile],
    selected: Option<uuid::Uuid>,
) -> (egui::Response, Option<uuid::Uuid>) {
    let mut choice = None;
    let width = ui.available_width().min(210.);
    let response = ui
        .allocate_ui_with_layout(
            egui::vec2(width, 34.),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                egui::ComboBox::from_id_salt("header_profile")
                    .width(width)
                    .truncate()
                    .selected_text(label)
                    .show_ui(ui, |ui| {
                        ui.set_max_width(360.);
                        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
                        for p in profiles {
                            if ui
                                .selectable_label(selected == Some(p.id), &p.name)
                                .clicked()
                            {
                                choice = Some(p.id);
                            }
                        }
                    })
                    .response
            },
        )
        .inner;
    (response, choice)
}
pub(super) fn segmented<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    value: &mut T,
    choices: &[(T, &str)],
) -> bool {
    let mut changed = false;
    egui::Frame::new()
        .fill(CHROME)
        .stroke(Stroke::new(1., LINE))
        .corner_radius(10)
        .inner_margin(3)
        .show(ui, |ui| {
            ui.spacing_mut().interact_size.y = 26.;
            ui.spacing_mut().button_padding = egui::vec2(10., 4.);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.;
                for (choice, text) in choices {
                    let response = ui.add_sized(
                        [44., 26.],
                        egui::Button::new(*text)
                            .fill(if *choice == *value {
                                HOVER
                            } else {
                                Color32::TRANSPARENT
                            })
                            .stroke(Stroke::NONE)
                            .corner_radius(7),
                    );
                    if response.clicked() {
                        changed |= *value != *choice;
                        *value = *choice;
                    }
                }
            });
        });
    changed
}
pub(super) fn focus(ui: &egui::Ui, r: &egui::Response) {
    if r.has_focus() {
        ui.painter().rect_stroke(
            r.rect.expand(2.),
            11,
            Stroke::new(2., ACCENT),
            egui::StrokeKind::Outside,
        );
    }
}
pub(super) fn row(
    ui: &mut egui::Ui,
    text: impl Into<String>,
    selected: bool,
    height: f32,
) -> egui::Response {
    let text = text.into();
    let r = ui.add_sized(
        [ui.available_width(), height],
        egui::Button::new("")
            .fill(if selected {
                RAISED
            } else {
                Color32::TRANSPARENT
            })
            .stroke(Stroke::NONE)
            .corner_radius(8),
    );
    r.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), selected, &text)
    });
    let p = ui.painter().with_clip_rect(r.rect.shrink(8.));
    let x = r.rect.left() + 12.;
    if let Some((head, sub)) = text.split_once('\n') {
        p.text(
            Pos2::new(x, r.rect.center().y - 8.),
            egui::Align2::LEFT_CENTER,
            head,
            egui::FontId::proportional(13.),
            TEXT,
        );
        p.text(
            Pos2::new(x, r.rect.center().y + 10.),
            egui::Align2::LEFT_CENTER,
            sub,
            egui::FontId::proportional(11.),
            MUTED,
        );
    } else {
        p.text(
            Pos2::new(x, r.rect.center().y),
            egui::Align2::LEFT_CENTER,
            text,
            egui::FontId::proportional(13.),
            TEXT,
        );
    }
    focus(ui, &r);
    r
}
pub(super) fn toggle(ui: &mut egui::Ui, value: &mut bool, text: &str) -> egui::Response {
    toggle_button(ui, value, text, false)
}

pub(super) fn state_toggle(ui: &mut egui::Ui, value: &mut bool, label: &str) -> egui::Response {
    toggle_button(ui, value, label, true)
}

fn toggle_button(
    ui: &mut egui::Ui,
    value: &mut bool,
    label: &str,
    show_state: bool,
) -> egui::Response {
    let width_label = if show_state { "Off" } else { label };
    let w = ui
        .painter()
        .layout_no_wrap(width_label.into(), egui::FontId::proportional(13.), TEXT)
        .size()
        .x
        + 44.;
    let mut r = ui.add_sized(
        [w, 24.],
        egui::Button::new("")
            .fill(Color32::TRANSPARENT)
            .stroke(Stroke::NONE),
    );
    if r.clicked() {
        *value = !*value;
        r.mark_changed();
    }
    r.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::CheckBox, ui.is_enabled(), *value, label)
    });
    let track = egui::Rect::from_center_size(
        Pos2::new(r.rect.left() + 16., r.rect.center().y),
        Vec2::new(32., 18.),
    );
    ui.painter()
        .rect_filled(track, 9, if *value { ACCENT } else { LINE_STRONG });
    ui.painter().circle_filled(
        Pos2::new(
            if *value {
                track.right() - 9.
            } else {
                track.left() + 9.
            },
            track.center().y,
        ),
        6.,
        if *value { ACCENT_INK } else { TEXT },
    );
    ui.painter().text(
        Pos2::new(track.right() + 8., track.center().y),
        egui::Align2::LEFT_CENTER,
        if show_state {
            if *value { "On" } else { "Off" }
        } else {
            label
        },
        egui::FontId::proportional(13.),
        TEXT,
    );
    focus(ui, &r);
    r
}
pub(super) fn value_slider<T: egui::emath::Numeric>(
    ui: &mut egui::Ui,
    value: &mut T,
    range: std::ops::RangeInclusive<T>,
    suffix: &str,
    log: bool,
) -> bool {
    value_slider_step(ui, value, range, suffix, log, None)
}
pub(super) fn value_slider_step<T: egui::emath::Numeric>(
    ui: &mut egui::Ui,
    value: &mut T,
    range: std::ops::RangeInclusive<T>,
    suffix: &str,
    log: bool,
    step: Option<f64>,
) -> bool {
    let value_range = range.clone();
    slider_with_value(ui, value, range, log, step, |ui, value| {
        ui.add(
            egui::DragValue::new(value)
                .range(value_range)
                .suffix(suffix),
        )
        .changed()
    })
}

pub(super) fn dpi_slider(ui: &mut egui::Ui, dpi: &mut u16, values: &[u16]) -> bool {
    let Ok(mut index) = values.binary_search(dpi) else {
        let nearest = nearest_dpi(values, *dpi);
        ui.label(format!("{dpi} DPI unavailable"));
        if ui.button(format!("Use {nearest} DPI")).clicked() {
            *dpi = nearest;
            return true;
        }
        return false;
    };
    if values.len() == 1 {
        ui.label(format!("{dpi} DPI"));
        return false;
    }
    let range = 0..=values.len() - 1;
    let changed = slider_with_value(ui, &mut index, range.clone(), false, None, |ui, index| {
        ui.add(
            egui::DragValue::new(index)
                .range(range.clone())
                .suffix(" DPI")
                .custom_formatter(|index, _| values[index.round() as usize].to_string())
                .custom_parser(|text| {
                    text.parse::<u16>()
                        .ok()
                        .and_then(|dpi| values.binary_search(&dpi).ok())
                        .map(|index| index as f64)
                }),
        )
        .changed()
    });
    if changed {
        *dpi = values[index];
    }
    changed
}

pub(super) fn nearest_dpi(values: &[u16], dpi: u16) -> u16 {
    let index = values.partition_point(|value| *value < dpi);
    match (
        index.checked_sub(1).map(|lower| values[lower]),
        values.get(index),
    ) {
        (Some(lower), Some(&upper)) if lower.abs_diff(dpi) <= upper.abs_diff(dpi) => lower,
        (_, Some(&upper)) => upper,
        (Some(lower), None) => lower,
        (None, None) => dpi,
    }
}

fn slider_with_value<T: egui::emath::Numeric>(
    ui: &mut egui::Ui,
    value: &mut T,
    range: std::ops::RangeInclusive<T>,
    log: bool,
    step: Option<f64>,
    edit_value: impl FnOnce(&mut egui::Ui, &mut T) -> bool,
) -> bool {
    ui.horizontal(|ui| {
        let response = ui
            .scope(|ui| {
                ui.spacing_mut().interact_size.y = 17.5;
                ui.spacing_mut().slider_width = ui
                    .spacing()
                    .slider_width
                    .min((ui.available_width() - 86.).max(60.));
                let v = ui.visuals_mut();
                v.widgets.inactive.fg_stroke = Stroke::NONE;
                v.widgets.hovered.fg_stroke = Stroke::NONE;
                v.widgets.active.fg_stroke = Stroke::NONE;
                let slider = egui::Slider::new(value, range.clone())
                    .show_value(false)
                    .logarithmic(log);
                ui.add(if let Some(step) = step {
                    slider.step_by(step)
                } else {
                    slider
                })
            })
            .inner;
        let min = range.start().to_f64();
        let max = range.end().to_f64();
        let current = value.to_f64();
        let t = if max <= min {
            0.
        } else if log && min > 0. {
            (current.ln() - min.ln()) / (max.ln() - min.ln())
        } else {
            (current - min) / (max - min)
        }
        .clamp(0., 1.) as f32;
        let r = response.rect;
        let left = r.left() + 7.;
        let right = r.right() - 7.;
        let y = r.center().y;
        let x = egui::lerp(left..=right, t);
        let p = ui.painter();
        p.rect_filled(
            egui::Rect::from_min_max(Pos2::new(left, y - 2.), Pos2::new(right, y + 2.)),
            2,
            LINE_STRONG,
        );
        p.rect_filled(
            egui::Rect::from_min_max(Pos2::new(left, y - 2.), Pos2::new(x, y + 2.)),
            2,
            ACCENT,
        );
        p.circle_filled(Pos2::new(x, y), 7., TEXT);
        focus(ui, &response);
        edit_value(ui, value) || response.changed()
    })
    .inner
}

pub(super) fn action(ui: &mut egui::Ui, enabled: bool, text: &str) -> egui::Response {
    ui.add_enabled(
        enabled,
        if enabled {
            primary(text)
        } else {
            egui::Button::new(text)
                .fill(Color32::TRANSPARENT)
                .stroke(Stroke::NONE)
        },
    )
}

pub(super) fn meter(ui: &mut egui::Ui, peak: f32) {
    let (r, response) = ui.allocate_exact_size(Vec2::new(160., 14.), egui::Sense::hover());
    for i in 0..32 {
        let x = r.left() + i as f32 * 5.;
        let active = (i as f32 + 1.) / 32. <= peak.clamp(0., 1.);
        let color = if !active {
            LINE_STRONG
        } else if i > 27 {
            CAUTION
        } else {
            ACCENT
        };
        ui.painter().rect_filled(
            egui::Rect::from_min_size(Pos2::new(x, r.top()), Vec2::new(3., 14.)),
            1,
            color,
        );
    }
    response.on_hover_text(format!("Peak {:.3}", peak));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn profile_picker_fits_the_header_when_both_audio_stop_controls_need_room() {
        let ctx = egui::Context::default();
        configure(&ctx);
        let profile = Profile::new(&"W".repeat(80)).unwrap();
        let mut geometry = None;
        let mut output = ctx.run_ui(Default::default(), |ui| {
            ui.allocate_ui_with_layout(
                egui::vec2(160., 36.),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    let bounds = ui.max_rect();
                    let (picker, _) = profile_picker(
                        ui,
                        &profile.name,
                        std::slice::from_ref(&profile),
                        Some(profile.id),
                    );
                    geometry = Some((bounds, picker.rect));
                },
            );
        });
        output.textures_delta.clear();
        let (bounds, picker) = geometry.unwrap();
        assert!(bounds.contains_rect(picker), "{bounds:?} {picker:?}");
    }
    #[test]
    fn long_profile_name_leaves_the_stop_action_inside_its_header_space() {
        let ctx = egui::Context::default();
        configure(&ctx);
        let p = Profile::new(&"W".repeat(80)).unwrap();
        for _ in 0..2 {
            let mut geometry = None;
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(940., 640.),
                    )),
                    ..Default::default()
                },
                |ui| {
                    ui.allocate_ui_with_layout(
                        egui::vec2(400., 44.),
                        egui::Layout::right_to_left(egui::Align::Center),
                        |ui| {
                            let bounds = ui.max_rect();
                            let (picker, _) =
                                profile_picker(ui, &p.name, std::slice::from_ref(&p), Some(p.id));
                            let stop = ui.button("Stop mic");
                            geometry = Some((bounds, picker.rect, stop.rect));
                        },
                    );
                },
            );
            out.textures_delta.clear();
            let (bounds, picker, stop) = geometry.unwrap();
            assert!(
                bounds.contains_rect(stop),
                "Stop hidden by profile: {stop:?} outside {bounds:?}"
            );
            assert!(
                picker.width() <= 211.,
                "profile picker expanded to {}",
                picker.width()
            );
        }
    }
    #[test]
    fn advanced_voice_strip_selects_one_stage_at_a_time() {
        let ctx = egui::Context::default();
        let mut selected = None;
        let draw = |events: Vec<egui::Event>, selected: &mut Option<usize>| {
            let mut rects = vec![];
            let mut out = ctx.run_ui(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ui| {
                    for i in 0..6 {
                        rects.push(super::super::voice_effects::more(ui, i, selected).rect);
                    }
                },
            );
            out.textures_delta.clear();
            rects
        };
        let rects = draw(vec![], &mut selected);
        for (i, expected) in [(0, Some(0)), (1, Some(1)), (1, None), (5, Some(5))] {
            let pos = rects[i].center();
            draw(
                vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        modifiers: egui::Modifiers::NONE,
                    },
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed: false,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
                &mut selected,
            );
            assert_eq!(selected, expected);
        }
        assert_eq!(selected, Some(5));
    }
}
