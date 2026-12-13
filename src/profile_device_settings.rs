use crate::model::{DeviceSettings, Lighting, Profile};
use std::{
    collections::{BTreeMap, BTreeSet},
    time::{Duration, Instant},
};

const SETTLE: Duration = Duration::from_millis(350);
const RETRY_DELAY: Duration = Duration::from_secs(3);

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Control {
    Dpi,
    ReportRate,
    Lighting,
    WheelRange,
}

#[derive(Clone, PartialEq)]
pub(crate) enum Value {
    Dpi(u16),
    ReportRate(u16),
    Lighting(Lighting),
    WheelRange(u16),
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Key {
    pub device_id: String,
    pub control: Control,
}

pub(crate) struct Action {
    pub key: Key,
    pub value: Value,
    pub restore: Value,
    releasing: bool,
    wheel_ownership: Option<WheelOwnership>,
}

pub(crate) enum Outcome {
    Applied,
    ConnectionChanged,
    WheelRangeRelinquished,
    Unavailable(String),
    WriteFailed(String),
    WheelWriteUncertain { before: u16, error: String },
}

#[derive(PartialEq)]
struct Override {
    value: Value,
    restore: Value,
}

struct Previous {
    confirmed: Option<Value>,
    restore: Value,
    retry_at: Instant,
    error: Option<String>,
    touched: bool,
    wheel_ownership: Option<WheelOwnership>,
}

#[derive(Clone, Copy)]
struct WheelOwnership {
    requested: u16,
    before: Option<u16>,
}

impl WheelOwnership {
    fn contains(self, live: u16) -> bool {
        self.requested == live || self.before == Some(live)
    }
}

impl Action {
    pub(crate) fn releases_wheel_range(&self) -> bool {
        self.releasing && self.key.control == Control::WheelRange
    }

    pub(crate) fn owns_live_wheel_range(&self, live: u16) -> bool {
        self.wheel_ownership
            .is_some_and(|known| known.contains(live))
    }
}

#[derive(Default)]
pub(crate) struct Controller {
    target: BTreeMap<Key, Override>,
    held: BTreeMap<Key, Previous>,
    ready_at: Option<Instant>,
}

impl Value {
    fn from_settings(settings: &DeviceSettings, control: Control) -> Option<Self> {
        match control {
            Control::Dpi => Some(Self::Dpi(settings.dpi[settings.active_dpi])),
            Control::ReportRate => Some(Self::ReportRate(settings.report_rate)),
            Control::Lighting => Some(Self::Lighting(settings.lighting.clone())),
            Control::WheelRange => settings.wheel_range.map(Self::WheelRange),
        }
    }

    pub(crate) fn label(&self) -> &'static str {
        match self {
            Self::Dpi(_) => "DPI",
            Self::ReportRate(_) => "Report rate",
            Self::Lighting(_) => "Lighting",
            Self::WheelRange(_) => "Steering range",
        }
    }
}

impl Controller {
    pub(crate) fn has_work(&self) -> bool {
        !self.target.is_empty() || !self.held.is_empty()
    }

    pub(crate) fn release(&mut self, now: Instant) {
        self.target.clear();
        self.ready_at = None;
        for held in self.held.values_mut() {
            held.retry_at = now;
        }
    }

    pub(crate) fn tracked_devices(&self) -> BTreeSet<&str> {
        self.held.keys().map(|key| key.device_id.as_str()).collect()
    }

    pub(crate) fn owns_wheel_range(&self, device_id: &str) -> bool {
        let matches = |key: &Key| key.device_id == device_id && key.control == Control::WheelRange;
        self.target.keys().any(matches)
            || self
                .held
                .iter()
                .any(|(key, previous)| matches(key) && previous.touched)
    }

    pub(crate) fn connection_changed(&mut self, id: &str) {
        self.held.retain(|key, _| key.device_id != id);
    }

    pub(crate) fn update(
        &mut self,
        foreground: Option<&Profile>,
        fallback: Option<&Profile>,
        now: Instant,
    ) {
        let mut target = BTreeMap::new();
        if let Some(fallback) = fallback {
            for (key, previous) in &mut self.held {
                if key.control != Control::WheelRange
                    && let Some(value) = fallback
                        .devices
                        .get(&key.device_id)
                        .and_then(|settings| Value::from_settings(settings, key.control))
                {
                    previous.restore = value;
                }
            }
            if let Some(profile) = foreground.filter(|profile| profile.id != fallback.id) {
                for (id, settings) in &profile.devices {
                    let Some(baseline) = fallback.devices.get(id) else {
                        continue;
                    };
                    let mouse_and_keyboard = [Control::Dpi, Control::ReportRate, Control::Lighting]
                        .into_iter()
                        .filter(|_| profile.apply_on_activation);
                    let wheel = profile.follow_wheel_range.then_some(Control::WheelRange);
                    for control in mouse_and_keyboard.chain(wheel) {
                        if let (Some(value), Some(restore)) = (
                            Value::from_settings(settings, control),
                            Value::from_settings(baseline, control),
                        ) && (value != restore || control == Control::WheelRange)
                        {
                            let key = Key {
                                device_id: id.clone(),
                                control,
                            };
                            target.insert(key, Override { value, restore });
                        }
                    }
                }
            }
        }
        if target != self.target {
            for (key, held) in &mut self.held {
                if self.target.get(key) != target.get(key) {
                    held.retry_at = now;
                    held.error = None;
                }
            }
            self.target = target;
            self.ready_at = Some(now + SETTLE);
        }
    }

    pub(crate) fn next(&mut self, now: Instant) -> Option<Action> {
        if self.ready_at.is_some_and(|ready| now < ready) {
            return None;
        }
        self.held.retain(|key, held| {
            self.target.contains_key(key)
                || (held.touched && held.confirmed.as_ref() != Some(&held.restore))
        });
        for (key, held) in &self.held {
            if !self.target.contains_key(key) && now >= held.retry_at {
                return Some(Action {
                    key: key.clone(),
                    value: held.restore.clone(),
                    restore: held.restore.clone(),
                    releasing: true,
                    wheel_ownership: held.wheel_ownership,
                });
            }
        }
        self.target.iter().find_map(|(key, target)| {
            let due = self.held.get(key).is_none_or(|held| {
                now >= held.retry_at
                    && (held.confirmed.as_ref() != Some(&target.value)
                        || key.control == Control::WheelRange && held.restore != target.restore)
            });
            due.then(|| Action {
                key: key.clone(),
                value: target.value.clone(),
                restore: target.restore.clone(),
                releasing: false,
                wheel_ownership: None,
            })
        })
    }

    pub(crate) fn record(&mut self, action: Action, outcome: Outcome, now: Instant) {
        if action.releasing && matches!(outcome, Outcome::Applied) {
            self.held.remove(&action.key);
            return;
        }
        let previous = self.held.get(&action.key);
        let prior_wheel = previous.and_then(|held| held.wheel_ownership);
        let wheel_ownership = match (&action.value, &outcome) {
            (Value::WheelRange(requested), Outcome::Applied) => Some(WheelOwnership {
                requested: *requested,
                before: None,
            }),
            (Value::WheelRange(requested), Outcome::WheelWriteUncertain { before, .. }) => {
                // A failed readback leaves the requested value possible. The
                // prior value is ours only when we had already claimed it.
                Some(WheelOwnership {
                    requested: *requested,
                    before: prior_wheel
                        .filter(|owned| owned.contains(*before))
                        .map(|_| *before),
                })
            }
            _ => prior_wheel,
        };
        // A wheel's driver can reject fallback values that fit the profile schema.
        // Keep the last confirmed fallback until both replacement values are verified.
        let restore = if action.key.control == Control::WheelRange
            && !matches!(outcome, Outcome::Applied)
            && let Some(previous) = previous.filter(|previous| previous.touched)
        {
            previous.restore.clone()
        } else {
            action.restore
        };
        let (confirmed, retry_at, error, touched) = match outcome {
            Outcome::ConnectionChanged => {
                self.connection_changed(&action.key.device_id);
                return;
            }
            Outcome::WheelRangeRelinquished => {
                self.held.remove(&action.key);
                return;
            }
            Outcome::Applied => (Some(action.value), now, None, true),
            Outcome::WriteFailed(error) | Outcome::WheelWriteUncertain { error, .. } => {
                (None, now + RETRY_DELAY, Some(error), true)
            }
            Outcome::Unavailable(error) => (
                previous.and_then(|held| held.confirmed.clone()),
                now + RETRY_DELAY,
                Some(error),
                previous.is_some_and(|held| held.touched),
            ),
        };
        self.held.insert(
            action.key,
            Previous {
                confirmed,
                restore,
                retry_at,
                error,
                touched,
                wheel_ownership,
            },
        );
    }

    pub(crate) fn diagnostics(&self) -> impl Iterator<Item = &str> {
        self.held
            .values()
            .filter_map(|previous| previous.error.as_deref())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profiles() -> (Profile, Profile) {
        let mut fallback = Profile::new("Desktop").unwrap();
        fallback
            .devices
            .insert("mouse".into(), DeviceSettings::default());
        let mut game = Profile::new("Game").unwrap();
        game.apply_on_activation = true;
        game.devices = fallback.devices.clone();
        game.devices.get_mut("mouse").unwrap().active_dpi = 2;
        (fallback, game)
    }

    #[test]
    fn failed_write_is_tracked_for_restore_but_an_unavailable_device_is_not() {
        let (fallback, game) = profiles();
        let now = Instant::now();
        let mut controller = Controller::default();
        controller.update(Some(&game), Some(&fallback), now);
        let action = controller.next(now + SETTLE).unwrap();
        controller.record(
            action,
            Outcome::Unavailable("not connected".into()),
            now + SETTLE,
        );
        assert!(controller.next(now + SETTLE).is_none());
        assert_eq!(controller.diagnostics().count(), 1);
        controller.update(None, Some(&fallback), now + SETTLE);
        assert!(controller.next(now + SETTLE * 2).is_none());
        assert!(!controller.has_work());

        controller.update(Some(&game), Some(&fallback), now + SETTLE * 2);
        let action = controller.next(now + SETTLE * 3).unwrap();
        controller.record(
            action,
            Outcome::WriteFailed("reply lost".into()),
            now + SETTLE * 3,
        );
        controller.update(None, Some(&fallback), now + SETTLE * 3);
        let action = controller.next(now + SETTLE * 4).unwrap();
        assert!(action.releasing && matches!(action.value, Value::Dpi(800)));
    }

    #[test]
    fn connection_change_reapplies_the_active_control_and_shutdown_restores() {
        let (fallback, game) = profiles();
        let now = Instant::now();
        let mut controller = Controller::default();
        controller.update(Some(&game), Some(&fallback), now);
        let active = now + SETTLE;
        let action = controller.next(active).unwrap();
        controller.record(action, Outcome::Applied, active);
        assert!(controller.next(active).is_none());
        controller.connection_changed("mouse");
        let action = controller.next(active).unwrap();
        assert!(matches!(action.value, Value::Dpi(1600)));
        controller.record(action, Outcome::Applied, active);
        controller.release(active);
        let action = controller.next(active).unwrap();
        assert!(action.releasing && matches!(action.value, Value::Dpi(800)));
        controller.record(action, Outcome::Applied, active);
        assert!(!controller.has_work());
    }

    #[test]
    fn uncertain_wheel_write_owns_only_possible_profile_values() {
        for before in [720, 650] {
            let (mut fallback, mut game) = profiles();
            game.apply_on_activation = false;
            game.follow_wheel_range = true;
            fallback.devices.get_mut("mouse").unwrap().wheel_range = Some(540);
            game.devices.get_mut("mouse").unwrap().wheel_range = Some(720);
            let now = Instant::now();
            let mut controller = Controller::default();
            controller.update(Some(&game), Some(&fallback), now);
            let action = controller.next(now + SETTLE).unwrap();
            controller.record(action, Outcome::Applied, now + SETTLE);

            game.devices.get_mut("mouse").unwrap().wheel_range = Some(810);
            controller.update(Some(&game), Some(&fallback), now + SETTLE);
            let action = controller.next(now + SETTLE * 2).unwrap();
            controller.record(
                action,
                Outcome::WheelWriteUncertain {
                    before,
                    error: "reply lost".into(),
                },
                now + SETTLE * 2,
            );
            controller.release(now + SETTLE * 2);
            let release = controller.next(now + SETTLE * 2).unwrap();
            assert!(release.releases_wheel_range());
            assert!(release.owns_live_wheel_range(810));
            assert_eq!(release.owns_live_wheel_range(720), before == 720);
            assert!(!release.owns_live_wheel_range(650));
            assert!(matches!(release.value, Value::WheelRange(540)));
            controller.record(release, Outcome::WheelRangeRelinquished, now + SETTLE * 2);
            assert!(!controller.has_work());
        }
    }
}
