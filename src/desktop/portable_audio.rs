use super::*;
use crate::portable_audio::{Installer, SetupStatus};
use std::sync::mpsc::{self, TryRecvError};

pub(super) struct Setup {
    installer: Option<Installer>,
    status: SetupStatus,
    different_native_policy: bool,
    job: Option<Receiver<std::result::Result<(), String>>>,
}

impl Default for Setup {
    fn default() -> Self {
        let installer = Installer::from_running_app();
        let status = installer
            .as_ref()
            .map(Installer::status)
            .unwrap_or_default();
        let different_native_policy = installer
            .as_ref()
            .is_some_and(Installer::different_native_policy);
        Self {
            installer,
            status,
            different_native_policy,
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
            match self.portable_audio.status {
                SetupStatus::NotInstalled => {}
                SetupStatus::Current => {
                    ui.label(RichText::new("Audio files match this AppImage.").color(MUTED).small());
                }
                SetupStatus::NeedsUpdate => {
                    ui.label(RichText::new("Update the audio files to match this AppImage.").color(MUTED).small());
                }
            }
            if self.portable_audio.different_native_policy {
                ui.label(RichText::new(
                    "The native Logilux package has a different audio policy and takes precedence in the standard audio setup.",
                ).color(MUTED).small());
            }
            if self.portable_audio.job.is_some() {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Updating audio setup…");
                });
                return;
            }
            ui.horizontal_wrapped(|ui| {
                let action = if self.portable_audio.status.installed() {
                    "Update direct audio setup"
                } else {
                    "Set up direct audio"
                };
                let install = if ui.add(widgets::primary(action)).clicked() {
                    true
                } else if self.portable_audio.status.installed()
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
        if let Some(installer) = &self.portable_audio.installer {
            self.portable_audio.status = installer.status();
            self.portable_audio.different_native_policy = installer.different_native_policy();
        }
        self.notice = Some(match result {
            Ok(()) if self.portable_audio.status == SetupStatus::Current => (
                "Audio files match this AppImage. Sign out and back in to enable them.".into(),
                false,
            ),
            Ok(()) if self.portable_audio.status == SetupStatus::NotInstalled => (
                "Direct audio setup removed. Sign out and back in to apply the change.".into(),
                false,
            ),
            Ok(()) => ("The audio files still need an update.".into(), true),
            Err(error) => (error, true),
        });
    }
}
