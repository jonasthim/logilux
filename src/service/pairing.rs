//! Connection-bound pairing approval and the receiver worker lifecycle.
use crate::{
    devices::pairing::{ReceiverConnection, RemovalTarget},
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
    scope: ApprovalScope,
}

pub(super) enum ApprovalScope {
    Pair,
    Remove(Vec<RemovalTarget>),
}

struct Job {
    cancel: Arc<AtomicBool>,
    opened: Arc<AtomicBool>,
    thread: JoinHandle<Result<PairingPhase>>,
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

    pub fn approve(
        &mut self,
        device_id: String,
        connection: ReceiverConnection,
        scope: ApprovalScope,
    ) -> Uuid {
        let token = Uuid::new_v4();
        self.approval = Some(Approval {
            device_id,
            token,
            connection,
            scope,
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
        let Approval { connection, .. } = self.take_approval(&device_id, token, |scope| {
            matches!(scope, ApprovalScope::Pair)
        })?;
        self.start_job(
            device_id,
            connection,
            PairingPhase::Preparing,
            |connection, cancel, opened| {
                Ok(connection
                    .pair_empty(cancel, || opened.store(true, Ordering::Release))?
                    .map_or(PairingPhase::Cancelled, PairingPhase::Paired))
            },
        )
    }

    pub fn remove(&mut self, device_id: String, token: Uuid, slot: u8) -> Result<PairingProgress> {
        let Approval { connection, scope, .. } = self.take_approval(&device_id, token, |scope| {
            matches!(scope, ApprovalScope::Remove(targets) if targets.iter().any(|target| target.slot == slot))
        })?;
        let ApprovalScope::Remove(targets) = scope else {
            return Err(Error::Unavailable(
                "The selected slot is unavailable for removal".into(),
            ));
        };
        let target = targets
            .into_iter()
            .find(|target| target.slot == slot)
            .ok_or_else(|| {
                Error::Unavailable("The selected slot is unavailable for removal".into())
            })?;
        self.start_job(
            device_id,
            connection,
            PairingPhase::Removing,
            move |connection, _, _| {
                let remaining = connection.remove(&target)?;
                Ok(PairingPhase::Removed { slot, remaining })
            },
        )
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
        self.approval
            .take_if(|approval| {
                approval.device_id == device_id
                    && approval.token == token
                    && permitted(&approval.scope)
            })
            .ok_or_else(|| {
                Error::Unavailable("Read this receiver’s pairing inventory again".into())
            })
    }

    fn start_job(
        &mut self,
        device_id: String,
        connection: ReceiverConnection,
        phase: PairingPhase,
        operate: impl FnOnce(ReceiverConnection, &AtomicBool, &AtomicBool) -> Result<PairingPhase>
        + Send
        + 'static,
    ) -> Result<PairingProgress> {
        connection.check()?;
        let observed = connection.clone();
        let cancel = Arc::new(AtomicBool::new(false));
        let opened = Arc::new(AtomicBool::new(false));
        let worker_cancel = Arc::clone(&cancel);
        let worker_opened = Arc::clone(&opened);
        let thread = thread::Builder::new()
            .name("receiver pairing".into())
            .spawn(move || operate(connection, &worker_cancel, &worker_opened))?;
        self.job = Some(Job {
            cancel,
            opened,
            thread,
        });
        let progress = PairingProgress {
            job_id: Uuid::new_v4(),
            device_id,
            phase,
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

impl Drop for Controller {
    fn drop(&mut self) {
        self.stop();
    }
}
