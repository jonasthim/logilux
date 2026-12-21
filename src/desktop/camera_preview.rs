use super::presentation::PreviewAppearance;
use super::*;
use crate::camera::preview_client::{Phase, PreviewClient};
use std::time::{Duration, Instant};

// Wayland may stop providing redraws without reporting that the window is hidden.
// Allow a temporary rendering delay before cancelling the preview.
const REDRAW_GRACE: Duration = Duration::from_secs(3);

pub(super) struct State {
    pub client: PreviewClient,
    texture: Option<egui::TextureHandle>,
    dimensions: Option<[usize; 2]>,
    last_draw: Option<Instant>,
    // The controls observation can distinguish instances that share a Gear ID.
    connection: Option<String>,
    local_error: Option<String>,
}
impl State {
    pub fn new(root: &std::path::Path) -> Self {
        Self {
            client: PreviewClient::new(root),
            texture: None,
            dimensions: None,
            last_draw: None,
            connection: None,
            local_error: None,
        }
    }
    fn clear_image(&mut self) {
        self.texture = None;
        self.dimensions = None;
    }
    pub fn stop(&mut self) {
        self.client.stop();
        self.clear_image();
    }
    pub fn stop_without_redraw(&mut self, now: Instant) {
        if matches!(self.client.phase(), Phase::Starting | Phase::Live)
            && self
                .last_draw
                .is_some_and(|last| now.saturating_duration_since(last) >= REDRAW_GRACE)
        {
            self.stop();
        }
    }
    fn poll(&mut self, ctx: &egui::Context) {
        self.client.poll();
        if self.client.phase() != Phase::Live {
            self.clear_image();
        }
        if let Some(frame) = self.client.take_frame() {
            let size = [frame.width as usize, frame.height as usize];
            let image = egui::ColorImage::from_rgb(size, &frame.rgb);
            if let Some(texture) = &mut self.texture {
                texture.set(image, egui::TextureOptions::LINEAR);
            } else {
                self.texture = Some(ctx.load_texture(
                    format!("camera-preview-{}", frame.session_id),
                    image,
                    egui::TextureOptions::LINEAR,
                ));
            }
            self.dimensions = Some(size);
        }
        if matches!(
            self.client.phase(),
            Phase::Starting | Phase::Live | Phase::Stopping
        ) {
            ctx.request_repaint_after(Duration::from_millis(20));
        }
    }
    fn heading(&mut self, ui: &mut egui::Ui, d: &crate::devices::Device, eligible: bool) {
        ui.horizontal_wrapped(|ui| {
            ui.label(title("Camera preview", 16.));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let phase = self.client.phase();
                let (enabled, button) = match phase {
                    Phase::Starting | Phase::Live => (true, egui::Button::new("Stop preview")),
                    Phase::Stopping => (false, egui::Button::new("Stopping…")),
                    Phase::Off | Phase::Error => {
                        let text = if phase == Phase::Error || self.local_error.is_some() {
                            "Retry preview"
                        } else {
                            "Start preview"
                        };
                        (eligible, widgets::primary(text))
                    }
                };
                let action = ui.add_enabled(enabled, button);
                if !action.clicked() {
                    return;
                }
                // One widget keeps keyboard focus when capture changes its action.
                action.request_focus();
                match phase {
                    Phase::Starting | Phase::Live => self.stop(),
                    Phase::Off | Phase::Error => {
                        self.clear_image();
                        self.connection = None;
                        let ctx = ui.ctx().clone();
                        self.local_error = self
                            .client
                            .start(&d.id, move || ctx.request_repaint())
                            .err()
                            .map(|error| error.to_string());
                    }
                    Phase::Stopping => {}
                }
            });
        });
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(&d.name).small().color(MUTED));
            let (text, color) = match self.client.phase() {
                Phase::Off => ("Off", FAINT),
                Phase::Starting => ("Starting…", CAUTION),
                Phase::Live => ("Live", OK),
                Phase::Stopping => ("Stopping…", CAUTION),
                Phase::Error => ("Unavailable", DANGER),
            };
            ui.colored_label(color, text);
        });
    }
    fn appearance_controls(ui: &mut egui::Ui, appearance: &mut PreviewAppearance) {
        ui.horizontal_wrapped(|ui| {
            widgets::toggle(ui, &mut appearance.mirror, "Mirror");
            widgets::toggle(ui, &mut appearance.grid, "Grid");
        });
    }
    fn image(&self, ui: &mut egui::Ui, height: f32, appearance: PreviewAppearance) {
        let width = ui.available_width();
        let (rect, _) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
        ui.painter().rect_filled(rect, 9, BASE);
        if let (Some(texture), Some([w, h])) = (&self.texture, self.dimensions) {
            let scale = (rect.width() / w as f32).min(rect.height() / h as f32);
            let image =
                egui::Rect::from_center_size(rect.center(), egui::vec2(w as f32, h as f32) * scale);
            ui.painter().image(
                texture.id(),
                image,
                egui::Rect::from_min_max(
                    egui::pos2(if appearance.mirror { 1. } else { 0. }, 0.),
                    egui::pos2(if appearance.mirror { 0. } else { 1. }, 1.),
                ),
                egui::Color32::WHITE,
            );
            if appearance.grid {
                let painter = ui.painter().with_clip_rect(image);
                let stroke = egui::Stroke::new(1.0, egui::Color32::from_white_alpha(160));
                for fraction in [1. / 3., 2. / 3.] {
                    let x = image.left() + image.width() * fraction;
                    let y = image.top() + image.height() * fraction;
                    painter.line_segment(
                        [egui::pos2(x, image.top()), egui::pos2(x, image.bottom())],
                        stroke,
                    );
                    painter.line_segment(
                        [egui::pos2(image.left(), y), egui::pos2(image.right(), y)],
                        stroke,
                    );
                }
            }
        } else {
            let text = match self.client.phase() {
                Phase::Starting => "Starting camera…",
                Phase::Stopping => "Stopping camera…",
                Phase::Error => "Preview unavailable",
                _ => "Check your framing",
            };
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                text,
                egui::FontId::proportional(16.),
                MUTED,
            );
        }
    }
    fn notes(&self, ui: &mut egui::Ui) {
        if let Some(error) = self.local_error.as_deref().or(self.client.error()) {
            ui.add_space(8.);
            ui.colored_label(DANGER, error);
        }
        ui.add_space(8.);
        ui.label(
            RichText::new("Preview stops when you leave Image or hide the window.")
                .small()
                .color(MUTED),
        );
    }
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        d: &crate::devices::Device,
        eligible: bool,
        compact: bool,
        appearance: &mut PreviewAppearance,
    ) {
        self.last_draw = Some(Instant::now());
        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            if compact {
                ui.columns(2, |columns| {
                    self.heading(&mut columns[0], d, eligible);
                    self.notes(&mut columns[0]);
                    self.image(&mut columns[1], 128., *appearance);
                    Self::appearance_controls(&mut columns[1], appearance);
                });
            } else {
                self.heading(ui, d, eligible);
                ui.add_space(8.);
                self.image(ui, (ui.available_width() * 9. / 16.).min(300.), *appearance);
                Self::appearance_controls(ui, appearance);
                self.notes(ui);
            }
        });
    }
}
impl App {
    pub(super) fn camera_preview_device(&self, ctx: &egui::Context) -> Option<String> {
        if !self.connected
            || self.page != Page::Device
            || self.tab != DeviceTab::Image
            || self.close_requested
            || !ctx
                .input(|i| i.viewport().visible() != Some(false) && !i.viewport().close_requested())
        {
            return None;
        }
        self.editor.selected_device.as_ref().and_then(|id| {
            self.editor
                .snapshot
                .devices
                .iter()
                .find(|d| {
                    &d.id == id
                        && d.kind == "CAMERA"
                        && matches!(
                            presentation::feature_support(
                                d,
                                presentation::Feature::Preview,
                                &self.readings,
                                &self.editor.snapshot
                            ),
                            presentation::Support::Implemented
                                | presentation::Support::VerifiedRead
                        )
                })
                .map(|d| d.id.clone())
        })
    }
    pub(super) fn reconcile_camera_preview(&mut self, ctx: &egui::Context) {
        let selected = self.camera_preview_device(ctx);
        let current_connection = selected
            .as_ref()
            .and_then(|id| self.readings.camera_connections.get(id));
        let preview_device = self.preview.client.device_id();
        let camera_changed = preview_device.is_some() && selected.as_deref() != preview_device;
        let session_active = selected.is_some()
            && selected.as_deref() == preview_device
            && matches!(self.preview.client.phase(), Phase::Starting | Phase::Live);
        if session_active
            && self
                .preview
                .connection
                .as_ref()
                .zip(current_connection)
                .is_some_and(|(previous, current)| previous != current)
        {
            self.preview.client.reconcile(None, false);
            self.preview.connection = None;
            self.preview.clear_image();
            self.preview.local_error = Some("Camera reconnected. Start preview again.".into());
        } else {
            self.preview
                .client
                .reconcile(selected.as_deref(), selected.is_some());
            if session_active && self.preview.connection.is_none() {
                self.preview.connection = current_connection.cloned();
            }
        }
        if selected.is_none() || camera_changed {
            self.preview.clear_image();
            self.preview.connection = None;
            self.preview.local_error = None;
        }
        self.preview.poll(ctx);
    }
}

#[cfg(test)]
mod tests {
    use super::super::*;
    use super::{Duration, Instant, REDRAW_GRACE};
    use crate::camera::preview_client::Phase;
    fn app() -> (App, tempfile::TempDir) {
        let root = tempfile::tempdir().unwrap();
        let (requests, _) = std::sync::mpsc::channel();
        let (_, events) = std::sync::mpsc::channel();
        let mut app = App::new(root.path().to_owned(), requests, events);
        app.connected = true;
        app.page = Page::Device;
        app.tab = DeviceTab::Image;
        let camera = crate::devices::Device {
            id: "generated-camera".into(),
            model_id: "generated".into(),
            name: "Generated camera".into(),
            kind: "CAMERA".into(),
            usb_id: "046d:086b".into(),
            hid_path: None,
            capabilities: vec![],
            status: "Synthetic".into(),
            battery: None,
            hidpp: None,
        };
        app.editor.selected_device = Some(camera.id.clone());
        app.last_device = Some(camera.clone());
        app.editor.snapshot.devices = vec![camera];
        (app, root)
    }
    #[test]
    fn image_save_dock_keeps_control_geometry_stable_before_the_first_edit() {
        let (mut app, _root) = app();
        app.editor.draft = Some(crate::model::Profile::new("Synthetic").unwrap());
        assert!(
            app.device_dock_visible(),
            "Image must reserve the save dock before dragging a control"
        );
        app.editor.dirty = true;
        assert!(app.device_dock_visible());
        app.editor.dirty = false;
        assert!(app.device_dock_visible());
        app.page = Page::Devices;
        assert!(!app.device_dock_visible());
        app.page = Page::Device;
        app.editor.draft = None;
        assert!(!app.device_dock_visible());
    }
    #[test]
    fn preview_is_available_without_profile_or_controls_and_during_ordinary_work() {
        let (mut app, _root) = app();
        let ctx = egui::Context::default();
        app.pending = 7;
        app.editor.dirty = true;
        app.macro_dirty = true;
        app.mic_start_pending = true;
        assert!(app.editor.draft.is_none());
        assert!(app.readings.cameras.is_empty());
        assert_eq!(
            app.camera_preview_device(&ctx).as_deref(),
            Some("generated-camera")
        );
        assert!(app.editor.dirty && app.macro_dirty && app.mic_start_pending);
    }
    #[test]
    fn last_device_fallback_never_keeps_a_disconnected_preview_eligible() {
        let (mut app, _root) = app();
        let ctx = egui::Context::default();
        app.editor.snapshot.devices.clear();
        assert!(app.current_device().is_some());
        assert!(app.camera_preview_device(&ctx).is_none());
        app.preview.texture = Some(ctx.load_texture(
            "generated-private-frame",
            egui::ColorImage::filled([2, 1], ACCENT),
            egui::TextureOptions::LINEAR,
        ));
        app.reconcile_camera_preview(&ctx);
        assert!(app.preview.texture.is_none());
    }
    #[test]
    fn navigation_close_and_hidden_viewports_cancel_preview_without_editing_drafts() {
        let (mut app, _root) = app();
        let ctx = egui::Context::default();
        for invalid in [Page::Devices, Page::Profiles, Page::Settings] {
            app.page = invalid;
            assert!(app.camera_preview_device(&ctx).is_none());
        }
        app.page = Page::Device;
        app.tab = DeviceTab::Identity;
        assert!(app.camera_preview_device(&ctx).is_none());
        app.tab = DeviceTab::Image;
        app.close_requested = true;
        assert!(app.camera_preview_device(&ctx).is_none());
        app.close_requested = false;
        let mut input = egui::RawInput::default();
        input
            .viewports
            .entry(egui::ViewportId::ROOT)
            .or_default()
            .minimized = Some(true);
        let mut output = ctx.run_ui(input, |_| {});
        output.textures_delta.clear();
        assert!(app.camera_preview_device(&ctx).is_none());
    }
    #[test]
    fn preview_tolerates_a_delayed_redraw_then_releases_capture() {
        let (mut app, _root) = app();
        let now = Instant::now();
        app.preview.client.start("generated-camera", || {}).unwrap();
        app.preview.last_draw = Some(now);
        app.preview
            .stop_without_redraw(now + REDRAW_GRACE - Duration::from_millis(1));
        assert_eq!(app.preview.client.phase(), Phase::Starting);

        let next_draw = now + Duration::from_secs(2);
        app.preview.last_draw = Some(next_draw);
        app.preview.stop_without_redraw(now + REDRAW_GRACE);
        assert_eq!(app.preview.client.phase(), Phase::Starting);

        app.preview.stop_without_redraw(next_draw + REDRAW_GRACE);
        assert_eq!(app.preview.client.phase(), Phase::Stopping);
    }

    #[test]
    fn minimize_intent_cancels_even_without_compositor_visibility_feedback() {
        let (mut app, _root) = app();
        let ctx = egui::Context::default();
        app.editor.dirty = true;
        app.mic_start_pending = true;
        app.preview.client.start("generated-camera", || {}).unwrap();
        app.request_minimize(&ctx);
        assert_eq!(app.preview.client.phase(), Phase::Stopping);
        assert!(app.editor.dirty && app.mic_start_pending);
    }
}
