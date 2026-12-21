//! Gain guides: interpolated band gains, not a measured frequency response.
use super::*;
pub(super) fn eq(ui: &mut egui::Ui, bands: &[(f32, f32)], height: f32) {
    let width = ui.available_width();
    let (outer, _) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
    draw_eq(ui, bands, outer, 12);
}
/// Fixed frequencies; dragging edits only the draft gain, in0.1dB steps.
pub(super) fn playback_eq(ui: &mut egui::Ui, gains: &mut [f32; 10], height: f32) -> egui::Response {
    let (outer, mut response) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), height),
        egui::Sense::hover(),
    );
    let r = outer.shrink2(egui::vec2(34., 20.));
    let plot_id = ui.make_persistent_id("playback-eq-handles");
    let mut focused = None;
    for (index, (frequency, gain)) in crate::dsp::FREQUENCIES
        .iter()
        .zip(gains.iter_mut())
        .enumerate()
    {
        let x = r.left() + ((*frequency as f32 / 20.).log10() / 3.) * r.width();
        let point = egui::pos2(x, r.center().y - *gain / 24. * r.height());
        let handle = ui.interact(
            egui::Rect::from_center_size(point, egui::vec2(22., 28.)),
            plot_id.with(index),
            egui::Sense::drag(),
        );
        let start_id = handle.id.with("drag-start-gain");
        if handle.drag_started_by(egui::PointerButton::Primary)
            && let Some(origin) = ui.input(|input| input.pointer.press_origin())
        {
            let origin = ui
                .ctx()
                .layer_transform_from_global(handle.layer_id)
                .map_or(origin, |transform| transform * origin);
            ui.ctx()
                .data_mut(|data| data.insert_temp(start_id, (*gain, origin)));
            handle.request_focus();
        }
        let previous = *gain;
        if handle.enabled()
            && (handle.dragged_by(egui::PointerButton::Primary)
                || handle.drag_stopped_by(egui::PointerButton::Primary))
            && let Some(position) = handle.interact_pointer_pos()
            && let Some((start, origin)) = ui
                .ctx()
                .data(|data| data.get_temp::<(f32, egui::Pos2)>(start_id))
        {
            let delta = position.y - origin.y;
            *gain = if delta == 0. {
                start
            } else {
                ((start - delta * 24. / r.height()).clamp(-12., 12.) * 10.).round() / 10.
            };
        }
        if handle.has_focus() && handle.enabled() {
            let step = ui.input_mut(|input| {
                f32::from(input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp))
                    - f32::from(input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown))
            });
            if step != 0. {
                *gain = ((*gain * 10.).round() + step).clamp(-120., 120.) / 10.;
            }
            focused = Some(egui::pos2(x, r.center().y - *gain / 24. * r.height()));
        }
        if *gain != previous {
            response.mark_changed();
        }
        handle.widget_info(|| {
            egui::WidgetInfo::slider(
                handle.enabled(),
                f64::from(*gain),
                format!("{frequency} Hz gain in dB"),
            )
        });
        handle.on_hover_cursor(egui::CursorIcon::ResizeVertical).on_hover_text(format!("{frequency} Hz · {gain:+.1} dB\nDrag vertically or use Up/Down. Frequencies stay fixed."));
    }
    let bands = crate::dsp::FREQUENCIES
        .iter()
        .zip(gains.iter())
        .map(|(f, g)| (*f as f32, *g))
        .collect::<Vec<_>>();
    draw_eq(ui, &bands, outer, 12);
    if let Some(point) = focused {
        ui.painter()
            .circle_stroke(point, 9., egui::Stroke::new(1., TEXT));
    }
    response
}
pub(super) fn parametric_onboard_eq(
    ui: &mut egui::Ui,
    bands: &mut [crate::model::OnboardParametricBand; 10],
    height: f32,
) {
    let (outer, _) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), height),
        egui::Sense::hover(),
    );
    let r = outer.shrink2(egui::vec2(34., 20.));
    let plot_id = ui.make_persistent_id("onboard-parametric-eq-handles");
    let position = |band: crate::model::OnboardParametricBand| {
        egui::pos2(
            r.left() + (f32::from(band.frequency_hz) / 20.).log10() / 3. * r.width(),
            r.center().y - f32::from(band.gain_steps) / 240. * r.height(),
        )
    };
    let mut focused = None;
    for (index, band) in bands.iter_mut().enumerate() {
        let mut handle = ui.interact(
            egui::Rect::from_center_size(position(*band), egui::vec2(22., 28.)),
            plot_id.with(index),
            egui::Sense::drag(),
        );
        let start_id = handle.id.with("drag-start-band");
        let previous = *band;
        if handle.drag_started_by(egui::PointerButton::Primary)
            && let Some(origin) = ui.input(|input| input.pointer.press_origin())
        {
            let origin = ui
                .ctx()
                .layer_transform_from_global(handle.layer_id)
                .map_or(origin, |transform| transform * origin);
            ui.ctx()
                .data_mut(|data| data.insert_temp(start_id, (*band, origin)));
            handle.request_focus();
        }
        if handle.enabled()
            && (handle.dragged_by(egui::PointerButton::Primary)
                || handle.drag_stopped_by(egui::PointerButton::Primary))
            && let Some(pointer) = handle.interact_pointer_pos()
            && let Some((start, origin)) = ui.ctx().data(|data| {
                data.get_temp::<(crate::model::OnboardParametricBand, egui::Pos2)>(start_id)
            })
        {
            let delta = pointer - origin;
            band.frequency_hz = (f32::from(start.frequency_hz)
                * 10f32.powf(delta.x / r.width() * 3.))
            .round()
            .clamp(20., 20000.) as u16;
            band.gain_steps = (f32::from(start.gain_steps) - delta.y * 240. / r.height())
                .round()
                .clamp(-120., 120.) as i16;
        }
        if handle.has_focus() && handle.enabled() {
            let step = ui.input_mut(|input| {
                i16::from(input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp))
                    - i16::from(input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown))
            });
            band.gain_steps = (band.gain_steps + step).clamp(-120, 120);
            focused = Some(position(*band));
        }
        if *band != previous {
            handle.mark_changed();
        }
        handle.widget_info(|| {
            egui::WidgetInfo::slider(
                handle.enabled(),
                f64::from(band.gain_steps) / 20.,
                format!("Band {}, {} Hz gain in dB", index + 1, band.frequency_hz),
            )
        });
        handle.on_hover_text(format!(
            "{} Hz · {:+.2} dB · Q {:.3}\nDrag to adjust frequency or gain; Up/Down adjusts gain.",
            band.frequency_hz,
            f32::from(band.gain_steps) / 20.,
            f32::from(band.q_steps) / 32.
        ));
    }
    let mut points = bands
        .iter()
        .map(|band| {
            (
                f32::from(band.frequency_hz),
                f32::from(band.gain_steps) / 20.,
            )
        })
        .collect::<Vec<_>>();
    points.sort_by(|a, b| a.0.total_cmp(&b.0));
    draw_eq(ui, &points, outer, 6);
    if let Some(point) = focused {
        ui.painter()
            .circle_stroke(point, 9., egui::Stroke::new(1., TEXT));
    }
}

fn draw_eq(ui: &egui::Ui, bands: &[(f32, f32)], outer: egui::Rect, gain_limit: i32) {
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
    let limit = gain_limit as f32;
    let y = |g: f32| r.center().y - g.clamp(-limit, limit) / (2. * limit) * r.height();
    for gain in [-gain_limit, -gain_limit / 2, 0, gain_limit / 2, gain_limit] {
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
#[cfg(test)]
mod tests {
    use super::*;
    fn playback_frame(
        ctx: &egui::Context,
        width: f32,
        gains: &mut [f32; 10],
        events: Vec<egui::Event>,
        enabled: bool,
    ) -> (egui::Rect, bool) {
        let mut result = None;
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(width, 640.),
                )),
                events,
                ..Default::default()
            },
            |ui| {
                ui.add_enabled_ui(enabled, |ui| {
                    let response = playback_eq(ui, gains, 240.);
                    result = Some((response.rect, response.changed()));
                });
            },
        );
        output.textures_delta.clear();
        result.unwrap()
    }
    fn button(pos: egui::Pos2, button: egui::PointerButton, pressed: bool) -> Vec<egui::Event> {
        vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton {
                pos,
                button,
                pressed,
                modifiers: Default::default(),
            },
        ]
    }
    #[test]
    fn parametric_handles_expose_each_band_and_gain_to_accessibility() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut bands = std::array::from_fn(|index| crate::model::OnboardParametricBand {
            frequency_hz: 100 * (index as u16 + 1),
            gain_steps: index as i16 * 3,
            q_steps: 32,
        });
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(940., 640.),
                )),
                ..Default::default()
            },
            |ui| parametric_onboard_eq(ui, &mut bands, 240.),
        );
        output.textures_delta.clear();
        let nodes = output.platform_output.accesskit_update.unwrap().nodes;
        for (index, band) in bands.iter().enumerate() {
            let label = format!("Band {}, {} Hz gain in dB", index + 1, band.frequency_hz);
            let node = nodes
                .iter()
                .find(|(_, node)| node.label() == Some(label.as_str()))
                .unwrap();
            assert_eq!(node.1.role(), egui::Role::Slider);
            assert_eq!(
                node.1.numeric_value(),
                Some(f64::from(band.gain_steps) / 20.)
            );
        }
    }

    #[test]
    fn playback_handles_drag_one_fixed_band_and_clamp_at_both_window_sizes() {
        for width in [1280., 940.] {
            let ctx = egui::Context::default();
            configure(&ctx);
            let mut gains = [0.; 10];
            let (outer, _) = playback_frame(&ctx, width, &mut gains, vec![], true);
            let r = outer.shrink2(egui::vec2(34., 20.));
            // The 500Hz fixed band is between 100Hz and1kHz on a log axis.
            let start = egui::pos2(
                r.left() + (500f32 / 20.).log10() / 3. * r.width(),
                r.center().y,
            );
            assert!(
                !playback_frame(
                    &ctx,
                    width,
                    &mut gains,
                    button(start, egui::PointerButton::Primary, true),
                    true
                )
                .1
            );
            let raised = start + egui::vec2(90., -50.);
            assert!(
                playback_frame(
                    &ctx,
                    width,
                    &mut gains,
                    vec![egui::Event::PointerMoved(raised)],
                    true
                )
                .1
            );
            assert_eq!(gains, [0., 0., 0., 0., 6., 0., 0., 0., 0., 0.]);
            playback_frame(
                &ctx,
                width,
                &mut gains,
                vec![egui::Event::PointerMoved(start + egui::vec2(0., -400.))],
                true,
            );
            assert_eq!(gains[4], 12.);
            playback_frame(
                &ctx,
                width,
                &mut gains,
                vec![egui::Event::PointerMoved(start + egui::vec2(0., 400.))],
                true,
            );
            assert_eq!(gains[4], -12.);
            playback_frame(
                &ctx,
                width,
                &mut gains,
                button(
                    start + egui::vec2(0., 400.),
                    egui::PointerButton::Primary,
                    false,
                ),
                true,
            );
            assert_eq!(gains.iter().filter(|gain| **gain != 0.).count(), 1);
        }
    }
    #[test]
    fn playback_plot_ignores_secondary_drag_and_disabled_input() {
        for (enabled, pointer) in [
            (true, egui::PointerButton::Secondary),
            (false, egui::PointerButton::Primary),
        ] {
            let ctx = egui::Context::default();
            let mut gains = [0.; 10];
            let (outer, _) = playback_frame(&ctx, 940., &mut gains, vec![], enabled);
            let r = outer.shrink2(egui::vec2(34., 20.));
            let start = egui::pos2(
                r.left() + (500f32 / 20.).log10() / 3. * r.width(),
                r.center().y,
            );
            playback_frame(
                &ctx,
                940.,
                &mut gains,
                button(start, pointer, true),
                enabled,
            );
            assert!(
                !playback_frame(
                    &ctx,
                    940.,
                    &mut gains,
                    vec![egui::Event::PointerMoved(start + egui::vec2(0., -50.))],
                    enabled
                )
                .1
            );
            assert_eq!(gains, [0.; 10]);
        }
    }
    #[test]
    fn playback_drag_applies_final_position_when_motion_and_release_share_a_frame() {
        let ctx = egui::Context::default();
        let mut gains = [0.; 10];
        let (outer, _) = playback_frame(&ctx, 940., &mut gains, vec![], true);
        let r = outer.shrink2(egui::vec2(34., 20.));
        let start = egui::pos2(
            r.left() + (500f32 / 20.).log10() / 3. * r.width(),
            r.center().y,
        );
        playback_frame(
            &ctx,
            940.,
            &mut gains,
            button(start, egui::PointerButton::Primary, true),
            true,
        );
        playback_frame(
            &ctx,
            940.,
            &mut gains,
            vec![egui::Event::PointerMoved(start - egui::vec2(0., 25.))],
            true,
        );
        assert_eq!(gains[4], 3.);
        let end = start - egui::vec2(0., 50.);
        assert!(
            playback_frame(
                &ctx,
                940.,
                &mut gains,
                button(end, egui::PointerButton::Primary, false),
                true
            )
            .1
        );
        assert_eq!(gains, [0., 0., 0., 0., 6., 0., 0., 0., 0., 0.]);
    }
    #[test]
    fn focused_handle_preserves_precise_gain_until_vertical_or_keyboard_edit() {
        let ctx = egui::Context::default();
        let mut gains = [0.; 10];
        gains[4] = 0.25;
        let (outer, _) = playback_frame(&ctx, 940., &mut gains, vec![], true);
        let r = outer.shrink2(egui::vec2(34., 20.));
        let start = egui::pos2(
            r.left() + (500f32 / 20.).log10() / 3. * r.width(),
            r.center().y - 0.25 / 24. * r.height(),
        );
        assert!(
            !playback_frame(
                &ctx,
                940.,
                &mut gains,
                button(start, egui::PointerButton::Primary, true),
                true
            )
            .1
        );
        assert_eq!(gains[4], 0.25);
        let end = start + egui::vec2(100., 0.);
        assert!(
            !playback_frame(
                &ctx,
                940.,
                &mut gains,
                vec![egui::Event::PointerMoved(end)],
                true
            )
            .1
        );
        playback_frame(
            &ctx,
            940.,
            &mut gains,
            button(end, egui::PointerButton::Primary, false),
            true,
        );
        assert_eq!(gains[4], 0.25);
        let key = |key| {
            vec![egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Default::default(),
            }]
        };
        assert!(playback_frame(&ctx, 940., &mut gains, key(egui::Key::ArrowUp), true).1);
        assert_eq!(gains[4], 0.4);
        assert!(playback_frame(&ctx, 940., &mut gains, key(egui::Key::ArrowDown), true).1);
        assert_eq!(gains[4], 0.3);
        assert!(!playback_frame(&ctx, 940., &mut gains, key(egui::Key::ArrowUp), false).1);
        assert_eq!(gains[4], 0.3);
    }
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
