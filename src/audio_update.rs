//! Cancellation-safe acknowledgement of a bounded worker update.
use crate::error::{Error, Result};
use std::{
    sync::{
        Arc, Mutex,
        mpsc::{self, Receiver, SyncSender},
    },
    time::{Duration, Instant},
};
enum State {
    Pending,
    Executing(Instant),
    Cancelled,
    Complete(std::result::Result<(), String>),
}
pub(crate) struct Update<T> {
    pub(crate) payload: T,
    state: Arc<Mutex<State>>,
    ready: SyncSender<()>,
}
pub(crate) struct PendingUpdate {
    state: Arc<Mutex<State>>,
    ready: Receiver<()>,
}
pub(crate) fn pair<T>(payload: T) -> (Update<T>, PendingUpdate) {
    let state = Arc::new(Mutex::new(State::Pending));
    let (send, ready) = mpsc::sync_channel(1);
    (
        Update {
            payload,
            state: state.clone(),
            ready: send,
        },
        PendingUpdate { state, ready },
    )
}
impl<T> Update<T> {
    pub(crate) fn active(&self) -> bool {
        self.state
            .lock()
            .is_ok_and(|state| matches!(*state, State::Pending))
    }
    /// All fallible server I/O must precede this step. The closure only validates
    /// current ownership and commits bounded local DSP/status while cancellation
    /// is excluded. No blocking I/O belongs inside this critical section.
    pub(crate) fn commit(self, apply: impl FnOnce(T) -> Result<()>) {
        if let Ok(mut state) = self.state.lock()
            && matches!(*state, State::Pending)
        {
            *state = State::Complete(apply(self.payload).map_err(|e| e.to_string()));
        }
        let _ = self.ready.try_send(());
    }

    /// Once the worker claims an external update, its deadline bounds the
    /// exchange. A waiter may cancel a queued update, but cannot undo a write
    /// that has already started on another process.
    pub(crate) fn execute_bounded(
        self,
        budget: Duration,
        apply: impl FnOnce(T, Instant) -> Result<()>,
    ) {
        let Some(deadline) = self.claim(budget) else {
            return;
        };
        let result = apply(self.payload, deadline).map_err(|error| error.to_string());
        if let Ok(mut state) = self.state.lock()
            && matches!(*state, State::Executing(_))
        {
            *state = State::Complete(result);
        }
        let _ = self.ready.try_send(());
    }

    /// Prepare a change using external I/O, then publish only bounded local
    /// state while holding the acknowledgement lock. An expired request drops
    /// its prepared resources outside that lock.
    pub(crate) fn execute_prepared<F>(
        self,
        budget: Duration,
        prepare: impl FnOnce(T, Instant) -> Result<F>,
    ) where
        F: FnOnce() -> Result<()>,
    {
        let Some(deadline) = self.claim(budget) else {
            return;
        };
        let prepared = prepare(self.payload, deadline);
        if let Ok(mut state) = self.state.lock()
            && matches!(*state, State::Executing(_))
        {
            let result = match &prepared {
                Err(error) => Err(error.to_string()),
                Ok(_) if Instant::now() >= deadline => Err(Error::Timeout.to_string()),
                Ok(_) => prepared
                    .and_then(|publish| publish())
                    .map_err(|e| e.to_string()),
            };
            *state = State::Complete(result);
        }
        let _ = self.ready.try_send(());
    }

    fn claim(&self, budget: Duration) -> Option<Instant> {
        let mut state = self.state.lock().ok()?;
        if !matches!(*state, State::Pending) {
            return None;
        }
        let deadline = Instant::now() + budget;
        *state = State::Executing(deadline);
        Some(deadline)
    }
}
impl PendingUpdate {
    pub(crate) fn poll(&mut self, deadline: Instant) -> Option<Result<()>> {
        let notification = self.ready.try_recv();
        let Ok(mut state) = self.state.lock() else {
            return Some(Err(Error::Unavailable(
                "Audio update state is unavailable".into(),
            )));
        };
        match &*state {
            State::Complete(result) => Some(result.clone().map_err(Error::Unavailable)),
            State::Executing(_) if notification == Err(mpsc::TryRecvError::Disconnected) => {
                Some(Err(Error::Unavailable(
                    "Audio worker ended during the update".into(),
                )))
            }
            State::Executing(_) => None,
            _ if notification == Err(mpsc::TryRecvError::Disconnected) => {
                *state = State::Cancelled;
                Some(Err(Error::Unavailable(
                    "Audio worker ended before the update".into(),
                )))
            }
            _ if Instant::now() >= deadline => {
                *state = State::Cancelled;
                Some(Err(Error::Timeout))
            }
            _ => None,
        }
    }

    pub(crate) fn wait(self, duration: Duration) -> Result<()> {
        let notification = self.ready.recv_timeout(duration);
        let until = {
            let mut state = self
                .state
                .lock()
                .map_err(|_| Error::Unavailable("Audio update state is unavailable".into()))?;
            match &*state {
                State::Complete(result) => return result.clone().map_err(Error::Unavailable),
                State::Executing(deadline) => *deadline,
                _ => {
                    *state = State::Cancelled;
                    return match notification {
                        Err(mpsc::RecvTimeoutError::Disconnected) => Err(Error::Unavailable(
                            "Audio worker ended before the update".into(),
                        )),
                        _ => Err(Error::Timeout),
                    };
                }
            }
        };
        let _ = self.ready.recv_timeout(
            until.saturating_duration_since(Instant::now()) + Duration::from_millis(100),
        );
        let mut state = self
            .state
            .lock()
            .map_err(|_| Error::Unavailable("Audio update state is unavailable".into()))?;
        match &*state {
            State::Complete(result) => result.clone().map_err(Error::Unavailable),
            _ => {
                *state = State::Cancelled;
                Err(Error::Unavailable(
                    "Audio update could not be confirmed".into(),
                ))
            }
        }
    }
}
impl Drop for PendingUpdate {
    fn drop(&mut self) {
        if let Ok(mut state) = self.state.lock()
            && matches!(*state, State::Pending)
        {
            *state = State::Cancelled;
        }
    }
}

pub(crate) struct FollowState<T> {
    desired: Option<T>,
    due: Option<Instant>,
    pending: Option<(Instant, PendingUpdate)>,
    error: Option<String>,
}

impl<T> Default for FollowState<T> {
    fn default() -> Self {
        Self {
            desired: None,
            due: None,
            pending: None,
            error: None,
        }
    }
}

impl<T: PartialEq> FollowState<T> {
    pub(crate) fn enabled(&self) -> bool {
        self.desired.is_some()
    }

    pub(crate) fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    pub(crate) fn reconcile(
        &mut self,
        desired: Option<T>,
        now: Instant,
        needs_update: bool,
        submit: impl FnOnce(Option<&T>) -> Result<PendingUpdate>,
    ) {
        if self.desired != desired {
            self.pending = None;
            self.desired = desired;
            self.due = Some(now + Duration::from_millis(350));
            self.error = None;
        }
        if let Some((deadline, pending)) = &mut self.pending {
            if let Some(result) = pending.poll(*deadline) {
                self.pending = None;
                self.error = result.err().map(|error| error.to_string());
                if self.error.is_some() {
                    self.due = Some(now + Duration::from_secs(3));
                }
            }
            return;
        }
        if !needs_update || self.due.is_some_and(|due| now < due) {
            return;
        }
        match submit(self.desired.as_ref()) {
            Ok(pending) => self.pending = Some((now + Duration::from_secs(1), pending)),
            Err(error) => {
                self.error = Some(error.to_string());
                self.due = Some(now + Duration::from_millis(500));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{
        Arc, Barrier,
        atomic::{AtomicUsize, Ordering},
    };
    // Dropping/timing out a caller must retire a queued command before mutation.
    #[test]
    fn expiring_a_follow_ticket_blocks_the_late_worker_commit() {
        let (command, mut waiter) = pair([3.; 10]);
        assert!(
            waiter
                .poll(Instant::now() + Duration::from_secs(1))
                .is_none()
        );
        assert!(matches!(
            waiter.poll(Instant::now()),
            Some(Err(Error::Timeout))
        ));
        command.commit(|_| panic!("the expired follow request reached the audio route"));
    }

    #[test]
    fn lost_or_timed_out_waiter_prevents_later_update() {
        let count = AtomicUsize::new(0);
        let (command, waiter) = pair(([3.; 10], 2));
        drop(waiter);
        command.commit(|_| {
            count.fetch_add(1, Ordering::Relaxed);
            Ok(())
        });
        let (command, waiter) = pair(([4.; 10], 3));
        assert!(waiter.wait(Duration::ZERO).is_err());
        command.commit(|_| {
            count.fetch_add(1, Ordering::Relaxed);
            Ok(())
        });
        assert_eq!(count.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn claimed_external_update_reports_the_real_result_after_the_queue_wait_expires() {
        let (command, waiter) = pair(());
        let claimed = Arc::new(Barrier::new(2));
        let worker_claimed = claimed.clone();
        let worker = std::thread::spawn(move || {
            command.execute_bounded(Duration::from_secs(1), |(), _| {
                worker_claimed.wait();
                Err(Error::Unavailable("external write failed".into()))
            })
        });
        claimed.wait();
        assert!(
            waiter
                .wait(Duration::ZERO)
                .unwrap_err()
                .to_string()
                .contains("external write failed")
        );
        worker.join().unwrap();

        let (queued, waiter) = pair(());
        assert!(matches!(waiter.wait(Duration::ZERO), Err(Error::Timeout)));
        queued.execute_bounded(Duration::from_secs(1), |(), _| {
            panic!("cancelled external update ran")
        });
    }

    #[test]
    fn a_prepared_update_cannot_publish_after_its_acknowledgement_times_out() {
        let (command, waiter) = pair(());
        let claimed = Arc::new(Barrier::new(2));
        let resume = Arc::new(Barrier::new(2));
        let worker_claimed = claimed.clone();
        let worker_resume = resume.clone();
        let worker = std::thread::spawn(move || {
            command.execute_prepared(Duration::from_millis(10), |(), _| {
                worker_claimed.wait();
                worker_resume.wait();
                Ok(|| panic!("the expired update published after its caller returned"))
            });
        });
        claimed.wait();
        let result = waiter.wait(Duration::ZERO);
        resume.wait();
        worker.join().unwrap();
        assert!(
            result
                .unwrap_err()
                .to_string()
                .contains("could not be confirmed")
        );
    }
    // The returned result must describe the actual worker commit, including errors.
    #[test]
    fn successful_and_rejected_updates_acknowledge_the_actual_outcome_once() {
        let mut applied = ([0.; 10], 1);
        let (command, waiter) = pair(([3.; 10], 2));
        command.commit(|update| {
            applied = update;
            Ok(())
        });
        waiter.wait(Duration::from_secs(1)).unwrap();
        assert_eq!(applied, ([3.; 10], 2));
        let (command, waiter) = pair(([6.; 10], 3));
        command.commit(|_| Err(Error::Unavailable("output disappeared".into())));
        assert!(
            waiter
                .wait(Duration::from_secs(1))
                .unwrap_err()
                .to_string()
                .contains("output disappeared")
        );
        assert_eq!(applied, ([3.; 10], 2));
    }
    // A deadline racing with a committed command cannot return a false rejection.
    #[test]
    fn timeout_during_commit_reports_the_committed_outcome() {
        let (command, waiter) = pair(([3.; 10], 2));
        let entered = Arc::new(Barrier::new(2));
        let signal = entered.clone();
        let thread = std::thread::spawn(move || {
            command.commit(|_| {
                signal.wait();
                std::thread::sleep(Duration::from_millis(20));
                Ok(())
            })
        });
        entered.wait();
        waiter.wait(Duration::ZERO).unwrap();
        thread.join().unwrap();
    }
}
