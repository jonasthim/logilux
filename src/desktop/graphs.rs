//! Gain guides: interpolated band gains, not a measured frequency response.
use super::*;
pub(super) fn eq(ui: &mut egui::Ui, bands: &[(f32, f32)], height: f32) {
    let width = ui.available_width();
    let (outer, _) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
    let p = ui.painter();
    p.rect_filled(outer, 10, CHROME);
    p.rect_stroke(
        outer,
        10,
        egui::Stroke::new(1., LINE),
        egui::StrokeKind::Inside,
    );
    let r = outer.shrink2(egui::vec2(34., 20.));
    let x =
        |f: f32| r.left() + ((f.max(20.).log10() - 20f32.log10()) / 3.).clamp(0., 1.) * r.width();
    let y = |g: f32| r.center().y - g.clamp(-12., 12.) / 24. * r.height();
    for gain in [-12, -6, 0, 6, 12] {
        let yy = y(gain as f32);
        p.line_segment(
            [egui::pos2(r.left(), yy), egui::pos2(r.right(), yy)],
            egui::Stroke::new(1., LINE),
        );
        p.text(
            egui::pos2(r.left() - 8., yy),
            egui::Align2::RIGHT_CENTER,
            format!("{gain:+}"),
            egui::FontId::monospace(10.),
            FAINT,
        );
    }
    let points: Vec<_> = bands
        .iter()
        .map(|(f, g)| egui::pos2(x(*f), y(*g)))
        .collect();
    for ((f, _), point) in bands.iter().zip(&points) {
        p.line_segment(
            [
                egui::pos2(point.x, r.top()),
                egui::pos2(point.x, r.bottom()),
            ],
            egui::Stroke::new(1., LINE),
        );
        p.text(
            egui::pos2(point.x, outer.bottom() - 9.),
            egui::Align2::CENTER_CENTER,
            if *f >= 1000. {
                format!("{:.1}k", f / 1000.)
            } else {
                format!("{f:.0}")
            },
            egui::FontId::monospace(10.),
            FAINT,
        );
    }
    if !points.is_empty() {
        let mut line = vec![egui::pos2(r.left(), points[0].y)];
        line.extend(&points);
        line.push(egui::pos2(r.right(), points.last().unwrap().y));
        p.add(egui::Shape::line(line, egui::Stroke::new(2., ACCENT)));
        for point in points {
            p.circle_filled(point, 5., CHROME);
            p.circle_stroke(point, 5., egui::Stroke::new(2., ACCENT));
        }
    }
}
