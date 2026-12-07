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
    for ((f, _), point) in bands.iter().zip(&points).filter(|_| bands.len() < 16) {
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
        for point in points.into_iter().filter(|_| bands.len() < 16) {
            p.circle_filled(point, 5., CHROME);
            p.circle_stroke(point, 5., egui::Stroke::new(2., ACCENT));
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn microphone_curve_uses_filter_parameters_and_high_pass() {
        let mut s = crate::dsp::bluevoice::presets()[0].settings.clone();
        s.high_pass_filter.enabled = false;
        s.multi_band_eq.enabled = false;
        assert!(voice_response(&s).iter().all(|(_, db)| db.abs() < 0.001));
        s.high_pass_filter.enabled = true;
        s.high_pass_filter.frequency = 100.;
        let curve = voice_response(&s);
        assert!(curve.first().unwrap().1 < -12.);
        assert!(curve.last().unwrap().1.abs() < 0.1);
        s.high_pass_filter.enabled = false;
        s.multi_band_eq.enabled = true;
        s.multi_band_eq.low_band_filter.gain = 6.;
        s.multi_band_eq.low_band_filter.frequency = 100.;
        s.multi_band_eq.mid_band_filter.gain = 0.;
        s.multi_band_eq.high_band_filter.gain = 0.;
        let curve = voice_response(&s);
        let nearest = curve
            .iter()
            .min_by(|a, b| (a.0 - 100.).abs().total_cmp(&(b.0 - 100.).abs()))
            .unwrap();
        assert!((nearest.1 - 6.).abs() < 0.1);
    }
}
/// Calculated 48 kHz response of the draft's high-pass and three peaking filters.
pub(super) fn voice_response(s: &crate::dsp::bluevoice::BlueVoiceSettings) -> Vec<(f32, f32)> {
    fn magnitude(b: [f64; 3], a: [f64; 3], w: f64) -> f64 {
        let norm = |c: [f64; 3]| {
            let re = c[0] + c[1] * w.cos() + c[2] * (2. * w).cos();
            let im = -c[1] * w.sin() - c[2] * (2. * w).sin();
            re * re + im * im
        };
        (norm(b) / norm(a)).max(1e-20).sqrt()
    }
    (0..=180)
        .map(|i| {
            let f = 20. * 10f64.powf(f64::from(i) / 60.);
            let w = std::f64::consts::TAU * f / 48000.;
            let mut m = 1.;
            if s.high_pass_filter.enabled {
                let k =
                    (std::f64::consts::PI * f64::from(s.high_pass_filter.frequency) / 48000.).tan();
                let b = 1. / (1. + k);
                m *= magnitude([b, -b, 0.], [1., (k - 1.) / (1. + k), 0.], w);
            }
            if s.multi_band_eq.enabled {
                for band in [
                    &s.multi_band_eq.low_band_filter,
                    &s.multi_band_eq.mid_band_filter,
                    &s.multi_band_eq.high_band_filter,
                ] {
                    let angle = std::f64::consts::TAU * f64::from(band.frequency) / 48000.;
                    let amp = 10f64.powf(f64::from(band.gain) / 40.);
                    let alpha = angle.sin() / (2. * f64::from(band.q));
                    m *= magnitude(
                        [1. + alpha * amp, -2. * angle.cos(), 1. - alpha * amp],
                        [1. + alpha / amp, -2. * angle.cos(), 1. - alpha / amp],
                        w,
                    );
                }
            }
            (f as f32, (20. * m.log10()) as f32)
        })
        .collect()
}
