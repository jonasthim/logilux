//! Original vector product illustrations. No vendor images or textures.
use super::*;
use egui::{Color32, Pos2, Rect, Shape, Stroke, Vec2};
fn ellipse(p: &egui::Painter, c: Pos2, r: Vec2, center: Color32, edge: Color32) {
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(c, center);
    for i in 0..=64 {
        let a = i as f32 / 64. * std::f32::consts::TAU;
        mesh.colored_vertex(c + Vec2::new(a.cos() * r.x, a.sin() * r.y), edge);
    }
    for i in 1..=64 {
        mesh.add_triangle(0, i, i + 1);
    }
    p.add(Shape::mesh(mesh));
}
pub(super) fn draw(ui: &mut egui::Ui, kind: &str, size: Vec2) -> egui::Response {
    draw_tinted(ui, kind, size, None)
}
pub(super) fn draw_tinted(
    ui: &mut egui::Ui,
    kind: &str,
    size: Vec2,
    tint: Option<Color32>,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::hover());
    let p = ui.painter_at(rect);
    let scale = size.x.min(size.y * 1.35);
    let origin = rect.center() - Vec2::new(scale * 0.5, scale * 0.38);
    let pt = |x: f32, y: f32| origin + Vec2::new(x * scale, y * scale);
    let gray = Color32::from_gray;
    ellipse(
        &p,
        pt(0.50, 0.79),
        Vec2::new(scale * 0.29, scale * 0.025),
        gray(0),
        Color32::TRANSPARENT,
    );
    match kind {
        "HEADSET" | "MICROPHONE" | "EARBUDS" => {
            let arch = |offset: f32| -> Vec<Pos2> {
                (0..=72)
                    .map(|i| {
                        let a = std::f32::consts::PI + i as f32 / 72. * std::f32::consts::PI;
                        pt(0.5 + a.cos() * 0.285, 0.39 + a.sin() * 0.29 + offset)
                    })
                    .collect()
            };
            p.add(Shape::line(
                arch(0.006),
                Stroke::new(scale * 0.070, gray(7)),
            ));
            p.add(Shape::line(
                arch(-0.002),
                Stroke::new(scale * 0.057, gray(53)),
            ));
            p.add(Shape::line(
                arch(0.009),
                Stroke::new(scale * 0.047, gray(22)),
            ));
            p.add(Shape::line(
                arch(0.013),
                Stroke::new(scale * 0.025, gray(15)),
            ));
            for (x, y, d) in [(0.22, 0.51, -1.), (0.78, 0.51, 1.)] {
                p.line_segment(
                    [pt(x, 0.36), pt(x + d * 0.006, 0.50)],
                    Stroke::new(scale * 0.026, gray(112)),
                );
                p.line_segment(
                    [pt(x - 0.007, 0.36), pt(x - 0.007, 0.50)],
                    Stroke::new(scale * 0.009, gray(43)),
                );
                ellipse(
                    &p,
                    pt(x - d * 0.025, y + 0.018),
                    Vec2::new(scale * 0.079, scale * 0.155),
                    gray(36),
                    gray(7),
                );
                ellipse(
                    &p,
                    pt(x + d * 0.018, y),
                    Vec2::new(scale * 0.078, scale * 0.138),
                    gray(99),
                    gray(22),
                );
                ellipse(
                    &p,
                    pt(x + d * 0.026, y - 0.004),
                    Vec2::new(scale * 0.063, scale * 0.120),
                    gray(46),
                    gray(13),
                );
                p.add(Shape::ellipse_stroke(
                    pt(x + d * 0.026, y - 0.004),
                    Vec2::new(scale * 0.062, scale * 0.119),
                    Stroke::new(scale * 0.0025, gray(125)),
                ));
                p.text(
                    pt(x + d * 0.026, y - 0.01),
                    egui::Align2::CENTER_CENTER,
                    "G",
                    egui::FontId::proportional(scale * 0.056),
                    gray(175),
                );
                p.circle_filled(pt(x + d * 0.026, y - 0.107), scale * 0.004, gray(85));
                p.circle_filled(pt(x + d * 0.026, y + 0.10), scale * 0.004, gray(85));
            }
            let boom = vec![
                pt(0.20, 0.56),
                pt(0.23, 0.66),
                pt(0.32, 0.73),
                pt(0.44, 0.75),
            ];
            p.add(Shape::line(
                boom.clone(),
                Stroke::new(scale * 0.017, gray(9)),
            ));
            p.add(Shape::line(boom, Stroke::new(scale * 0.007, gray(74))));
            p.rect_filled(
                Rect::from_center_size(pt(0.45, 0.75), Vec2::new(scale * 0.075, scale * 0.027)),
                10,
                gray(15),
            );
        }
        "CAMERA" => {
            p.rect_filled(
                Rect::from_center_size(pt(0.5, 0.65), Vec2::new(scale * 0.32, scale * 0.075)),
                8,
                gray(18),
            );
            p.rect_filled(
                Rect::from_center_size(pt(0.5, 0.59), Vec2::new(scale * 0.13, scale * 0.11)),
                5,
                gray(41),
            );
            let body = Rect::from_center_size(pt(0.5, 0.39), Vec2::new(scale * 0.48, scale * 0.38));
            p.rect_filled(body.expand(2.), 30, gray(73));
            p.rect_filled(body, 28, gray(36));
            for i in 0..20 {
                let x = body.left() + 8. + i as f32 * (body.width() - 16.) / 19.;
                p.line_segment(
                    [
                        Pos2::new(x, body.top() + 20.),
                        Pos2::new(x, body.bottom() - 20.),
                    ],
                    Stroke::new(1., gray(43)),
                );
            }
            ellipse(
                &p,
                pt(0.5, 0.37),
                Vec2::splat(scale * 0.133),
                gray(65),
                gray(4),
            );
            p.circle_stroke(
                pt(0.5, 0.37),
                scale * 0.113,
                Stroke::new(scale * 0.008, gray(107)),
            );
            ellipse(
                &p,
                pt(0.5, 0.37),
                Vec2::splat(scale * 0.090),
                Color32::from_rgb(16, 54, 78),
                gray(0),
            );
            p.circle_stroke(
                pt(0.5, 0.37),
                scale * 0.066,
                Stroke::new(scale * 0.005, Color32::from_rgb(23, 58, 77)),
            );
            p.circle_filled(
                pt(0.48, 0.35),
                scale * 0.022,
                Color32::from_rgba_unmultiplied(101, 167, 198, 70),
            );
            p.circle_filled(
                pt(0.63, 0.50),
                scale * 0.004,
                Color32::from_rgb(188, 220, 210),
            );
            p.text(
                pt(0.5, 0.535),
                egui::Align2::CENTER_CENTER,
                "streamcam",
                egui::FontId::proportional(scale * 0.025),
                gray(162),
            );
        }
        "MOUSE" => {
            ellipse(
                &p,
                pt(0.5, 0.40),
                Vec2::new(scale * 0.18, scale * 0.31),
                gray(64),
                gray(9),
            );
            p.line_segment([pt(0.5, 0.11), pt(0.5, 0.39)], Stroke::new(2., gray(12)));
            p.rect_filled(
                Rect::from_center_size(pt(0.5, 0.23), Vec2::new(scale * 0.026, scale * 0.07)),
                5,
                tint.unwrap_or_else(|| gray(90)),
            );
        }
        "KEYBOARD" => {
            let b = Rect::from_center_size(pt(0.5, 0.4), Vec2::new(scale * 0.8, scale * 0.29));
            p.rect_filled(b, 7, gray(27));
            for row in 0..5 {
                for col in 0..15 {
                    let top = b.min
                        + Vec2::new(
                            scale * (0.012 + col as f32 * 0.052),
                            scale * (0.01 + row as f32 * 0.055),
                        );
                    p.rect_filled(
                        Rect::from_min_size(top, Vec2::splat(scale * 0.043)),
                        2,
                        tint.unwrap_or_else(|| gray(63)),
                    );
                }
            }
        }
        _ => {
            p.circle_stroke(
                rect.center(),
                scale * 0.2,
                Stroke::new(scale * 0.05, gray(65)),
            );
        }
    }
    response
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lighting_preview_contains_the_selected_mouse_and_keyboard_color() {
        let chosen = Color32::from_rgb(233, 45, 177);
        for kind in ["MOUSE", "KEYBOARD"] {
            let ctx = egui::Context::default();
            let mut out = ctx.run_ui(Default::default(), |ui| {
                super::super::devices::illustration(ui, kind, chosen, Vec2::new(300., 240.));
            });
            let shapes = std::mem::take(&mut out.shapes);
            out.textures_delta.clear();
            let primitives = ctx.tessellate(shapes, out.pixels_per_point);
            let has_color = primitives.iter().any(|p| match &p.primitive {
                egui::epaint::Primitive::Mesh(m) => m.vertices.iter().any(|v| v.color == chosen),
                _ => false,
            });
            assert!(has_color, "{kind} preview ignored selected RGB");
        }
    }
}
