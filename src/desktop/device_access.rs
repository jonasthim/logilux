//! Local installation workflow, deliberately outside the service worker.
use super::*;
use std::sync::mpsc::{self, TryRecvError};
pub(super) struct Setup {
    pub status: crate::device_access::Status,
    job: Option<Receiver<std::result::Result<crate::device_access::SetupReport, String>>>,
    active_page: Option<Page>,
}
impl Default for Setup {
    fn default() -> Self {
        Self {
            status: crate::device_access::status(),
            job: None,
            active_page: None,
        }
    }
}
impl App {
    pub(super) fn refresh_device_access(&mut self) {
        if self.device_access.job.is_none() {
            self.device_access.status = crate::device_access::status();
        }
    }

    fn start_device_access(&mut self, ctx: egui::Context, repair: bool) {
        self.refresh_device_access();
        if self.device_access.job.is_some()
            || self.device_access.status.blocked
            || (!repair && self.device_access.status.installed())
        {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.device_access.job = Some(rx);
        std::thread::spawn(move || {
            let result = crate::device_access::setup().map_err(|error| error.to_string());
            let _ = tx.send(result);
            ctx.request_repaint();
        });
    }
    pub(super) fn poll_device_access(&mut self, focused: bool) {
        let active_page =
            (focused && matches!(self.page, Page::Devices | Page::Settings)).then_some(self.page);
        if active_page.is_some() && self.device_access.active_page != active_page {
            self.refresh_device_access();
        }
        self.device_access.active_page = active_page;

        let result = match self.device_access.job.as_ref().map(Receiver::try_recv) {
            None | Some(Err(TryRecvError::Empty)) => return,
            Some(Ok(result)) => result,
            Some(Err(TryRecvError::Disconnected)) => {
                Err("Device setup stopped. Retry setup in Settings.".into())
            }
        };
        self.device_access.job = None;
        match result {
            Ok(report) => {
                self.device_access.status = report.status;
                self.readings.topology_changed(&[], &[], true);
                self.topology_pending = true;
                self.send(Request::Snapshot);
                let deferred = !report.activation_deferred.is_empty();
                let message = if deferred {
                    format!(
                        "Device policy installed. {}",
                        report.activation_deferred.join(" ")
                    )
                } else {
                    "Device policy installed. Reconnect gear if controls remain unavailable.".into()
                };
                self.notice = Some((message, deferred));
            }
            Err(error) => {
                self.refresh_device_access();
                self.notice = Some((error, true));
            }
        }
    }
    pub(super) fn device_access_banner(&mut self, ui: &mut egui::Ui) {
        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.label(title("Device access", 14.));
                ui.label(
                    RichText::new(if self.device_access.status.blocked {
                        self.device_access.status.message.as_str()
                    } else {
                        "Allow device controls and macro playback."
                    })
                    .small()
                    .color(MUTED),
                );
                if self.device_access.job.is_some() {
                    ui.spinner();
                    ui.label("Waiting for administrator authentication…");
                } else if ui
                    .add_enabled(
                        !self.device_access.status.blocked,
                        widgets::primary("Set up device access"),
                    )
                    .clicked()
                {
                    self.start_device_access(ui.ctx().clone(), false);
                }
            });
        });
    }
    pub(super) fn device_access_card(&mut self, ui: &mut egui::Ui) {
        let busy = self.device_access.job.is_some();
        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(title("Device access", 14.));
            ui.add(
                egui::Label::new(
                    RichText::new(&self.device_access.status.message)
                        .small()
                        .color(MUTED),
                )
                .wrap(),
            );
            if busy {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Waiting for administrator authentication…");
                });
            } else {
                ui.horizontal_wrapped(|ui| {
                    let repair = self.device_access.status.installed();
                    let action = if repair {
                        "Repair device access"
                    } else {
                        "Set up device access"
                    };
                    if ui
                        .add_enabled(!self.device_access.status.blocked, widgets::primary(action))
                        .clicked()
                    {
                        self.start_device_access(ui.ctx().clone(), repair);
                    }
                    if ui.button("Check setup").clicked() {
                        self.refresh_device_access();
                    }
                });
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::super::*;
    use std::sync::mpsc;
    fn app() -> (App, mpsc::Receiver<Request>, tempfile::TempDir) {
        let state = tempfile::tempdir().unwrap();
        let (tx, requests) = mpsc::channel();
        let (_events, rx) = mpsc::channel();
        let mut app = App::new(state.path().into(), tx, rx);
        app.editor.draft = Some(Profile::new("Unsaved profile").unwrap());
        app.editor.dirty = true;
        app.editor.snapshot.voice.phase = "Processing".into();
        app.pending = 1;
        (app, requests, state)
    }
    #[test]
    fn returning_to_gear_or_settings_refreshes_policy_without_starting_setup() {
        let (mut app, requests, _state) = app();
        let stale_message = "Previous policy status";
        app.page = Page::Profiles;
        app.device_access.status.message = stale_message.into();
        app.poll_device_access(true);
        assert_eq!(app.device_access.status.message, stale_message);

        app.page = Page::Devices;
        app.poll_device_access(true);
        assert_ne!(app.device_access.status.message, stale_message);

        app.device_access.status.message = stale_message.into();
        app.poll_device_access(true);
        assert_eq!(app.device_access.status.message, stale_message);
        app.poll_device_access(false);
        app.poll_device_access(true);
        assert_ne!(app.device_access.status.message, stale_message);

        app.device_access.status.message = stale_message.into();
        app.page = Page::Settings;
        app.poll_device_access(true);
        assert_ne!(app.device_access.status.message, stale_message);
        assert!(app.device_access.job.is_none());
        assert_eq!(app.pending, 1);
        assert!(app.editor.dirty);
        assert_eq!(app.editor.snapshot.voice.phase, "Processing");
        assert!(requests.try_recv().is_err());
    }

    #[test]
    fn cancelled_device_setup_preserves_draft_live_audio_and_pending_service_work() {
        let (mut app, requests, _state) = app();
        let draft = app.editor.draft.clone();
        let (tx, rx) = mpsc::channel();
        app.device_access.job = Some(rx);
        tx.send(Err("Authentication cancelled".into())).unwrap();
        app.poll_device_access(false);
        assert_eq!(app.editor.draft, draft);
        assert!(app.editor.dirty);
        assert_eq!(app.editor.snapshot.voice.phase, "Processing");
        assert_eq!(app.pending, 1);
        assert!(requests.try_recv().is_err());
        assert!(app.notice.as_ref().unwrap().1);
        assert!(app.device_access.job.is_none());
    }
    #[test]
    fn deferred_device_activation_warns_and_preserves_live_work() {
        let (mut app, requests, _state) = app();
        let (tx, rx) = mpsc::channel();
        app.device_access.job = Some(rx);
        tx.send(Ok(crate::device_access::SetupReport {
            status: crate::device_access::Status {
                policy_installed: true,
                module_load_configured: true,
                blocked: false,
                message: "Installed".into(),
            },
            activation_deferred: vec!["Reconnect gear if needed".into()],
        }))
        .unwrap();
        app.poll_device_access(false);
        assert!(matches!(requests.try_recv().unwrap(), Request::Snapshot));
        assert!(requests.try_recv().is_err());
        assert!(app.editor.dirty);
        assert_eq!(app.editor.snapshot.voice.phase, "Processing");
        assert_eq!(app.pending, 2);
        assert!(app.topology_pending);
        assert!(app.device_access.status.installed());
        let (notice, warning) = app.notice.as_ref().unwrap();
        assert!(notice.contains("Reconnect gear"));
        assert!(*warning);
    }
}
