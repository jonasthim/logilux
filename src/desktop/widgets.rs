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
            .corner_radius(10),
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
    let s = Stroke::new(1.7, color);
    let pt = |x: f32, y: f32| c + Vec2::new(x, y);
    let line = |points: &[(f32, f32)]| {
        p.add(egui::Shape::line(
            points.iter().map(|(x, y)| pt(*x, *y)).collect(),
            s,
        ));
    };
    match icon {
        Icon::Back => {
            line(&[(7., 0.), (-8., 0.), (-2., -6.)]);
            line(&[(-8., 0.), (-2., 6.)]);
        }
        Icon::Home => {
            line(&[(-10., -1.), (0., -10.), (10., -1.)]);
            line(&[
                (-7., -4.),
                (-7., 9.),
                (-2., 9.),
                (-2., 3.),
                (3., 3.),
                (3., 9.),
                (8., 9.),
                (8., -4.),
            ]);
        }
        Icon::Profiles => {
            line(&[
                (-10., 8.),
                (-10., -7.),
                (-3., -7.),
                (0., -3.),
                (10., -3.),
                (10., 8.),
                (-10., 8.),
            ]);
        }
        Icon::Macro | Icon::Assignments => {
            p.rect_stroke(
                egui::Rect::from_center_size(c, Vec2::new(23., 17.)),
                3,
                s,
                egui::StrokeKind::Inside,
            );
            for y in [-4., 1.] {
                for x in [-7., -2., 3., 8.] {
                    p.circle_filled(pt(x, y), 1., color);
                }
            }
            line(&[(-5., 5.), (6., 5.)]);
        }
        Icon::Headphones => {
            let points = (0..=24)
                .map(|i| {
                    let a = std::f32::consts::PI + i as f32 / 24. * std::f32::consts::PI;
                    pt(a.cos() * 9., a.sin() * 10. - 1.)
                })
                .collect();
            p.add(egui::Shape::line(points, s));
            for x in [-8., 8.] {
                p.rect_stroke(
                    egui::Rect::from_center_size(pt(x, 4.), Vec2::new(5., 11.)),
                    2,
                    s,
                    egui::StrokeKind::Inside,
                );
            }
        }
        Icon::Microphone => {
            p.rect_stroke(
                egui::Rect::from_center_size(pt(0., -3.), Vec2::new(9., 17.)),
                5,
                s,
                egui::StrokeKind::Inside,
            );
            line(&[
                (-8., 0.),
                (-8., 4.),
                (-5., 8.),
                (5., 8.),
                (8., 4.),
                (8., 0.),
            ]);
            line(&[(0., 8.), (0., 12.)]);
            line(&[(-4., 12.), (4., 12.)]);
        }
        Icon::Settings => {
            p.circle_stroke(c, 7., s);
            p.circle_stroke(c, 2.5, s);
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::TAU / 8.;
                p.line_segment(
                    [
                        pt(a.cos() * 8., a.sin() * 8.),
                        pt(a.cos() * 11., a.sin() * 11.),
                    ],
                    s,
                );
            }
        }
        Icon::Community => {
            p.circle_stroke(c, 10., s);
            p.add(egui::Shape::ellipse_stroke(c, Vec2::new(4.5, 10.), s));
            line(&[(-9., -3.), (9., -3.)]);
            line(&[(-9., 3.), (9., 3.)]);
        }
        Icon::Refresh => {
            let points = (0..=26)
                .map(|i| {
                    let a = 0.5 + i as f32 / 26. * 5.2;
                    pt(a.cos() * 9., a.sin() * 9.)
                })
                .collect();
            p.add(egui::Shape::line(points, s));
            line(&[(9., -6.), (9., -10.), (5., -10.)]);
        }
        Icon::Lighting => line(&[
            (2., -12.),
            (-8., 2.),
            (0., 2.),
            (-2., 12.),
            (9., -3.),
            (1., -3.),
            (2., -12.),
        ]),
        Icon::Presets | Icon::Device => {
            for (x, y) in [(-8., -4.), (0., 5.), (8., -1.)] {
                line(&[(x, -10.), (x, 10.)]);
                p.circle_filled(pt(x, y), 3., color);
            }
        }
    }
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
                    .selected_text(format!("Profile: {label}"))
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
