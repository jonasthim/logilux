//! Own one outstanding driver operation, even when its caller stops waiting.
use crate::error::{Error, Result};
use std::{
    sync::mpsc,
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

#[derive(Default)]
pub(crate) struct Worker(Option<JoinHandle<()>>);

impl Worker {
    pub fn active(&self) -> bool {
        self.0.as_ref().is_some_and(|worker| !worker.is_finished())
    }

    pub fn exchange<T: Send + 'static>(
        &mut self,
        thread_name: &str,
        busy_message: &str,
        timeout_message: &str,
        budget: Duration,
        operation: impl FnOnce(Instant) -> Result<T> + Send + 'static,
    ) -> Result<T> {
        let (receiver, deadline) = self.start(thread_name, busy_message, budget, operation)?;
        match receiver.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
            Ok(result) => {
                self.reap();
                result
            }
            Err(_) => Err(Error::Unavailable(timeout_message.into())),
        }
    }

    pub fn start<T: Send + 'static>(
        &mut self,
        thread_name: &str,
        busy_message: &str,
        budget: Duration,
        operation: impl FnOnce(Instant) -> Result<T> + Send + 'static,
    ) -> Result<(mpsc::Receiver<Result<T>>, Instant)> {
        if self.active() {
            return Err(Error::Unavailable(busy_message.into()));
        }
        self.reap();
        let (sender, receiver) = mpsc::sync_channel(1);
        let deadline = Instant::now() + budget;
        self.0 = Some(
            thread::Builder::new()
                .name(thread_name.into())
                .spawn(move || {
                    let _ = sender.send(operation(deadline));
                })?,
        );
        Ok((receiver, deadline))
    }

    fn reap(&mut self) {
        if let Some(worker) = self.0.take() {
            let _ = worker.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deferred_read_retains_owner_until_the_operation_finishes() {
        let mut worker = Worker::default();
        let (release, stalled) = mpsc::channel();
        let (result, _) = worker
            .start(
                "deferred-device-read",
                "busy",
                Duration::from_secs(1),
                move |_| {
                    stalled.recv().unwrap();
                    Ok(42)
                },
            )
            .unwrap();
        assert!(matches!(result.try_recv(), Err(mpsc::TryRecvError::Empty)));
        assert!(worker.active());
        assert!(
            worker
                .start::<i32>(
                    "second-device-read",
                    "busy",
                    Duration::from_secs(1),
                    |_| panic!("overlapping operation")
                )
                .is_err()
        );
        release.send(()).unwrap();
        assert_eq!(
            result
                .recv_timeout(Duration::from_secs(1))
                .unwrap()
                .unwrap(),
            42
        );
        worker.reap();
        assert!(!worker.active());
    }

    #[test]
    fn timeout_retains_one_owner_and_blocks_another_operation() {
        let mut worker = Worker::default();
        let (release, stalled) = mpsc::channel();
        let result = worker.exchange(
            "test-control",
            "busy",
            "pending",
            Duration::from_millis(5),
            move |_| {
                stalled.recv().unwrap();
                Ok(42)
            },
        );
        assert_eq!(result.unwrap_err().to_string(), "pending");
        assert!(worker.active());
        let next = worker.exchange::<i32>(
            "test-control",
            "busy",
            "pending",
            Duration::from_secs(1),
            |_| panic!("second operation started"),
        );
        assert_eq!(next.unwrap_err().to_string(), "busy");
        release.send(()).unwrap();
        worker.reap();
        assert_eq!(
            worker
                .exchange(
                    "test-control",
                    "busy",
                    "pending",
                    Duration::from_secs(1),
                    |_| Ok(41)
                )
                .unwrap(),
            41
        );
    }
}
