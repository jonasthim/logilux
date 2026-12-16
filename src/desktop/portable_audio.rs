use super::{audio_session::DevicesAfterRestart, *};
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
    restart_program: Option<&'static str>,
    restart_job: Option<Receiver<crate::error::Result<DevicesAfterRestart>>>,
    pub(super) restart_confirmation: bool,
    readout: Option<Readout>,
    job: Option<Receiver<JobResult>>,
    active: bool,
    refresh_pending: bool,
}

impl Default for Setup {
    fn default() -> Self {
        let installer = Installer::from_running_app();
        Self {
            restart_program: audio_session::systemctl()
                .filter(|_| installer.is_none() || audio_session::portable_restart_available()),
            installer,
            restart_job: None,
            restart_confirmation: false,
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
        if self.portable_audio.available() {
            if ui.button("Open direct audio setup").clicked() {
                self.page = Page::Settings;
            }
        } else {
            self.audio_restart_control(ui, false);
        }
    }

    fn audio_restart_control(&mut self, ui: &mut egui::Ui, primary: bool) {
        if self.portable_audio.restart_job.is_some() {
            ui.label(RichText::new("Restarting audio…").small().color(MUTED));
        } else if self.portable_audio.restart_program.is_some() {
            let label = "Restart audio session…";
            let button = if primary {
                widgets::primary(label)
            } else {
                egui::Button::new(label)
            };
            if ui.add(button).clicked() {
                self.portable_audio.restart_confirmation = true;
            }
        }
    }

    pub(super) fn audio_restart_dialog(&mut self, ctx: &egui::Context) {
        let mut restart = false;
        let mut cancel = false;
        let modal = egui::Modal::new(egui::Id::unique("restart_audio_session")).show(ctx, |ui| {
            ui.set_max_width(360.);
            ui.heading("Restart audio session?");
            if self.portable_audio.available() {
                ui.label("Your user service manager will reload the AppImage audio configuration and restart PipeWire and WirePlumber, including PipeWire’s PulseAudio service if it is running.");
            } else {
                ui.label("WirePlumber will reload its configuration.");
            }
            ui.label("This can briefly interrupt calls, recordings and playback.");
            ui.horizontal_wrapped(|ui| {
                cancel = ui.button("Cancel").clicked();
                restart = ui.add(widgets::primary("Restart audio")).clicked();
            });
        });
        if restart || cancel || modal.should_close() {
            self.portable_audio.restart_confirmation = false;
        }
        if restart && let Some(program) = self.portable_audio.restart_program {
            let (tx, rx) = mpsc::channel();
            let ctx = ctx.clone();
            let installer = self.portable_audio.installer.clone();
            self.portable_audio.restart_job = Some(rx);
            std::thread::spawn(move || {
                let result = if installer
                    .as_ref()
                    .is_some_and(|installer| !installer.ready_to_reload())
                {
                    Err(crate::error::Error::Unavailable(
                        "Audio setup changed. Check Settings and try again.".into(),
                    ))
                } else {
                    audio_session::restart(program, installer.as_ref())
                };
                let _ = tx.send(result);
                ctx.request_repaint();
            });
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
                "Use stereo EQ and microphone effects on your existing devices.",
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
            let status = files.status;
            let different_native_policy = files.different_native_policy;
            let can_restart = status == SetupStatus::Current
                && !different_native_policy
                && self.portable_audio.restart_program.is_some();
            match status {
                SetupStatus::NotInstalled => {}
                SetupStatus::Current => {
                    ui.label(RichText::new("Audio files match this AppImage.").color(MUTED).small());
                }
                SetupStatus::NeedsUpdate => {
                    ui.label(RichText::new("Update the audio files to match this AppImage.").color(MUTED).small());
                }
            }
            if different_native_policy {
                ui.label(RichText::new(
                    "The system-installed Logilux audio policy takes precedence in the standard setup. Install a native package that matches this AppImage, then sign out and back in.",
                ).color(MUTED).small());
            }
            if status == SetupStatus::Current && !different_native_policy && !can_restart {
                ui.label(RichText::new("Sign out and back in to enable the audio component.").color(MUTED).small());
            }
            if self.portable_audio.restart_job.is_some() {
                self.audio_restart_control(ui, true);
                return;
            }
            let installed = status.installed();
            ui.horizontal_wrapped(|ui| {
                if can_restart {
                    self.audio_restart_control(ui, true);
                }
                let action = if installed {
                    "Update direct audio setup"
                } else {
                    "Set up direct audio"
                };
                let setup_button = if can_restart {
                    egui::Button::new(action)
                } else {
                    widgets::primary(action)
                };
                let install = if ui.add(setup_button).clicked() {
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
        match setup.restart_job.as_ref().map(Receiver::try_recv) {
            Some(Ok(result)) => {
                setup.restart_job = None;
                setup.refresh_pending |= setup.available();
                self.notice = Some(match result {
                    Ok(DevicesAfterRestart::Returned) => (
                        "Audio devices are back. Stop and start the Logilux effect to check direct audio.".into(),
                        false,
                    ),
                    Ok(DevicesAfterRestart::WaitingForPrevious) => (
                        "Audio services restarted. Check sound settings for your previous input and output.".into(),
                        true,
                    ),
                    Ok(DevicesAfterRestart::DefaultsChanged) => (
                        "Default audio selection changed. Check the input and output in sound settings.".into(),
                        true,
                    ),
                    Ok(DevicesAfterRestart::PreviousUnknown) => (
                        "Audio services restarted. Check your default input and output in sound settings.".into(),
                        false,
                    ),
                    Err(error) => (format!("Could not verify the audio restart. {error}"), true),
                });
            }
            Some(Err(TryRecvError::Disconnected)) => {
                setup.restart_job = None;
                self.notice = Some(("Could not verify the audio restart.".into(), true));
            }
            None | Some(Err(TryRecvError::Empty)) => {}
        }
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
                            "Audio files updated.".into(),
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
