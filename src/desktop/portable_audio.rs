use super::*;
use crate::portable_audio::{Installer, SetupStatus};
use std::sync::mpsc::{self, TryRecvError};

struct Readout {
    status: SetupStatus,
    different_native_policy: bool,
}

struct JobResult {
    files: Readout,
    change: Option<std::result::Result<(), String>>,
}

pub(super) struct Setup {
    installer: Option<Installer>,
    readout: Option<Readout>,
    job: Option<Receiver<JobResult>>,
    active: bool,
    refresh_pending: bool,
}

impl Default for Setup {
    fn default() -> Self {
        Self {
            installer: Installer::from_running_app(),
            readout: None,
            job: None,
            active: false,
            refresh_pending: false,
        }
    }
}

impl Setup {
    pub(super) fn available(&self) -> bool {
        self.installer.is_some()
    }

    fn start(&mut self, ctx: &egui::Context, install: Option<bool>) {
        let Some(installer) = self.installer.clone() else {
            return;
        };
        let ctx = ctx.clone();
        let (tx, rx) = mpsc::channel();
        self.job = Some(rx);
        std::thread::spawn(move || {
            let change =
                install.map(|install| installer.apply(install).map_err(|error| error.to_string()));
            let files = Readout {
                status: installer.status(),
                different_native_policy: installer.different_native_policy(),
            };
            let _ = tx.send(JobResult { files, change });
            ctx.request_repaint();
        });
    }
}

impl App {
    pub(super) fn direct_audio_setup_link(&mut self, ui: &mut egui::Ui) {
        if self.portable_audio.available() && ui.button("Open direct audio setup").clicked() {
            self.page = Page::Settings;
        }
    }

    pub(super) fn portable_audio_card(&mut self, ui: &mut egui::Ui) {
        if !self.portable_audio.available() {
            return;
        }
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
                    ui.label("Checking audio setup…");
                });
                return;
            }
            let Some(files) = &self.portable_audio.readout else {
                return;
            };
            match files.status {
                SetupStatus::NotInstalled => {}
                SetupStatus::Current => {
                    ui.label(RichText::new("Audio files match this AppImage.").color(MUTED).small());
                }
                SetupStatus::NeedsUpdate => {
                    ui.label(RichText::new("Update the audio files to match this AppImage.").color(MUTED).small());
                }
            }
            if files.different_native_policy {
                ui.label(RichText::new(
                    "The system-installed Logilux audio policy takes precedence in the standard setup. Install a native package that matches this AppImage, then sign out and back in.",
                ).color(MUTED).small());
            }
            let installed = files.status.installed();
            ui.horizontal_wrapped(|ui| {
                let action = if installed {
                    "Update direct audio setup"
                } else {
                    "Set up direct audio"
                };
                let install = if ui.add(widgets::primary(action)).clicked() {
                    true
                } else if installed && ui.button("Remove setup").clicked() {
                    false
                } else {
                    return;
                };
                self.portable_audio.start(ui.ctx(), Some(install));
            });
        });
    }

    pub(super) fn poll_portable_audio(&mut self, ctx: &egui::Context) {
        let setup = &mut self.portable_audio;
        let active = self.page == Page::Settings && ctx.input(|input| input.focused);
        setup.refresh_pending |= active && !setup.active;
        setup.active = active;

        match setup.job.as_ref().map(Receiver::try_recv) {
            Some(Ok(JobResult { files, change })) => {
                setup.job = None;
                if let Some(result) = change {
                    self.notice = Some(match result {
                        Ok(()) if files.status == SetupStatus::Current
                            && files.different_native_policy =>
                        {
                            (
                                "AppImage audio files updated. The native Logilux audio policy still takes precedence in the standard setup."
                                    .into(),
                                false,
                            )
                        }
                        Ok(()) if files.status == SetupStatus::Current => (
                            "Audio files match this AppImage. Sign out and back in to enable them."
                                .into(),
                            false,
                        ),
                        Ok(()) if files.status == SetupStatus::NotInstalled => (
                            "Direct audio setup removed. Sign out and back in to apply the change."
                                .into(),
                            false,
                        ),
                        Ok(()) => ("The audio files still need an update.".into(), true),
                        Err(error) => (error, true),
                    });
                }
                setup.readout = Some(files);
            }
            Some(Err(TryRecvError::Disconnected)) => {
                setup.job = None;
                setup.readout = None;
                self.notice = Some(("Direct audio setup stopped.".into(), true));
            }
            None | Some(Err(TryRecvError::Empty)) => {}
        }
        if active && setup.refresh_pending && setup.job.is_none() {
            setup.refresh_pending = false;
            setup.start(ctx, None);
        }
    }
}
