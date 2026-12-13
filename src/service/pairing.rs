//! Connection-bound pairing approval and the receiver worker lifecycle.
use crate::{
    devices::pairing::ReceiverConnection,
    error::{Error, Result},
    protocol::{PairingPhase, PairingProgress},
};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
};
use uuid::Uuid;

struct Approval {
    device_id: String,
    token: Uuid,
    connection: ReceiverConnection,
}

struct Job {
    cancel: Arc<AtomicBool>,
    opened: Arc<AtomicBool>,
    thread: JoinHandle<Result<Option<crate::devices::pairing::LegacyPairedSlot>>>,
}

#[derive(Default)]
pub(super) struct Controller {
    approval: Option<Approval>,
    job: Option<Job>,
    progress: Option<PairingProgress>,
    progress_connection: Option<ReceiverConnection>,
}

impl Controller {
    pub fn invalidate_approval(&mut self) {
        self.approval = None;
    }

    pub fn approve(&mut self, device_id: String, connection: ReceiverConnection) -> Uuid {
        let token = Uuid::new_v4();
        self.approval = Some(Approval {
            device_id,
            token,
            connection,
        });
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

    pub fn start(&mut self, device_id: String, token: Uuid) -> Result<PairingProgress> {
        if self.active() {
            return Err(Error::Unavailable(
                "A receiver pairing window is already active".into(),
            ));
        }
        let Approval { connection, .. } = self
            .approval
            .take_if(|approval| approval.device_id == device_id && approval.token == token)
            .ok_or_else(|| {
                Error::Unavailable("Read this receiver’s empty pairing inventory again".into())
            })?;
        connection.check()?;
        let observed = connection.clone();
        let cancel = Arc::new(AtomicBool::new(false));
        let opened = Arc::new(AtomicBool::new(false));
        let worker_cancel = Arc::clone(&cancel);
        let worker_opened = Arc::clone(&opened);
        let thread = thread::Builder::new()
            .name("receiver pairing".into())
            .spawn(move || {
                connection.pair_empty(&worker_cancel, || {
                    worker_opened.store(true, Ordering::Release)
                })
            })?;
        self.job = Some(Job {
            cancel,
            opened,
            thread,
        });
        let progress = PairingProgress {
            job_id: Uuid::new_v4(),
            device_id,
            phase: PairingPhase::Preparing,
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
        } else if let (Some(job), Some(progress)) = (&self.job, &mut self.progress)
            && progress.phase == PairingPhase::Preparing
            && job.opened.load(Ordering::Acquire)
        {
            progress.phase = PairingPhase::Open;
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
        {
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
            Ok(Ok(Some(slot))) => PairingPhase::Paired(slot),
            Ok(Ok(None)) => PairingPhase::Cancelled,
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

impl Drop for Controller {
    fn drop(&mut self) {
        self.stop();
    }
}
