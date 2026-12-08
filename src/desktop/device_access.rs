//! Local installation workflow, deliberately outside the service worker.
use super::*;
use std::sync::mpsc::{self, TryRecvError};
pub(super) struct Setup {
    pub status: crate::device_access::Status,
    job: Option<Receiver<std::result::Result<crate::device_access::SetupReport, String>>>,
}
impl Default for Setup {
    fn default() -> Self {
        Self {
            status: crate::device_access::status(),
            job: None,
        }
    }
}
impl App {
    fn start_device_access(&mut self, ctx: egui::Context) {
        if self.device_access.job.is_some() || self.device_access.status.blocked {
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
    pub(super) fn poll_device_access(&mut self) {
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
                let mut message =
                    "Device policy installed. Reconnect gear if controls remain unavailable."
                        .to_owned();
                for note in report.activation_deferred {
                    message.push(' ');
                    message.push_str(&note);
                }
                self.notice = Some((message, false));
            }
            Err(error) => {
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
                    self.start_device_access(ui.ctx().clone());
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
                    let action = if self.device_access.status.installed() {
                        "Repair device access"
                    } else {
                        "Set up device access"
                    };
                    if ui
                        .add_enabled(!self.device_access.status.blocked, widgets::primary(action))
                        .clicked()
                    {
                        self.start_device_access(ui.ctx().clone());
                    }
                    if ui.button("Check setup").clicked() {
                        self.device_access.status = crate::device_access::status();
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
    fn cancelled_device_setup_preserves_draft_live_audio_and_pending_service_work() {
        let (mut app, requests, _state) = app();
        let draft = app.editor.draft.clone();
        let (tx, rx) = mpsc::channel();
        app.device_access.job = Some(rx);
        tx.send(Err("Authentication cancelled".into())).unwrap();
        app.poll_device_access();
        assert_eq!(app.editor.draft, draft);
        assert!(app.editor.dirty);
        assert_eq!(app.editor.snapshot.voice.phase, "Processing");
        assert_eq!(app.pending, 1);
        assert!(requests.try_recv().is_err());
        assert!(app.notice.as_ref().unwrap().1);
        assert!(app.device_access.job.is_none());
    }
    #[test]
    fn successful_device_setup_only_refreshes_inventory_and_preserves_live_work() {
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
        app.poll_device_access();
        assert!(matches!(requests.try_recv().unwrap(), Request::Snapshot));
        assert!(requests.try_recv().is_err());
        assert!(app.editor.dirty);
        assert_eq!(app.editor.snapshot.voice.phase, "Processing");
        assert_eq!(app.pending, 2);
        assert!(app.topology_pending);
        assert!(app.device_access.status.installed());
        assert!(app.notice.as_ref().unwrap().0.contains("Reconnect gear"));
    }
}
