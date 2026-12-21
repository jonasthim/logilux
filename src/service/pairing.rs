//! Connection-bound pairing approval and the receiver worker lifecycle.
use crate::{
    devices::pairing::{
        ModernPairingTarget, ModernReceiverConnection, ModernRemovalTarget, PairingChoice,
        PairingTarget, PairingWindow, ReceiverConnection, RemovalTarget,
    },
    error::{Error, Result},
    protocol::{PairingPhase, PairingProgress},
};
use std::{
    collections::{HashMap, hash_map::Entry},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU8, Ordering},
    },
    thread::{self, JoinHandle},
};
use uuid::Uuid;

struct Approval {
    token: Uuid,
    connection: PairingConnection,
    scope: ApprovalScope,
}

#[derive(Clone, PartialEq)]
enum PairingConnection {
    Legacy(ReceiverConnection),
    Modern(Box<ModernReceiverConnection>),
}

impl PairingConnection {
    fn check(&self) -> Result<()> {
        match self {
            Self::Legacy(connection) => connection.check(),
            Self::Modern(connection) => connection.check(),
        }
    }
}

#[derive(PartialEq, Eq)]
pub(super) enum ApprovalScope {
    Pair(Vec<PairingTarget>),
    Remove(Vec<RemovalTarget>),
    Modern {
        removal: Vec<ModernRemovalTarget>,
        pairing: Vec<ModernPairingTarget>,
    },
}

struct Job {
    cancel: Arc<AtomicBool>,
    stage: Arc<AtomicU8>,
    thread: JoinHandle<Result<PairingPhase>>,
}

#[derive(Default)]
pub(super) struct Controller {
    approvals: HashMap<String, Approval>,
    modern_connections: HashMap<String, ModernReceiverConnection>,
    job: Option<Job>,
    progress: Option<PairingProgress>,
    progress_connection: Option<PairingConnection>,
}

impl Controller {
    pub fn invalidate_approval(&mut self, device_id: &str) {
        self.approvals.remove(device_id);
    }

    pub fn invalidate_legacy_approval(&mut self, device_id: &str) {
        if self
            .approvals
            .get(device_id)
            .is_some_and(|approval| matches!(approval.connection, PairingConnection::Legacy(_)))
        {
            self.invalidate_approval(device_id);
        }
    }

    pub fn modern_observed(
        &mut self,
        device_id: &str,
        connections: &crate::devices::Connections,
    ) -> bool {
        self.modern_connections
            .retain(|_, receiver| receiver.matches_physical(connections));
        self.modern_connections.contains_key(device_id)
    }

    pub fn record_modern(
        &mut self,
        device_id: String,
        receiver: ModernReceiverConnection,
        connections: &crate::devices::Connections,
    ) {
        self.modern_connections
            .retain(|_, previous| previous.matches_physical(connections));
        self.invalidate_legacy_approval(&device_id);
        self.modern_connections.insert(device_id, receiver);
    }

    pub fn forget_modern(&mut self, device_id: &str) {
        self.modern_connections.remove(device_id);
    }

    pub fn approve(
        &mut self,
        device_id: String,
        connection: ReceiverConnection,
        scope: ApprovalScope,
    ) -> Uuid {
        self.approve_connection(device_id, PairingConnection::Legacy(connection), scope)
    }

    pub fn approve_modern(
        &mut self,
        device_id: String,
        connection: ModernReceiverConnection,
        targets: Vec<ModernRemovalTarget>,
        pairing: Vec<ModernPairingTarget>,
    ) -> Uuid {
        self.approve_connection(
            device_id,
            PairingConnection::Modern(Box::new(connection)),
            ApprovalScope::Modern {
                removal: targets,
                pairing,
            },
        )
    }

    fn approve_connection(
        &mut self,
        device_id: String,
        connection: PairingConnection,
        scope: ApprovalScope,
    ) -> Uuid {
        self.approvals
            .retain(|_, approval| approval.connection.check().is_ok());
        if let Some(approval) = self.approvals.get(&device_id)
            && approval.connection == connection
            && approval.scope == scope
        {
            return approval.token;
        }
        let token = Uuid::new_v4();
        self.approvals.insert(
            device_id,
            Approval {
                token,
                connection,
                scope,
            },
        );
        token
    }

    pub fn active(&self) -> bool {
        self.job
            .as_ref()
            .is_some_and(|job| !job.thread.is_finished())
    }

    pub fn blocks(&self, device_id: &str) -> bool {
        self.active()
            && self.progress.as_ref().is_some_and(|progress| {
                device_id == progress.device_id
                    || device_id
                        .strip_prefix(&progress.device_id)
                        .is_some_and(|suffix| suffix.starts_with(":hidpp:"))
            })
    }

    pub fn start(
        &mut self,
        device_id: String,
        token: Uuid,
        target: Option<PairingChoice>,
    ) -> Result<PairingProgress> {
        let Approval {
            connection, scope, ..
        } = self.take_approval(&device_id, token, |scope| match (scope, &target) {
            (ApprovalScope::Pair(pairing), None) => pairing.is_empty(),
            (ApprovalScope::Pair(pairing), Some(choice)) => {
                pairing.iter().any(|target| &target.choice == choice)
            }
            (ApprovalScope::Modern { pairing, .. }, Some(choice)) => pairing
                .iter()
                .any(|target| &target.candidate.choice == choice),
            _ => false,
        })?;
        match (scope, target) {
            (ApprovalScope::Pair(pairing), choice) => {
                let selected = choice
                    .as_ref()
                    .map(|choice| {
                        pairing
                            .into_iter()
                            .find(|target| &target.choice == choice)
                            .ok_or_else(|| Error::Unavailable("Refresh pairing choices".into()))
                    })
                    .transpose()?;
                self.start_job(
                    device_id,
                    connection,
                    PairingPhase::Preparing,
                    choice,
                    move |connection, cancel, window| {
                        let PairingConnection::Legacy(connection) = connection else {
                            return Err(Error::Unavailable(
                                "This receiver cannot open a pairing window".into(),
                            ));
                        };
                        let paired = connection.pair_empty(cancel, |stage| {
                            window.store(stage as u8, Ordering::Release)
                        })?;
                        match paired {
                            Some(slot) if selected.as_ref().is_some_and(|target| !target.matches(&slot)) => {
                                Err(Error::Unavailable(format!(
                                    "The receiver saved a different device (wireless PID {}). Refresh pairings before trying again.",
                                    slot.wireless_pid
                                )))
                            }
                            Some(slot) => Ok(PairingPhase::Paired(slot)),
                            None => Ok(PairingPhase::Cancelled),
                        }
                    },
                )
            }
            (ApprovalScope::Modern { pairing, .. }, Some(choice)) => {
                let selected = pairing
                    .into_iter()
                    .find(|target| target.candidate.choice == choice)
                    .ok_or_else(|| Error::Unavailable("Refresh pairing choices".into()))?;
                self.start_job(
                    device_id,
                    connection,
                    PairingPhase::Preparing,
                    Some(choice),
                    move |connection, cancel, window| {
                        let PairingConnection::Modern(connection) = connection else {
                            return Err(Error::Unavailable("Select a modern receiver".into()));
                        };
                        Ok(
                            guarded_modern_pair(&connection, &selected, cancel, |stage| {
                                window.store(stage as u8, Ordering::Release)
                            })?
                            .map_or(PairingPhase::Cancelled, PairingPhase::ModernPairingObserved),
                        )
                    },
                )
            }
            _ => Err(Error::Unavailable("Refresh pairing choices".into())),
        }
    }

    pub fn remove(&mut self, device_id: String, token: Uuid, slot: u8) -> Result<PairingProgress> {
        let Approval {
            connection, scope, ..
        } = self.take_approval(&device_id, token, |scope| match scope {
            ApprovalScope::Remove(targets) => targets.iter().any(|target| target.slot == slot),
            ApprovalScope::Modern { removal, .. } => {
                removal.iter().any(|target| target.slot == slot)
            }
            ApprovalScope::Pair(_) => false,
        })?;
        let missing = || Error::Unavailable("The selected slot is unavailable for removal".into());
        match scope {
            ApprovalScope::Remove(targets) => {
                let target = targets
                    .into_iter()
                    .find(|target| target.slot == slot)
                    .ok_or_else(missing)?;
                self.start_job(
                    device_id,
                    connection,
                    PairingPhase::Removing,
                    None,
                    move |connection, _, _| {
                        let PairingConnection::Legacy(connection) = connection else {
                            return Err(missing());
                        };
                        let remaining = connection.remove(&target)?;
                        Ok(PairingPhase::Removed { slot, remaining })
                    },
                )
            }
            ApprovalScope::Modern { removal, .. } => {
                let target = removal
                    .into_iter()
                    .find(|target| target.slot == slot)
                    .ok_or_else(missing)?;
                self.start_job(
                    device_id,
                    connection,
                    PairingPhase::Removing,
                    None,
                    move |connection, _, _| {
                        let PairingConnection::Modern(connection) = connection else {
                            return Err(missing());
                        };
                        let result = guarded_modern_remove(&connection, &target)?;
                        Ok(PairingPhase::RemovalAcknowledged {
                            slot,
                            observed: result.observed,
                            status: result.status,
                        })
                    },
                )
            }
            ApprovalScope::Pair(_) => Err(missing()),
        }
    }

    fn take_approval(
        &mut self,
        device_id: &str,
        token: Uuid,
        permitted: impl FnOnce(&ApprovalScope) -> bool,
    ) -> Result<Approval> {
        if self.active() {
            return Err(Error::Unavailable(
                "A receiver pairing operation is already active".into(),
            ));
        }
        if let Entry::Occupied(approval) = self.approvals.entry(device_id.to_owned())
            && approval.get().token == token
            && permitted(&approval.get().scope)
        {
            return Ok(approval.remove());
        }
        Err(Error::Unavailable(
            "Refresh this receiver’s pairing inventory".into(),
        ))
    }

    fn start_job(
        &mut self,
        device_id: String,
        connection: PairingConnection,
        phase: PairingPhase,
        target: Option<PairingChoice>,
        operate: impl FnOnce(PairingConnection, &AtomicBool, &AtomicU8) -> Result<PairingPhase>
        + Send
        + 'static,
    ) -> Result<PairingProgress> {
        connection.check()?;
        let observed = connection.clone();
        let cancel = Arc::new(AtomicBool::new(false));
        let stage = Arc::new(AtomicU8::new(0));
        let worker_cancel = Arc::clone(&cancel);
        let worker_stage = Arc::clone(&stage);
        let thread = thread::Builder::new()
            .name("receiver pairing".into())
            .spawn(move || operate(connection, &worker_cancel, &worker_stage))?;
        self.job = Some(Job {
            cancel,
            stage,
            thread,
        });
        let progress = PairingProgress {
            job_id: Uuid::new_v4(),
            device_id,
            phase,
            target,
        };
        self.progress = Some(progress.clone());
        self.progress_connection = Some(observed);
        Ok(progress)
    }

    pub fn progress(&mut self) -> Option<PairingProgress> {
        if self
            .job
            .as_ref()
            .is_some_and(|job| job.thread.is_finished())
        {
            self.finish();
        } else if let (Some(job), Some(progress)) = (&self.job, &mut self.progress) {
            let stage = job.stage.load(Ordering::Acquire);
            if stage == PairingWindow::Closing as u8 {
                progress.phase = PairingPhase::Verifying;
            } else if stage == PairingWindow::Open as u8
                && progress.phase == PairingPhase::Preparing
            {
                progress.phase = PairingPhase::Open;
            }
        }
        if self.job.is_none()
            && self
                .progress_connection
                .as_ref()
                .is_some_and(|connection| connection.check().is_err())
        {
            self.progress_connection = None;
            self.progress = None;
        }
        self.progress.clone()
    }

    pub fn cancel(&mut self, job_id: Uuid) -> Result<PairingProgress> {
        if self
            .progress
            .as_ref()
            .is_none_or(|progress| progress.job_id != job_id)
        {
            return Err(Error::Unavailable(
                "This pairing session is no longer current".into(),
            ));
        }
        if let (Some(job), Some(progress)) = (&self.job, &mut self.progress)
            && !job.thread.is_finished()
            && job.stage.load(Ordering::Acquire) != PairingWindow::Closing as u8
        {
            if progress.phase == PairingPhase::Removing {
                return Err(Error::Unavailable(
                    "Wait for the receiver to confirm removal".into(),
                ));
            }
            job.cancel.store(true, Ordering::Relaxed);
            progress.phase = PairingPhase::Cancelling;
        }
        self.progress()
            .ok_or_else(|| Error::Unavailable("The selected USB receiver changed".into()))
    }

    pub fn stop(&mut self) {
        if let Some(job) = &self.job {
            job.cancel.store(true, Ordering::Relaxed);
        }
        self.finish();
    }

    fn finish(&mut self) {
        let Some(job) = self.job.take() else { return };
        let result = match job.thread.join() {
            Ok(Ok(phase)) => phase,
            Ok(Err(error)) => PairingPhase::Failed(error.to_string()),
            Err(_) => PairingPhase::Failed(
                "The pairing worker stopped unexpectedly. Read the receiver’s paired slots again."
                    .into(),
            ),
        };
        if let Some(progress) = &mut self.progress {
            progress.phase = result;
        }
    }
}

// A delayed acknowledgement can survive both the request and a daemon restart.
// Reserving the ID before opening the command handle makes that uncertainty
// durable on the same physical receiver.
fn guarded_modern_remove(
    connection: &ModernReceiverConnection,
    target: &ModernRemovalTarget,
) -> Result<crate::devices::pairing::ModernRemovalResult> {
    let (endpoint, observed) = connection.journal_endpoint()?;
    let boot = super::boot_id()?;
    let journal = super::lighting_journal::Journal::acquire(endpoint, 0xff, &boot, observed)?;
    connection.check()?;
    let mut ids = journal.read()?;
    let software_id = ids.available(None).ok_or_else(|| {
        Error::Unavailable("Reconnect the receiver before trying another removal".into())
    })?;
    let mut in_flight = ids;
    in_flight.retire(software_id);
    journal.write(in_flight)?;
    let result = connection.remove(target, software_id, &mut ids);
    connection.check()?;
    journal.write(ids)?;
    result
}

fn guarded_modern_pair(
    connection: &ModernReceiverConnection,
    target: &ModernPairingTarget,
    cancel: &AtomicBool,
    window: impl FnMut(PairingWindow),
) -> Result<Option<crate::devices::pairing::PairingSlot>> {
    let (endpoint, observed) = connection.journal_endpoint()?;
    let boot = super::boot_id()?;
    let journal = super::lighting_journal::Journal::acquire(endpoint, 0xff, &boot, observed)?;
    connection.check()?;
    let mut ids = journal.read()?;
    let software_id = ids.available(None).ok_or_else(|| {
        Error::Unavailable("Reconnect the receiver before trying another pairing".into())
    })?;
    // A lost open acknowledgement requires a different command ID to close
    // the same receiver. Reserve both before allowing the window to open.
    if ids.available(Some(software_id)).is_none() {
        return Err(Error::Unavailable(
            "Reconnect the receiver before opening another pairing window".into(),
        ));
    }
    journal.write(ids.reserve_lighting())?;
    let result = connection.pair(target, software_id, &mut ids, cancel, window);
    connection.check()?;
    journal.write(ids)?;
    result
}

impl Drop for Controller {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::symlink};

    fn observed_receiver(
        sysfs: &std::path::Path,
    ) -> (String, ReceiverConnection, std::path::PathBuf) {
        let usb = sysfs.join("devices/usb-test/1-1");
        let interface = usb.join("1-1:1.2");
        let endpoint = interface.join("test-hid");
        fs::create_dir_all(&endpoint).unwrap();
        fs::write(usb.join("idVendor"), "046d\n").unwrap();
        fs::write(usb.join("idProduct"), "c539\n").unwrap();
        fs::write(interface.join("bInterfaceNumber"), "02\n").unwrap();
        let event = endpoint.join("uevent");
        fs::write(&event, "HID_ID=0003:0000046D:0000C539\n").unwrap();
        fs::write(
            endpoint.join("report_descriptor"),
            [
                0x06, 0x00, 0xff, 0x85, 0x10, 0x75, 0x08, 0x95, 0x06, 0x81, 0x02, 0x91, 0x02, 0x85,
                0x11, 0x95, 0x13, 0x81, 0x02, 0x91, 0x02,
            ],
        )
        .unwrap();
        let class = sysfs.join("class/hidraw/hidraw999999");
        fs::create_dir_all(&class).unwrap();
        symlink(endpoint, class.join("device")).unwrap();
        let (devices, connections) = crate::devices::discover_with_connections(sysfs);
        let device = devices.first().unwrap();
        let connection = ReceiverConnection::observe(sysfs, &connections, device).unwrap();
        (device.id.clone(), connection, event)
    }

    #[test]
    fn approval_is_scoped_to_one_receiver_and_consumed_when_started() {
        let root = tempfile::tempdir().unwrap();
        let (id, connection, _) = observed_receiver(root.path());
        let mut controller = Controller::default();
        let token = controller.approve(id.clone(), connection, ApprovalScope::Pair(Vec::new()));
        assert!(
            controller
                .start("different-receiver".into(), token, None)
                .is_err()
        );
        assert!(controller.start(id.clone(), Uuid::new_v4(), None).is_err());
        assert!(!controller.active());
        assert!(controller.start(id.clone(), token, None).is_ok());
        controller.stop();
        assert!(controller.start(id, token, None).is_err());
    }

    #[test]
    fn known_legacy_pairing_approval_requires_the_exact_selected_model() {
        let root = tempfile::tempdir().unwrap();
        let (id, connection, _) = observed_receiver(root.path());
        let candidates = crate::devices::pairing::candidate_targets(
            "046d:c539",
            crate::devices::pairing::PairingMethod::Standard,
        );
        let choice = candidates
            .iter()
            .find(|target| target.choice.model_id == "g703")
            .unwrap()
            .choice
            .clone();
        let mut controller = Controller::default();
        let token = controller.approve(id.clone(), connection, ApprovalScope::Pair(candidates));
        assert!(controller.start(id.clone(), token, None).is_err());
        let mut other = choice.clone();
        other.model_id = "g305".into();
        assert!(controller.start(id.clone(), token, Some(other)).is_err());
        let progress = controller
            .start(id.clone(), token, Some(choice.clone()))
            .unwrap();
        assert_eq!(progress.target, Some(choice.clone()));
        controller.stop();
        assert!(controller.start(id, token, Some(choice)).is_err());
    }

    #[test]
    fn approval_cannot_start_after_connection_replacement() {
        let root = tempfile::tempdir().unwrap();
        let (id, connection, event) = observed_receiver(root.path());
        let mut controller = Controller::default();
        let token = controller.approve(id.clone(), connection, ApprovalScope::Pair(Vec::new()));
        fs::write(
            event,
            "HID_ID=0003:0000046D:0000C539\nHID_UNIQ=replacement\n",
        )
        .unwrap();
        let error = controller.start(id, token, None).unwrap_err();
        assert!(error.to_string().contains("USB receiver changed"));
        assert!(!controller.active());
    }

    #[test]
    fn modern_feature_observation_revokes_only_legacy_approval_and_survives_read_failure() {
        let root = tempfile::tempdir().unwrap();
        let (id, legacy, event) = observed_receiver(root.path());
        let (devices, connections) = crate::devices::discover_with_connections(root.path());
        let modern =
            ModernReceiverConnection::observe(root.path(), &connections, &devices[0]).unwrap();
        let mut controller = Controller::default();
        let old_token =
            controller.approve(id.clone(), legacy.clone(), ApprovalScope::Pair(Vec::new()));
        let other_token =
            controller.approve("other".into(), legacy, ApprovalScope::Pair(Vec::new()));
        controller.record_modern(id.clone(), modern.clone(), &connections);
        assert!(controller.take_approval(&id, old_token, |_| true).is_err());
        assert!(controller.modern_observed(&id, &connections));
        controller.invalidate_approval(&id);
        assert!(controller.modern_observed(&id, &connections));
        let modern_token =
            controller.approve_modern(id.clone(), modern.clone(), Vec::new(), Vec::new());
        controller.record_modern(id.clone(), modern, &connections);
        assert!(
            controller
                .take_approval(&id, modern_token, |_| true)
                .is_ok()
        );
        assert!(
            controller
                .take_approval("other", other_token, |_| true)
                .is_ok()
        );

        // A HID interface can be rebound while its physical USB parent stays present.
        let endpoint = event.parent().unwrap();
        let rebound = endpoint.with_file_name("rebound-hid");
        fs::rename(endpoint, &rebound).unwrap();
        let class = root.path().join("class/hidraw/hidraw999999/device");
        fs::remove_file(&class).unwrap();
        symlink(rebound, class).unwrap();
        let (rebound_devices, rebound_connections) =
            crate::devices::discover_with_connections(root.path());
        assert_eq!(id, rebound_devices[0].id);
        assert!(controller.modern_observed(&id, &rebound_connections));

        let replacement = tempfile::tempdir().unwrap();
        let (replacement_id, _, _) = observed_receiver(replacement.path());
        assert_eq!(id, replacement_id);
        let (_, replacement_connections) =
            crate::devices::discover_with_connections(replacement.path());
        assert!(!controller.modern_observed(&id, &replacement_connections));
        assert!(!controller.modern_observed(&id, &connections));
    }

    #[test]
    fn refreshing_inventory_keeps_other_receivers_approved() {
        let root = tempfile::tempdir().unwrap();
        let (id, connection, _) = observed_receiver(root.path());
        let other_root = tempfile::tempdir().unwrap();
        let (_, other, _) = observed_receiver(other_root.path());
        let mut controller = Controller::default();
        let token = controller.approve(
            id.clone(),
            connection.clone(),
            ApprovalScope::Pair(Vec::new()),
        );
        let other_token =
            controller.approve("other".into(), other, ApprovalScope::Pair(Vec::new()));
        assert_eq!(
            controller.approve(id.clone(), connection, ApprovalScope::Pair(Vec::new())),
            token
        );
        controller.invalidate_approval("other");
        assert!(
            controller
                .take_approval("other", other_token, |_| true)
                .is_err()
        );
        assert!(controller.take_approval(&id, token, |_| true).is_ok());
        assert!(controller.take_approval(&id, token, |_| true).is_err());
    }
}
