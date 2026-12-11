//! Native startup and resize behavior for the custom frameless window.
use eframe::egui;
pub(super) fn initialize(ctx: &egui::Context) {
    // eframe shows the window after its first paint. Allow that frame even
    // if the viewport is reported hidden while eframe is starting up.
    ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaintWhileHidden);
    // In pinned winit, one-point increments also clamp interactive Wayland
    // configure sizes against our minimum when a compositor ignores its hint.
    // Maximized/fullscreen/tiled sizes remain compositor-controlled.
    ctx.send_viewport_cmd(egui::ViewportCommand::ResizeIncrements(Some(egui::vec2(
        1., 1.,
    ))));
}
pub(super) fn resize_edges(ctx: &egui::Context) {
    if ctx.input(|input| {
        input.viewport().maximized.unwrap_or(false) || input.viewport().fullscreen.unwrap_or(false)
    }) {
        return;
    }
    use egui::{CursorIcon as C, ResizeDirection as D};
    let viewport = ctx.viewport_rect();
    let (left, right, top, bottom) = (
        viewport.left(),
        viewport.right(),
        viewport.top(),
        viewport.bottom(),
    );
    let edge = 5.;
    let corner = 10.;
    let rect = |x1, y1, x2, y2| egui::Rect::from_min_max(egui::pos2(x1, y1), egui::pos2(x2, y2));
    let regions = [
        (
            rect(left, top, left + corner, top + corner),
            D::NorthWest,
            C::ResizeNorthWest,
        ),
        (
            rect(right - corner, top, right, top + corner),
            D::NorthEast,
            C::ResizeNorthEast,
        ),
        (
            rect(left, bottom - corner, left + corner, bottom),
            D::SouthWest,
            C::ResizeSouthWest,
        ),
        (
            rect(right - corner, bottom - corner, right, bottom),
            D::SouthEast,
            C::ResizeSouthEast,
        ),
        (
            rect(left + corner, top, right - corner, top + edge),
            D::North,
            C::ResizeNorth,
        ),
        (
            rect(left + corner, bottom - edge, right - corner, bottom),
            D::South,
            C::ResizeSouth,
        ),
        (
            rect(left, top + corner, left + edge, bottom - corner),
            D::West,
            C::ResizeWest,
        ),
        (
            rect(right - edge, top + corner, right, bottom - corner),
            D::East,
            C::ResizeEast,
        ),
    ];
    for (index, (region, direction, cursor)) in regions.into_iter().enumerate() {
        egui::Area::new(egui::Id::unique(("native-resize", index)))
            .order(egui::Order::Foreground)
            .fixed_pos(region.min)
            .movable(false)
            .constrain(false)
            .default_size(region.size())
            .show(ctx, |ui| {
                let (_, response) = ui.allocate_exact_size(region.size(), egui::Sense::drag());
                let response = response.on_hover_cursor(cursor);
                if response.is_pointer_button_down_on()
                    && ctx.input(|input| input.pointer.button_pressed(egui::PointerButton::Primary))
                {
                    ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(direction));
                }
                if direction == D::SouthEast {
                    for offset in [3., 6.] {
                        ui.painter().line_segment(
                            [
                                egui::pos2(right - offset, bottom - 1.),
                                egui::pos2(right - 1., bottom - offset),
                            ],
                            egui::Stroke::new(1., super::theme::LINE_STRONG),
                        );
                    }
                }
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hidden_startup_requests_a_single_paint_without_a_ui_pass() {
        let ctx = egui::Context::default();
        let root = egui::ViewportId::ROOT;
        let mut input = egui::RawInput::default();
        input.viewports.get_mut(&root).unwrap().occluded = Some(true);
        initialize(&ctx);

        let output = ctx.run_logic(&input, |ctx| {
            assert_eq!(ctx.input(|state| state.viewport().visible()), Some(false));
        });
        assert!(matches!(
            output.viewport_commands[&root].as_slice(),
            [
                egui::ViewportCommand::RequestPaintWhileHidden,
                egui::ViewportCommand::ResizeIncrements(Some(size)),
            ] if *size == egui::vec2(1., 1.)
        ));
        assert!(ctx.run_logic(&input, |_| {}).viewport_commands.is_empty());
    }

    fn frame(
        ctx: &egui::Context,
        events: Vec<egui::Event>,
        maximized: bool,
        fullscreen: bool,
    ) -> egui::FullOutput {
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280., 800.));
        let mut input = egui::RawInput {
            screen_rect: Some(rect),
            events,
            ..Default::default()
        };
        let viewport = input.viewports.get_mut(&egui::ViewportId::ROOT).unwrap();
        viewport.inner_rect = Some(rect);
        viewport.maximized = Some(maximized);
        viewport.fullscreen = Some(fullscreen);
        let mut output = ctx.run_ui(input, |ui| resize_edges(ui.ctx()));
        output.textures_delta.clear();
        output
    }
    fn press(pos: egui::Pos2, button: egui::PointerButton) -> Vec<egui::Event> {
        vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton {
                pos,
                button,
                pressed: true,
                modifiers: Default::default(),
            },
        ]
    }
    fn directions(output: &egui::FullOutput) -> Vec<egui::ResizeDirection> {
        output.viewport_output[&egui::ViewportId::ROOT]
            .commands
            .iter()
            .filter_map(|command| {
                if let egui::ViewportCommand::BeginResize(direction) = command {
                    Some(*direction)
                } else {
                    None
                }
            })
            .collect()
    }
    #[test]
    fn every_edge_and_corner_starts_the_matching_native_resize_on_primary_press() {
        use egui::ResizeDirection::*;
        for (x, y, direction) in [
            (640., 2., North),
            (640., 798., South),
            (2., 400., West),
            (1278., 400., East),
            (2., 2., NorthWest),
            (1278., 2., NorthEast),
            (2., 798., SouthWest),
            (1278., 798., SouthEast),
        ] {
            let ctx = egui::Context::default();
            // Areas have one intentionally non-interactive sizing pass.
            for _ in 0..2 {
                frame(&ctx, vec![], false, false);
            }
            let output = frame(
                &ctx,
                press(egui::pos2(x, y), egui::PointerButton::Primary),
                false,
                false,
            );
            assert_eq!(
                directions(&output),
                vec![direction],
                "edge/corner at {x},{y}"
            );
            assert_eq!(
                directions(&frame(&ctx, vec![], false, false)),
                vec![],
                "one command per press"
            );
        }
    }
    #[test]
    fn maximized_fullscreen_secondary_press_and_interior_never_start_resize() {
        for (maximized, fullscreen, button, pos) in [
            (
                true,
                false,
                egui::PointerButton::Primary,
                egui::pos2(1278., 798.),
            ),
            (
                false,
                true,
                egui::PointerButton::Primary,
                egui::pos2(1278., 798.),
            ),
            (
                false,
                false,
                egui::PointerButton::Secondary,
                egui::pos2(1278., 798.),
            ),
            (
                false,
                false,
                egui::PointerButton::Primary,
                egui::pos2(640., 400.),
            ),
            (
                false,
                false,
                egui::PointerButton::Primary,
                egui::pos2(1247., 24.),
            ),
        ] {
            let ctx = egui::Context::default();
            for _ in 0..2 {
                frame(&ctx, vec![], maximized, fullscreen);
            }
            let output = frame(&ctx, press(pos, button), maximized, fullscreen);
            assert!(directions(&output).is_empty());
        }
    }
}
