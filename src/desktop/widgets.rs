use super::*;
use egui::{Color32, Pos2, Stroke, Vec2};
#[derive(Clone, Copy)]
pub(super) enum Icon {
    Back,
    Home,
    Profiles,
    Macro,
    Presets,
    Community,
    Settings,
    Headphones,
    Microphone,
    Device,
    Refresh,
    Lighting,
    Assignments,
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
        Icon::Back => ("back", include_str!("../../assets/design/icons/back.svg")),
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
        Icon::Headphones => (
            "headset",
            include_str!("../../assets/design/icons/headset.svg"),
        ),
        Icon::Microphone => ("mic", include_str!("../../assets/design/icons/mic.svg")),
        Icon::Device => (
            "sliders",
            include_str!("../../assets/design/icons/sliders.svg"),
        ),
        Icon::Refresh => (
            "refresh",
            include_str!("../../assets/design/icons/refresh.svg"),
        ),
        Icon::Lighting => ("light", include_str!("../../assets/design/icons/light.svg")),
        Icon::Assignments => (
            "macros",
            include_str!("../../assets/design/icons/macros.svg"),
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
            if matches!(support, Support::Recognised | Support::NotBuilt) {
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
pub(super) fn section(ui: &mut egui::Ui, label: &str) {
    ui.add_space(12.);
    ui.label(title(label, 17.));
    ui.add_space(6.);
}

pub(super) fn profile_picker(
    ui: &mut egui::Ui,
    label: &str,
    profiles: &[Profile],
    selected: Option<uuid::Uuid>,
) -> (egui::Response, Option<uuid::Uuid>) {
    let mut choice = None;
    let response = ui
        .allocate_ui_with_layout(
            egui::vec2(210., 34.),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                egui::ComboBox::from_id_salt("header_profile")
                    .width(210.)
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
pub(super) fn advanced<R>(
    ui: &mut egui::Ui,
    stage: &str,
    body: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::CollapsingResponse<R> {
    egui::CollapsingHeader::new("Advanced")
        .id_salt(("voice_advanced", stage))
        .show(ui, body)
}

#[cfg(test)]
mod tests {
    use super::*;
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
    fn disclosures(
        ctx: &egui::Context,
        events: Vec<egui::Event>,
    ) -> Vec<(egui::Id, egui::Rect, bool)> {
        let mut result = vec![];
        let mut out = ctx.run_ui(
            egui::RawInput {
                events,
                ..Default::default()
            },
            |ui| {
                for names in [
                    ["Noise reduction", "Noise gate"],
                    ["Compressor", "De-esser"],
                    ["De-popper", "Limiter"],
                ] {
                    ui.columns(2, |cols| {
                        for (col, name) in cols.iter_mut().zip(names) {
                            egui::Frame::new().show(col, |ui| {
                                ui.vertical(|ui| {
                                    let r = advanced(ui, name, |ui| {
                                        ui.label("Parameters");
                                    });
                                    result.push((
                                        r.header_response.id,
                                        r.header_response.rect,
                                        r.body_response.is_some(),
                                    ));
                                });
                            });
                        }
                    });
                }
            },
        );
        out.textures_delta.clear();
        result
    }
    fn click(ctx: &egui::Context, rect: egui::Rect) -> Vec<(egui::Id, egui::Rect, bool)> {
        let pos = rect.center();
        disclosures(
            ctx,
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
        )
    }
    #[test]
    fn advanced_voice_disclosures_open_independently() {
        let ctx = egui::Context::default();
        ctx.all_styles_mut(|s| s.animation_time = 0.);
        let first = disclosures(&ctx, vec![]);
        let ids: std::collections::HashSet<_> = first.iter().map(|x| x.0).collect();
        assert_eq!(ids.len(), 6, "effect cards share disclosure state");
        let opened = click(&ctx, first[0].1);
        assert!(opened[0].2);
        assert!(opened[1..].iter().all(|x| !x.2));
        let two = click(&ctx, opened[1].1);
        assert!(two[0].2 && two[1].2);
        assert!(two[2..].iter().all(|x| !x.2));
    }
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
