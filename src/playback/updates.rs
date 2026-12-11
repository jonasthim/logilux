//! Cancellation-safe acknowledgement of a bounded worker update.
use super::PlaybackOwner;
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
    Cancelled,
    Complete(std::result::Result<(), String>),
}
pub(super) struct Update {
    pub(super) gains: [f32; 10],
    pub(super) change: Change,
    state: Arc<Mutex<State>>,
    ready: SyncSender<()>,
}
pub(super) enum Change {
    Manual(u64),
    Follow(Option<PlaybackOwner>),
}
pub(super) struct PendingUpdate {
    state: Arc<Mutex<State>>,
    ready: Receiver<()>,
}
pub(super) fn pair(gains: [f32; 10], change: Change) -> (Update, PendingUpdate) {
    let state = Arc::new(Mutex::new(State::Pending));
    let (send, ready) = mpsc::sync_channel(1);
    (
        Update {
            gains,
            change,
            state: state.clone(),
            ready: send,
        },
        PendingUpdate { state, ready },
    )
}
impl Update {
    pub(super) fn active(&self) -> bool {
        self.state
            .lock()
            .is_ok_and(|state| matches!(*state, State::Pending))
    }
    /// All fallible server I/O must precede this step. The closure only validates
    /// current ownership and commits bounded local DSP/status while cancellation
    /// is excluded. No blocking I/O belongs inside this critical section.
    pub(super) fn commit(self, apply: impl FnOnce([f32; 10], Change) -> Result<()>) {
        if let Ok(mut state) = self.state.lock()
            && matches!(*state, State::Pending)
        {
            *state = State::Complete(apply(self.gains, self.change).map_err(|e| e.to_string()));
        }
        let _ = self.ready.try_send(());
    }
}
impl PendingUpdate {
    pub(super) fn poll(&mut self, deadline: Instant) -> Option<Result<()>> {
        let notification = self.ready.try_recv();
        let Ok(mut state) = self.state.lock() else {
            return Some(Err(Error::Unavailable(
                "Playback update state is unavailable".into(),
            )));
        };
        match &*state {
            State::Complete(result) => Some(result.clone().map_err(Error::Unavailable)),
            _ if notification == Err(mpsc::TryRecvError::Disconnected) => {
                *state = State::Cancelled;
                Some(Err(Error::Unavailable(
                    "Playback worker ended before the update".into(),
                )))
            }
            _ if Instant::now() >= deadline => {
                *state = State::Cancelled;
                Some(Err(Error::Timeout))
            }
            _ => None,
        }
    }

    pub(super) fn wait(self, duration: Duration) -> Result<()> {
        let notification = self.ready.recv_timeout(duration);
        let mut state = self
            .state
            .lock()
            .map_err(|_| Error::Unavailable("Playback update state is unavailable".into()))?;
        match &*state {
            State::Complete(result) => result.clone().map_err(Error::Unavailable),
            _ => {
                *state = State::Cancelled;
                match notification {
                    Err(mpsc::RecvTimeoutError::Disconnected) => Err(Error::Unavailable(
                        "Playback worker ended before the update".into(),
                    )),
                    _ => Err(Error::Timeout),
                }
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
        let (command, mut waiter) = pair([3.; 10], Change::Follow(None));
        assert!(
            waiter
                .poll(Instant::now() + Duration::from_secs(1))
                .is_none()
        );
        assert!(matches!(
            waiter.poll(Instant::now()),
            Some(Err(Error::Timeout))
        ));
        command.commit(|_, _| panic!("the expired follow request reached the audio route"));
    }

    #[test]
    fn lost_or_timed_out_waiter_prevents_later_update() {
        let count = AtomicUsize::new(0);
        let (command, waiter) = pair([3.; 10], Change::Manual(2));
        drop(waiter);
        command.commit(|_, _| {
            count.fetch_add(1, Ordering::Relaxed);
            Ok(())
        });
        let (command, waiter) = pair([4.; 10], Change::Manual(3));
        assert!(waiter.wait(Duration::ZERO).is_err());
        command.commit(|_, _| {
            count.fetch_add(1, Ordering::Relaxed);
            Ok(())
        });
        assert_eq!(count.load(Ordering::Relaxed), 0);
    }
    // The returned result must describe the actual worker commit, including errors.
    #[test]
    fn successful_and_rejected_updates_acknowledge_the_actual_outcome_once() {
        let mut applied = ([0.; 10], 1);
        let (command, waiter) = pair([3.; 10], Change::Manual(2));
        command.commit(|gains, change| {
            let Change::Manual(revision) = change else {
                panic!("expected manual edit")
            };
            applied = (gains, revision);
            Ok(())
        });
        waiter.wait(Duration::from_secs(1)).unwrap();
        assert_eq!(applied, ([3.; 10], 2));
        let (command, waiter) = pair([6.; 10], Change::Manual(3));
        command.commit(|_, _| Err(Error::Unavailable("output disappeared".into())));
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
        let (command, waiter) = pair([3.; 10], Change::Manual(2));
        let entered = Arc::new(Barrier::new(2));
        let signal = entered.clone();
        let thread = std::thread::spawn(move || {
            command.commit(|_, _| {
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
