//! Read-only device scheduling, driven by observed connection epochs and a clock.
use std::{
    collections::BTreeMap,
    time::{Duration, Instant, SystemTime},
};
pub(super) const DEVICE_INTERVAL: Duration = Duration::from_secs(30);
pub(super) const CAMERA_FRAMING_INTERVAL: Duration = Duration::from_secs(1);

#[derive(Clone)]
pub(super) struct ReadState {
    pub id: String,
    pub epoch: u64,
    pub stamp: Option<SystemTime>,
    pub interval: Duration,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Ticket {
    pub id: String,
    pub epoch: u64,
}
struct Entry {
    epoch: u64,
    last_stamp: Option<SystemTime>,
    interval: Duration,
    due: Option<Instant>,
    failures: u8,
    paused: bool,
}
#[derive(Default)]
pub(super) struct AutomaticReads {
    entries: BTreeMap<String, Entry>,
    flight: Option<Ticket>,
}
impl AutomaticReads {
    pub fn reconcile(&mut self, states: &[ReadState], now: Instant) {
        self.entries
            .retain(|id, _| states.iter().any(|s| &s.id == id));
        for state in states {
            match self.entries.get_mut(&state.id) {
                Some(entry) if entry.epoch == state.epoch => {
                    if state.stamp != entry.last_stamp {
                        entry.last_stamp = state.stamp;
                        if state.stamp.is_some() && !entry.paused {
                            entry.due = Some(now + state.interval);
                            entry.failures = 0;
                        }
                    } else if state.interval != entry.interval
                        && entry.failures == 0
                        && !entry.paused
                        && entry.last_stamp.is_some()
                        && let Some(due) = entry.due
                    {
                        // Reuse the last scheduled observation time when
                        // entering or leaving a page with live framing.
                        entry.due =
                            Some(due.checked_sub(entry.interval).unwrap_or(now) + state.interval);
                    }
                    entry.interval = state.interval;
                }
                _ => {
                    self.entries.insert(
                        state.id.clone(),
                        Entry {
                            epoch: state.epoch,
                            last_stamp: state.stamp,
                            interval: state.interval,
                            due: Some(
                                now + if state.stamp.is_some() {
                                    state.interval
                                } else {
                                    Duration::ZERO
                                },
                            ),
                            failures: 0,
                            paused: false,
                        },
                    );
                }
            }
        }
    }
    pub fn next(&mut self, selected: Option<&str>, now: Instant) -> Option<Ticket> {
        if self.flight.is_some() {
            return None;
        }
        let eligible = |entry: &&Entry| entry.due.is_some_and(|due| due <= now);
        let id = selected
            .and_then(|id| self.entries.get(id).filter(eligible).map(|_| id.to_owned()))
            .or_else(|| {
                self.entries
                    .iter()
                    .filter(|(_, entry)| eligible(entry))
                    .min_by_key(|(_, entry)| entry.due)
                    .map(|(id, _)| id.clone())
            })?;
        let entry = self.entries.get_mut(&id)?;
        entry.due = None;
        let ticket = Ticket {
            id,
            epoch: entry.epoch,
        };
        self.flight = Some(ticket.clone());
        Some(ticket)
    }
    fn finish(&mut self, ticket: &Ticket) -> Option<&mut Entry> {
        if self.flight.as_ref() != Some(ticket) {
            return None;
        }
        self.flight = None;
        self.entries
            .get_mut(&ticket.id)
            .filter(|entry| entry.epoch == ticket.epoch)
    }
    pub fn pause(&mut self, ticket: &Ticket) {
        if let Some(entry) = self.finish(ticket) {
            entry.paused = true;
            entry.due = None;
        }
    }
    pub fn paused(&self, id: &str) -> bool {
        self.entries.get(id).is_some_and(|entry| entry.paused)
    }
    pub fn complete(&mut self, ticket: &Ticket, success: bool, now: Instant) -> bool {
        self.complete_read(ticket, success, now, false)
    }

    pub fn fail_paired_read(&mut self, ticket: &Ticket, now: Instant) {
        self.complete_read(ticket, false, now, true);
    }

    pub fn refresh_now(&mut self, id: &str, epoch: u64, now: Instant) {
        if let Some(entry) = self
            .entries
            .get_mut(id)
            .filter(|entry| entry.epoch == epoch)
        {
            entry.last_stamp = None;
            entry.due = Some(now);
            entry.failures = 0;
            entry.paused = false;
        }
    }

    pub fn retry_offline_headset(&mut self, id: &str, epoch: u64, now: Instant) {
        if self
            .flight
            .as_ref()
            .is_some_and(|ticket| ticket.id == id && ticket.epoch == epoch)
        {
            self.flight = None;
        }
        self.entries.insert(
            id.into(),
            Entry {
                epoch,
                last_stamp: None,
                interval: DEVICE_INTERVAL,
                due: Some(now + DEVICE_INTERVAL),
                failures: 0,
                paused: false,
            },
        );
    }

    fn complete_read(
        &mut self,
        ticket: &Ticket,
        success: bool,
        now: Instant,
        paired: bool,
    ) -> bool {
        let Some(entry) = self.finish(ticket) else {
            return false;
        };
        if success {
            entry.failures = 0;
            entry.due = Some(now + entry.interval);
        } else {
            entry.failures = entry.failures.saturating_add(1);
            entry.due = match entry.failures {
                1 => Some(now + Duration::from_secs(2)),
                2 => Some(now + Duration::from_secs(5)),
                3 | 4 if paired => Some(now + Duration::from_secs(10)),
                _ => None,
            };
        }
        true
    }
    pub fn in_flight(&self) -> bool {
        self.flight.is_some()
    }

    pub fn owns(&self, ticket: &Ticket) -> bool {
        self.flight.as_ref() == Some(ticket)
    }
    pub fn wait(&self, now: Instant) -> Option<Duration> {
        if self.flight.is_some() {
            return None;
        }
        self.entries
            .values()
            .filter_map(|entry| entry.due)
            .min()
            .map(|due| due.saturating_duration_since(now))
    }
}
pub(super) fn supported(device: &crate::devices::Device) -> bool {
    device.kind == "CAMERA"
        || (device.hid_path.is_some()
            && (device.supports_centurion_read()
                || device
                    .hidpp
                    .as_ref()
                    .is_some_and(|address| address.reports.available())))
}

pub(super) fn ticket(request: Option<&crate::protocol::Request>) -> Option<Ticket> {
    if let Some(crate::protocol::Request::AutomaticReadDevice {
        device_id,
        connection_epoch,
    }) = request
    {
        Some(Ticket {
            id: device_id.clone(),
            epoch: *connection_epoch,
        })
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant, SystemTime};
    fn state(id: &str, epoch: u64, read: bool) -> ReadState {
        ReadState {
            id: id.into(),
            epoch,
            stamp: read.then_some(SystemTime::UNIX_EPOCH + Duration::from_secs(10)),
            interval: DEVICE_INTERVAL,
        }
    }
    #[test]
    fn visible_framing_uses_the_last_observation_and_restores_normal_cadence() {
        let t = Instant::now();
        let mut reads = AutomaticReads::default();
        let mut camera = state("camera", 1, true);
        let headset = state("headset", 2, true);
        reads.reconcile(&[camera.clone(), headset.clone()], t);
        let later = t + Duration::from_secs(10);
        camera.interval = CAMERA_FRAMING_INTERVAL;
        reads.reconcile(&[camera.clone(), headset.clone()], later);
        let ticket = reads.next(Some("camera"), later).unwrap();
        assert_eq!(ticket.id, "camera");
        assert!(reads.next(None, later).is_none());
        reads.complete(&ticket, true, later);
        camera.stamp = Some(camera.stamp.unwrap() + Duration::from_secs(10));
        reads.reconcile(&[camera.clone(), headset.clone()], later);
        assert_eq!(reads.wait(later), Some(CAMERA_FRAMING_INTERVAL));

        let next = later + CAMERA_FRAMING_INTERVAL;
        camera.interval = DEVICE_INTERVAL;
        reads.reconcile(&[camera.clone(), headset.clone()], next);
        assert!(reads.next(None, next).is_none());
        let unrelated_due = t + DEVICE_INTERVAL;
        let unrelated = reads.next(Some("camera"), unrelated_due).unwrap();
        assert_eq!(unrelated.id, "headset");
        reads.complete(&unrelated, true, unrelated_due);
        let same_camera = reads.next(None, later + DEVICE_INTERVAL).unwrap();
        assert_eq!(same_camera.id, "camera");
    }

    #[test]
    fn framing_cadence_changes_preserve_retry_backoff_and_disconnected_epochs() {
        let t = Instant::now();
        let mut reads = AutomaticReads::default();
        let mut camera = state("camera", 1, true);
        camera.interval = CAMERA_FRAMING_INTERVAL;
        reads.reconcile(&[camera.clone()], t);
        let next = t + CAMERA_FRAMING_INTERVAL;
        let first = reads.next(None, next).unwrap();
        reads.complete(&first, false, next);
        camera.stamp = None;
        camera.interval = DEVICE_INTERVAL;
        reads.reconcile(&[camera.clone()], next);
        camera.interval = CAMERA_FRAMING_INTERVAL;
        reads.reconcile(&[camera.clone()], next);
        assert_eq!(reads.wait(next), Some(Duration::from_secs(2)));
        let retry_at = next + Duration::from_secs(2);
        let retry = reads.next(None, retry_at).unwrap();
        camera.epoch = 2;
        reads.reconcile(&[camera.clone()], retry_at);
        assert!(!reads.complete(&retry, true, retry_at));
        assert_eq!(reads.next(None, retry_at).unwrap().epoch, 2);
    }

    #[test]
    fn selected_device_reads_first_and_only_one_read_can_be_in_flight() {
        let t = Instant::now();
        let mut reads = AutomaticReads::default();
        reads.reconcile(&[state("camera", 1, false), state("headset", 2, false)], t);
        let first = reads.next(Some("headset"), t).unwrap();
        assert_eq!(first.id, "headset");
        assert!(reads.next(Some("camera"), t).is_none());
        assert!(reads.complete(&first, true, t));
        assert_eq!(reads.next(None, t).unwrap().id, "camera");
    }
    #[test]
    fn snapshots_do_not_reset_the_thirty_second_freshness_deadline() {
        let t = Instant::now();
        let mut reads = AutomaticReads::default();
        let states = [state("camera", 1, false)];
        reads.reconcile(&states, t);
        let read = reads.next(None, t).unwrap();
        reads.complete(&read, true, t);
        for seconds in 1..30 {
            reads.reconcile(&states, t + Duration::from_secs(seconds));
            assert!(reads.next(None, t + Duration::from_secs(seconds)).is_none());
        }
        assert!(reads.next(None, t + Duration::from_secs(30)).is_some());
    }
    #[test]
    fn failures_retry_after_two_and_five_seconds_then_wait_for_manual_retry() {
        let t = Instant::now();
        let mut reads = AutomaticReads::default();
        reads.reconcile(&[state("camera", 1, false)], t);
        let first = reads.next(None, t).unwrap();
        reads.complete(&first, false, t);
        assert!(reads.next(None, t + Duration::from_secs(1)).is_none());
        let second = reads.next(None, t + Duration::from_secs(2)).unwrap();
        reads.complete(&second, false, t + Duration::from_secs(2));
        assert!(reads.next(None, t + Duration::from_secs(6)).is_none());
        let third = reads.next(None, t + Duration::from_secs(7)).unwrap();
        reads.complete(&third, false, t + Duration::from_secs(7));
        reads.reconcile(&[state("camera", 1, false)], t + Duration::from_secs(100));
        assert!(reads.next(None, t + Duration::from_secs(100)).is_none());
        reads.reconcile(&[state("camera", 2, false)], t + Duration::from_secs(101));
        assert!(reads.next(None, t + Duration::from_secs(101)).is_some());
    }
    #[test]
    fn confirmed_offline_headset_retries_without_another_hotplug() {
        let start = Instant::now();
        let mut reads = AutomaticReads::default();
        let receiver = [state("headset", 1, false)];
        reads.reconcile(&receiver, start);
        let mut ticket = reads.next(None, start).unwrap();
        for poll in 1..=4 {
            let at = start + Duration::from_secs(30 * (poll - 1));
            reads.retry_offline_headset(&ticket.id, ticket.epoch, at);
            let due = at + Duration::from_secs(30);
            reads.reconcile(&receiver, due - Duration::from_secs(1));
            assert!(reads.next(None, due - Duration::from_secs(1)).is_none());
            ticket = reads.next(None, due).unwrap();
            assert_eq!(ticket.epoch, 1);
        }
        let recovered = start + Duration::from_secs(120);
        assert!(reads.complete(&ticket, true, recovered));
        assert_eq!(reads.wait(recovered), Some(Duration::from_secs(30)));
    }

    #[test]
    fn a_late_old_epoch_completion_cannot_complete_the_reconnected_device() {
        let t = Instant::now();
        let mut reads = AutomaticReads::default();
        reads.reconcile(&[state("camera", 1, false)], t);
        let stale = reads.next(None, t).unwrap();
        reads.reconcile(&[], t);
        reads.reconcile(&[state("camera", 2, false)], t);
        assert!(reads.next(None, t).is_none(), "old I/O is still in flight");
        assert!(!reads.complete(&stale, true, t));
        let fresh = reads.next(None, t).unwrap();
        assert_eq!(fresh.epoch, 2);
        assert!(!reads.complete(&stale, true, t));
        assert!(
            reads.next(None, t).is_none(),
            "duplicate old reply must not clear current flight"
        );
        assert!(reads.complete(&fresh, true, t));
    }
    #[test]
    fn receiver_enrichment_and_manual_reads_avoid_redundant_automatic_reads() {
        let t = Instant::now();
        let mut reads = AutomaticReads::default();
        reads.reconcile(&[state("parent", 1, false)], t);
        let parent = reads.next(None, t).unwrap();
        reads.complete(&parent, true, t);
        reads.reconcile(&[state("parent", 1, true), state("child", 2, true)], t);
        assert!(reads.next(Some("child"), t).is_none());
        reads.reconcile(
            &[state("parent", 1, true), state("child", 2, true)],
            t + Duration::from_secs(29),
        );
        assert!(reads.next(None, t + Duration::from_secs(29)).is_none());
        assert!(
            reads
                .next(Some("child"), t + Duration::from_secs(30))
                .is_some()
        );
    }
}
