//! Processed device-event monitoring and bounded hotplug burst coalescing.

use super::{DeviceChange, DeviceMonitor};
use std::{
    io,
    os::fd::AsRawFd,
    path::PathBuf,
    time::{Duration, Instant},
};
pub(super) struct Monitor(udev::MonitorSocket);
impl Monitor {
    pub fn new() -> io::Result<Self> {
        Ok(Self(
            udev::MonitorBuilder::new()?
                .match_subsystem("usb")?
                .match_subsystem("hidraw")?
                .match_subsystem("sound")?
                .match_subsystem("video4linux")?
                .listen()?,
        ))
    }
}
impl DeviceMonitor for Monitor {
    fn fd(&self) -> std::os::fd::RawFd {
        self.0.as_raw_fd()
    }
    fn drain(&mut self) -> io::Result<Vec<DeviceChange>> {
        let mut changed = Vec::new();
        let mut events = self.0.iter();
        // Bound each drain so continuous events cannot monopolize the worker.
        for _ in 0..128 {
            // The iterator maps every null libudev reply to None. Check the
            // thread-local errno before treating a dropped event as queue end.
            // SAFETY: this writes the current Linux thread's errno only.
            unsafe { *libc::__errno_location() = 0 };
            let Some(event) = events.next() else {
                let error = io::Error::last_os_error();
                match error.raw_os_error() {
                    Some(0 | libc::EAGAIN) => break,
                    Some(libc::EINTR) => continue,
                    _ => return Err(error),
                }
            };
            if matches!(
                event.event_type(),
                udev::EventType::Add
                    | udev::EventType::Remove
                    | udev::EventType::Change
                    | udev::EventType::Bind
                    | udev::EventType::Unbind
            ) {
                changed.push(DeviceChange {
                    node: event.devnode().map(PathBuf::from),
                    path: event.syspath().into(),
                });
            }
        }
        Ok(changed)
    }
}
#[derive(Default)]
pub(super) struct Debounce {
    first: Option<Instant>,
    last: Option<Instant>,
}
impl Debounce {
    pub fn changed(&mut self, now: Instant) {
        self.first.get_or_insert(now);
        self.last = Some(now);
    }
    pub fn deadline(&self) -> Option<Instant> {
        Some(
            (self.first? + Duration::from_millis(500)).min(self.last? + Duration::from_millis(150)),
        )
    }
    pub fn take_due(&mut self, now: Instant) -> bool {
        if self.deadline().is_some_and(|deadline| now >= deadline) {
            self.first = None;
            self.last = None;
            true
        } else {
            false
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn interface_bursts_coalesce_without_waiting_for_the_status_timer() {
        let t = Instant::now();
        let mut pending = Debounce::default();
        pending.changed(t);
        pending.changed(t + Duration::from_millis(50));
        pending.changed(t + Duration::from_millis(100));
        assert!(!pending.take_due(t + Duration::from_millis(249)));
        assert!(pending.take_due(t + Duration::from_millis(250)));
        assert!(!pending.take_due(t + Duration::from_secs(3)));
    }

    #[test]
    fn continuous_events_cannot_postpone_discovery_forever() {
        let t = Instant::now();
        let mut pending = Debounce::default();
        for millis in (0..=450).step_by(50) {
            pending.changed(t + Duration::from_millis(millis));
        }
        assert_eq!(pending.deadline(), Some(t + Duration::from_millis(500)));
        assert!(pending.take_due(t + Duration::from_millis(500)));
    }
}
