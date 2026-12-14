//! Bind an offered firmware version to the USB connection the user checked.
use crate::{
    devices::{
        Connections, Device,
        firmware::updates::{self, CheckedTarget, ConfirmedOffer, InstallResult, UpdateCheck},
    },
    error::{Error, Result},
    protocol::{FirmwareApproval, FirmwareInstallPhase, FirmwareInstallProgress},
};
use std::{
    collections::BTreeMap,
    path::Path,
    sync::{Arc, mpsc},
};
use uuid::Uuid;

struct Approval {
    token: Uuid,
    device: Device,
    connections: Connections,
    installed: String,
    target: CheckedTarget,
}

#[derive(Default)]
pub(super) struct InstallController {
    approvals: BTreeMap<String, Approval>,
    result: Option<mpsc::Receiver<WorkerUpdate>>,
    progress: Option<FirmwareInstallProgress>,
    job_connection: Option<Arc<Approval>>,
}

enum WorkerUpdate {
    WaitingForDaemon,
    Finished(Result<InstallResult>),
}

impl InstallController {
    pub fn invalidate(&mut self, device_id: &str) {
        self.approvals.remove(device_id);
    }

    pub fn clear_result(&mut self, device_id: &str) {
        if !self.active()
            && self
                .progress
                .as_ref()
                .is_some_and(|job| job.device_id == device_id)
        {
            self.progress = None;
            self.job_connection = None;
        }
    }

    pub fn approve(
        &mut self,
        sysfs: &Path,
        device: Device,
        connections: Connections,
        check: &UpdateCheck,
        target: Option<CheckedTarget>,
    ) -> Option<FirmwareApproval> {
        self.approvals.retain(|_, approval| {
            approval
                .connections
                .current_usb_path(sysfs, &approval.device)
                .is_some()
        });
        let (
            UpdateCheck::Available {
                installed: Some(installed),
                versions,
            },
            Some(target),
        ) = (check, target)
        else {
            self.invalidate(&device.id);
            return None;
        };
        let eligible: Vec<_> = versions
            .iter()
            .filter(|version| *version != installed && target.versions.contains_key(*version))
            .cloned()
            .collect();
        if eligible.is_empty() {
            self.invalidate(&device.id);
            return None;
        }
        let token = Uuid::new_v4();
        self.approvals.insert(
            device.id.clone(),
            Approval {
                token,
                device,
                connections,
                installed: installed.clone(),
                target,
            },
        );
        Some(FirmwareApproval {
            token,
            versions: eligible,
        })
    }

    pub fn active(&self) -> bool {
        self.result.is_some()
    }

    pub fn progress(&self, sysfs: &Path) -> Option<FirmwareInstallProgress> {
        let mut progress = self.progress.clone()?;
        if progress.phase == FirmwareInstallPhase::Verified
            && !self.job_connection.as_ref().is_some_and(|observed| {
                observed
                    .connections
                    .current_usb_path(sysfs, &observed.device)
                    .is_some()
            })
        {
            progress.phase = FirmwareInstallPhase::CheckAgain;
        }
        Some(progress)
    }

    pub fn start(
        &mut self,
        sysfs: &Path,
        device_id: String,
        token: Uuid,
        version: String,
    ) -> Result<FirmwareInstallProgress> {
        if self.active() {
            return Err(Error::Unavailable(
                "A firmware installation is already running".into(),
            ));
        }
        self.approvals
            .get(&device_id)
            .filter(|approval| {
                approval.token == token
                    && approval.installed != version
                    && approval.target.versions.contains_key(&version)
                    && approval
                        .connections
                        .current_usb_path(sysfs, &approval.device)
                        .is_some()
            })
            .ok_or_else(|| {
                Error::Unavailable(
                    "Check for firmware updates again on this device before installing".into(),
                )
            })?;
        let approval = Arc::new(self.approvals.remove(&device_id).expect("validated offer"));
        let job_connection = Arc::clone(&approval);
        let progress = FirmwareInstallProgress {
            device_id,
            requested_version: version.clone(),
            phase: FirmwareInstallPhase::Running,
        };
        let sysfs = sysfs.to_owned();
        let (sender, receiver) = mpsc::channel();
        std::thread::Builder::new()
            .name("firmware-install".into())
            .spawn(move || {
                let outcome = updates::install(
                    &sysfs,
                    &approval.connections,
                    &approval.device,
                    &approval.installed,
                    &version,
                    Some(ConfirmedOffer {
                        target_id: &approval.target.id,
                        checksum: &approval.target.versions[&version],
                    }),
                    || {
                        let _ = sender.send(WorkerUpdate::WaitingForDaemon);
                    },
                );
                let _ = sender.send(WorkerUpdate::Finished(outcome));
            })?;
        self.result = Some(receiver);
        self.progress = Some(progress.clone());
        self.job_connection = Some(job_connection);
        Ok(progress)
    }

    pub fn poll(&mut self) {
        let Some(result) = &self.result else {
            return;
        };
        let outcome = match result.try_recv() {
            Ok(WorkerUpdate::WaitingForDaemon) => {
                if let Some(progress) = &mut self.progress {
                    progress.phase = FirmwareInstallPhase::WaitingForDaemon;
                }
                return;
            }
            Ok(WorkerUpdate::Finished(outcome)) => outcome,
            Err(mpsc::TryRecvError::Disconnected) => Err(Error::Unavailable(
                "The firmware worker ended early. Check the installed version before retrying."
                    .into(),
            )),
            Err(mpsc::TryRecvError::Empty) => return,
        };
        let phase = match outcome {
            Ok(InstallResult::Verified) => FirmwareInstallPhase::Verified,
            Ok(InstallResult::CheckAgain) => FirmwareInstallPhase::CheckAgain,
            Err(error) => FirmwareInstallPhase::Failed(error.to_string()),
        };
        self.result = None;
        if let Some(progress) = &mut self.progress {
            progress.phase = phase;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::symlink};

    #[test]
    fn firmware_confirmation_uses_only_checked_versions_on_the_original_connection() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let usb = root.join("devices/usb5/5-2");
        let interface = usb.join("5-2:1.0");
        let video = root.join("class/video4linux/video0");
        let bus = root.join("bus/usb/devices");
        for path in [&interface, &video, &bus] {
            fs::create_dir_all(path).unwrap();
        }
        for (attr, value) in [
            ("idVendor", "046d"),
            ("idProduct", "086b"),
            ("busnum", "5"),
            ("devnum", "14"),
        ] {
            fs::write(usb.join(attr), format!("{value}\n")).unwrap();
        }
        symlink(interface, video.join("device")).unwrap();
        symlink(&usb, bus.join("5-2")).unwrap();
        let (mut devices, connections) = crate::devices::discover_with_connections(root);
        assert_eq!(devices.len(), 1);
        let device = devices.pop().unwrap();
        let id = device.id.clone();
        let mut controller = InstallController::default();
        let checked = UpdateCheck::Available {
            installed: Some("1.0".into()),
            versions: vec!["2.0".into(), "3.0".into()],
        };
        let selected = CheckedTarget {
            id: "1".repeat(40),
            versions: [("2.0".into(), "a".repeat(64))].into(),
        };
        let approval = controller
            .approve(root, device, connections, &checked, Some(selected))
            .unwrap();
        assert_eq!(approval.versions, ["2.0"]);
        assert!(
            controller
                .start(root, id.clone(), Uuid::new_v4(), "2.0".into())
                .is_err()
        );
        assert!(
            controller
                .start(root, id.clone(), approval.token, "3.0".into())
                .is_err()
        );
        fs::write(usb.join("devnum"), "15\n").unwrap();
        assert!(
            controller
                .start(root, id.clone(), approval.token, "2.0".into())
                .is_err()
        );
        assert!(!controller.active());

        controller.job_connection = controller.approvals.remove(&id).map(Arc::new);
        controller.progress = Some(FirmwareInstallProgress {
            device_id: id,
            requested_version: "2.0".into(),
            phase: FirmwareInstallPhase::Verified,
        });
        assert_eq!(
            controller.progress(root).unwrap().phase,
            FirmwareInstallPhase::CheckAgain
        );
    }
}
