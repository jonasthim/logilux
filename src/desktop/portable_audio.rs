use super::*;
use crate::portable_audio::Installer;
use std::sync::mpsc::{self, TryRecvError};

pub(super) struct Setup {
    installer: Option<Installer>,
    installed: bool,
    job: Option<Receiver<std::result::Result<(), String>>>,
}

impl Default for Setup {
    fn default() -> Self {
        let installer = Installer::from_running_app();
        let installed = installer.as_ref().is_some_and(Installer::installed);
        Self {
            installer,
            installed,
            job: None,
        }
    }
}

impl App {
    pub(super) fn portable_audio_card(&mut self, ui: &mut egui::Ui) {
        let Some(installer) = self.portable_audio.installer.as_ref() else {
            return;
        };
        ui.add_space(12.);
        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(title("Direct audio setup", 14.));
            ui.label(RichText::new(
                "Use stereo EQ and microphone effects on your existing devices. Sign out and back in after setup.",
            ).color(MUTED).small());
            if self.portable_audio.job.is_some() {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Updating audio setup…");
                });
                return;
            }
            ui.horizontal_wrapped(|ui| {
                let action = if self.portable_audio.installed {
                    "Update direct audio setup"
                } else {
                    "Set up direct audio"
                };
                let install = if ui.add(widgets::primary(action)).clicked() {
                    true
                } else if self.portable_audio.installed
                    && ui.button("Remove setup").clicked()
                {
                    false
                } else {
                    return;
                };
                let installer = installer.clone();
                let ctx = ui.ctx().clone();
                let (tx, rx) = mpsc::channel();
                self.portable_audio.job = Some(rx);
                std::thread::spawn(move || {
                    let _ = tx.send(installer.apply(install).map_err(|error| error.to_string()));
                    ctx.request_repaint();
                });
            });
        });
    }

    pub(super) fn poll_portable_audio(&mut self) {
        let result = match self.portable_audio.job.as_ref().map(Receiver::try_recv) {
            None | Some(Err(TryRecvError::Empty)) => return,
            Some(Ok(result)) => result,
            Some(Err(TryRecvError::Disconnected)) => Err("Direct audio setup stopped.".into()),
        };
        self.portable_audio.job = None;
        self.portable_audio.installed = self
            .portable_audio
            .installer
            .as_ref()
            .is_some_and(Installer::installed);
        self.notice = Some(match result {
            Ok(()) if self.portable_audio.installed => (
                "Direct audio setup installed. Sign out and back in to enable it.".into(),
                false,
            ),
            Ok(()) => (
                "Direct audio setup removed. Sign out and back in to apply the change.".into(),
                false,
            ),
            Err(error) => (error, true),
        });
    }
}
