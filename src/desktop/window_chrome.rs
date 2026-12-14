//! Native startup and resize behavior for the custom frameless window.
use eframe::egui;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::time::{Duration, Instant};

pub(super) const START_SIZE: egui::Vec2 = egui::vec2(1280., 800.);
pub(super) const MIN_SIZE: egui::Vec2 = egui::vec2(940., 640.);

pub(super) fn fit_startup_size(ctx: &egui::Context, pending: &mut bool) {
    if !*pending {
        return;
    }
    let (scale, monitor, managed) = ctx.input(|input| {
        let viewport = input.viewport();
        (
            viewport.native_pixels_per_point,
            viewport.monitor_size,
            viewport.maximized == Some(true) || viewport.fullscreen == Some(true),
        )
    });
    if managed {
        *pending = false;
        return;
    }
    // The pre-surface clamp uses the monitor's integer scale. Wait for the
    // mapped surface's logical monitor size before correcting a fractional one.
    let (Some(scale), Some(monitor)) = (scale, monitor.filter(|size| size.x > 0. && size.y > 0.))
    else {
        return;
    };
    *pending = false;
    if scale.fract() != 0. {
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(START_SIZE.min(monitor)));
    }
}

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
pub(super) struct X11StartupMap {
    window: u32,
    deadline: Instant,
}

pub(super) fn x11_startup_map(cc: &eframe::CreationContext<'_>) -> Option<X11StartupMap> {
    let window = match cc.window_handle().ok()?.as_raw() {
        RawWindowHandle::Xlib(handle) => u32::try_from(handle.window).ok()?,
        RawWindowHandle::Xcb(handle) => handle.window.get(),
        _ => return None,
    };
    Some(X11StartupMap {
        window,
        deadline: Instant::now() + Duration::from_secs(1),
    })
}

pub(super) fn map_delayed_x11_window(
    ctx: &egui::Context,
    pending: &mut Option<X11StartupMap>,
    now: Instant,
) -> Option<u32> {
    let startup = pending.as_ref()?;
    if ctx.input(|input| {
        input.viewport().minimized == Some(true) || input.viewport().close_requested()
    }) {
        *pending = None;
    } else if now < startup.deadline {
        ctx.request_repaint_after(startup.deadline - now);
    } else {
        let window = startup.window;
        *pending = None;
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        return Some(window);
    }
    None
}

pub(super) fn retry_x11_startup_map(window: u32) {
    // winit deduplicates set_visible(true) while it waits for the initial
    // map. Check the actual X11 state on a worker and retry an unmapped window.
    let _ = std::thread::Builder::new()
        .name("logilux-x11-startup".into())
        .spawn(move || {
            let _ = map_owned_x11_window(window);
        });
}

fn map_owned_x11_window(window: u32) -> Result<(), Box<dyn std::error::Error>> {
    use x11rb::protocol::xproto::{AtomEnum, ConnectionExt as _, MapState};

    let (connection, _) = x11rb::connect(None)?;
    if connection.get_window_attributes(window)?.reply()?.map_state != MapState::UNMAPPED {
        return Ok(());
    }
    let pid_atom = connection.intern_atom(true, b"_NET_WM_PID")?.reply()?.atom;
    if pid_atom == 0 {
        return Ok(());
    }
    let pid = connection
        .get_property(false, window, pid_atom, AtomEnum::CARDINAL, 0, 1)?
        .reply()?;
    if pid.value32().and_then(|mut values| values.next()) != Some(std::process::id()) {
        return Ok(());
    }
    let state_atom = connection.intern_atom(true, b"WM_STATE")?.reply()?.atom;
    if state_atom != 0 {
        let state = connection
            .get_property(false, window, state_atom, state_atom, 0, 1)?
            .reply()?;
        // ICCCM IconicState means the window manager has minimized the client.
        if state.value32().and_then(|mut values| values.next()) == Some(3) {
            return Ok(());
        }
    }
    connection.map_window(window)?.check()?;
    Ok(())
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
    fn startup_waits_for_monitor_size_before_accepting_the_scale() {
        let ctx = egui::Context::default();
        let root = egui::ViewportId::ROOT;
        let mut input = egui::RawInput::default();
        input
            .viewports
            .get_mut(&root)
            .unwrap()
            .native_pixels_per_point = Some(1.);
        let mut pending = true;

        let waiting = ctx.run_logic(&input, |ctx| fit_startup_size(ctx, &mut pending));
        assert!(pending && waiting.viewport_commands.is_empty());

        let logical_size = egui::vec2(1200., 900.);
        let viewport = input.viewports.get_mut(&root).unwrap();
        viewport.monitor_size = Some(logical_size);
        viewport.native_pixels_per_point = Some(1.25);
        let ready = ctx.run_logic(&input, |ctx| fit_startup_size(ctx, &mut pending));
        assert!(matches!(
            ready.viewport_commands[&root].as_slice(),
            [egui::ViewportCommand::InnerSize(size)] if *size == egui::vec2(1200., 800.)
        ));
        assert!(!pending);
        assert!(
            ctx.run_logic(&input, |ctx| fit_startup_size(ctx, &mut pending))
                .viewport_commands
                .is_empty()
        );
    }

    #[test]
    fn integer_scale_and_managed_startup_do_not_request_a_resize() {
        for (scale, maximized, fullscreen) in
            [(1., false, false), (1.25, true, false), (1.25, false, true)]
        {
            let ctx = egui::Context::default();
            let mut input = egui::RawInput::default();
            let viewport = input.viewports.get_mut(&egui::ViewportId::ROOT).unwrap();
            viewport.native_pixels_per_point = Some(scale);
            viewport.monitor_size = Some(egui::vec2(1600., 1000.));
            viewport.maximized = Some(maximized);
            viewport.fullscreen = Some(fullscreen);
            let mut pending = true;
            let output = ctx.run_logic(&input, |ctx| fit_startup_size(ctx, &mut pending));
            assert!(!pending && output.viewport_commands.is_empty());
        }
    }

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

    #[test]
    fn logic_maps_an_x11_window_once_if_the_first_frame_stalls() {
        let ctx = egui::Context::default();
        let input = egui::RawInput::default();
        let root = egui::ViewportId::ROOT;
        let now = Instant::now();
        let show_at = now + Duration::from_secs(1);
        let mut deadline = Some(X11StartupMap {
            window: 12,
            deadline: show_at,
        });

        let before = ctx.run_logic(&input, |ctx| {
            assert_eq!(map_delayed_x11_window(ctx, &mut deadline, now), None);
        });
        assert_eq!(
            deadline.as_ref().map(|pending| pending.deadline),
            Some(show_at)
        );
        assert!(before.viewport_commands.is_empty());
        let due = ctx.run_logic(&input, |ctx| {
            assert_eq!(
                map_delayed_x11_window(ctx, &mut deadline, show_at),
                Some(12)
            );
        });
        assert!(matches!(
            due.viewport_commands[&root].as_slice(),
            [egui::ViewportCommand::Visible(true)]
        ));
        let after = ctx.run_logic(&input, |ctx| {
            assert_eq!(map_delayed_x11_window(ctx, &mut deadline, show_at), None);
        });
        assert!(deadline.is_none() && after.viewport_commands.is_empty());
    }

    #[test]
    fn startup_mapping_leaves_a_minimized_window_alone() {
        let ctx = egui::Context::default();
        let mut input = egui::RawInput::default();
        input
            .viewports
            .get_mut(&egui::ViewportId::ROOT)
            .unwrap()
            .minimized = Some(true);
        let now = Instant::now();
        let mut deadline = Some(X11StartupMap {
            window: 12,
            deadline: now,
        });
        let output = ctx.run_logic(&input, |ctx| {
            assert_eq!(map_delayed_x11_window(ctx, &mut deadline, now), None);
        });
        assert!(deadline.is_none() && output.viewport_commands.is_empty());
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
