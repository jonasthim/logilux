use crate::model::{DeviceSettings, IlluminationSettings, Lighting, Profile, ZoneLighting};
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
    Illumination,
    WheelRange,
}

#[derive(Clone, PartialEq)]
pub(crate) enum Value {
    Dpi(u16),
    ReportRate(u16),
    Lighting(Lighting, BTreeMap<u8, ZoneLighting>),
    Illumination(IlluminationSettings),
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
    ownership: Option<Ownership>,
}

pub(crate) enum Outcome {
    Applied,
    Verified(LiveValue),
    ConnectionChanged,
    Relinquished,
    Unavailable(String),
    WriteFailed(String),
    WriteUncertain {
        before: LiveValue,
        requested: LiveValue,
        before_owned: bool,
        error: String,
    },
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum LiveValue {
    Dpi { x: u16, y: Option<u16> },
    ReportRate(u16),
    Illumination(IlluminationSettings),
    WheelRange(u16),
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
    relinquished: bool,
    ownership: Option<Ownership>,
}

#[derive(Clone, Copy)]
struct Ownership {
    requested: LiveValue,
    before: Option<LiveValue>,
}

impl Ownership {
    fn contains(self, live: LiveValue) -> bool {
        self.requested == live || self.before == Some(live)
    }
}

impl Action {
    pub(crate) fn permits_write(&self, before: LiveValue, requested: LiveValue) -> bool {
        if self.releasing {
            before != requested && self.ownership.is_some_and(|known| known.contains(before))
        } else {
            self.ownership.is_none_or(|known| known.contains(before))
        }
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
            Control::Lighting => Some(Self::Lighting(
                settings.lighting.clone(),
                settings.lighting_zones.clone(),
            )),
            Control::Illumination => settings.illumination.map(Self::Illumination),
            Control::WheelRange => settings.wheel_range.map(Self::WheelRange),
        }
    }

    pub(crate) fn label(&self) -> &'static str {
        match self {
            Self::Dpi(_) => "DPI",
            Self::ReportRate(_) => "Report rate",
            Self::Lighting(..) => "Lighting",
            Self::Illumination(_) => "White illumination",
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
                if !matches!(key.control, Control::WheelRange | Control::Illumination)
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
                    let hidpp_controls = [
                        Control::Dpi,
                        Control::ReportRate,
                        Control::Lighting,
                        Control::Illumination,
                    ]
                    .into_iter()
                    .filter(|_| profile.apply_on_activation);
                    let wheel = profile.follow_wheel_range.then_some(Control::WheelRange);
                    for control in hidpp_controls.chain(wheel) {
                        if let (Some(value), Some(restore)) = (
                            Value::from_settings(settings, control),
                            Value::from_settings(baseline, control),
                        ) && (value != restore
                            || matches!(control, Control::WheelRange | Control::Illumination))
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
                    held.relinquished = false;
                }
            }
            self.target = target;
            self.ready_at = Some(now + SETTLE);
        }
    }

    pub(crate) fn next(&mut self, now: Instant) -> Option<Action> {
        self.next_available(now, true)
    }

    pub(crate) fn next_available(&mut self, now: Instant, wheel_ready: bool) -> Option<Action> {
        if self.ready_at.is_some_and(|ready| now < ready) {
            return None;
        }
        self.held.retain(|key, held| {
            self.target.contains_key(key)
                || (held.touched && held.confirmed.as_ref() != Some(&held.restore))
        });
        // Restore independent controls before a steering-range request
        // that may have to wait for the wheel's shared driver worker.
        if let Some((key, held)) = self
            .held
            .iter()
            .filter(|(key, held)| {
                (wheel_ready || key.control != Control::WheelRange)
                    && !self.target.contains_key(*key)
                    && now >= held.retry_at
            })
            .min_by_key(|(key, _)| key.control == Control::WheelRange)
        {
            return Some(Action {
                key: key.clone(),
                value: held.restore.clone(),
                restore: held.restore.clone(),
                releasing: true,
                ownership: held.ownership,
            });
        }
        self.target.iter().find_map(|(key, target)| {
            let due = (wheel_ready || key.control != Control::WheelRange)
                && self.held.get(key).is_none_or(|held| {
                    !held.relinquished
                        && now >= held.retry_at
                        && (held.confirmed.as_ref() != Some(&target.value)
                            || matches!(key.control, Control::WheelRange | Control::Illumination)
                                && held.restore != target.restore)
                });
            due.then(|| Action {
                key: key.clone(),
                value: target.value.clone(),
                restore: target.restore.clone(),
                releasing: false,
                ownership: self.held.get(key).and_then(|held| {
                    if key.control == Control::Illumination && held.error.is_some() {
                        held.ownership
                    } else {
                        None
                    }
                }),
            })
        })
    }

    pub(crate) fn record(&mut self, action: Action, outcome: Outcome, now: Instant) {
        let applied = matches!(outcome, Outcome::Applied | Outcome::Verified(_));
        if action.releasing && applied {
            self.held.remove(&action.key);
            return;
        }
        let previous = self.held.get(&action.key);
        let prior = previous.and_then(|held| held.ownership);
        let ownership = match &outcome {
            Outcome::Verified(value) => Some(Ownership {
                requested: *value,
                before: None,
            }),
            Outcome::WriteUncertain {
                before,
                requested,
                before_owned,
                ..
            } => Some(Ownership {
                requested: *requested,
                before: (*before_owned || prior.is_some_and(|owned| owned.contains(*before)))
                    .then_some(*before),
            }),
            _ => prior,
        };
        // Wheel and white light ranges can reject otherwise valid saved settings.
        // Keep the last confirmed fallback until both replacement values are verified.
        let restore = if matches!(
            action.key.control,
            Control::WheelRange | Control::Illumination
        ) && !applied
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
            Outcome::Relinquished if action.releasing => {
                self.held.remove(&action.key);
                return;
            }
            Outcome::Relinquished => {
                // Suppress further retries of this target until the selected
                // profile or saved values change. Release no externally owned state.
                self.held.insert(
                    action.key,
                    Previous {
                        confirmed: None,
                        restore,
                        retry_at: now,
                        error: None,
                        touched: false,
                        relinquished: true,
                        ownership: None,
                    },
                );
                return;
            }
            Outcome::Applied if action.key.control == Control::Illumination => (
                Some(action.value),
                now,
                None,
                previous.is_some_and(|held| held.touched),
            ),
            Outcome::Applied | Outcome::Verified(_) => (Some(action.value), now, None, true),
            Outcome::WriteFailed(error) | Outcome::WriteUncertain { error, .. } => {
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
                relinquished: false,
                ownership,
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
    fn foreground_lighting_overrides_are_restored_even_when_shared_settings_match() {
        let (fallback, mut game) = profiles();
        game.devices = fallback.devices.clone();
        let saved = ZoneLighting {
            location: 2,
            lighting: Lighting {
                effect: crate::model::LightingEffect::Off,
                ..Lighting::default()
            },
        };
        game.devices
            .get_mut("mouse")
            .unwrap()
            .lighting_zones
            .insert(0, saved.clone());
        let now = Instant::now();
        let mut controller = Controller::default();
        controller.update(Some(&game), Some(&fallback), now);
        let active = now + SETTLE;
        let action = controller.next(active).unwrap();
        assert!(
            matches!(&action.value, Value::Lighting(_, zones) if zones.get(&0) == Some(&saved))
        );
        controller.record(action, Outcome::Applied, active);
        controller.update(None, Some(&fallback), active);
        let action = controller.next(active + SETTLE).unwrap();
        assert!(
            action.releasing
                && matches!(&action.value, Value::Lighting(_, zones) if zones.is_empty())
        );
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
    fn release_restores_independent_controls_before_waiting_on_steering_range() {
        let (mut fallback, mut game) = profiles();
        game.follow_wheel_range = true;
        fallback.devices.insert(
            "a-wheel".into(),
            DeviceSettings {
                wheel_range: Some(540),
                ..Default::default()
            },
        );
        game.devices.insert(
            "a-wheel".into(),
            DeviceSettings {
                wheel_range: Some(720),
                ..Default::default()
            },
        );
        let now = Instant::now();
        let mut controller = Controller::default();
        controller.update(Some(&game), Some(&fallback), now);
        let active = now + SETTLE;
        let mouse = controller.next_available(active, false).unwrap();
        assert!(matches!(mouse.value, Value::Dpi(1600)));
        controller.record(mouse, Outcome::Applied, active);
        assert!(controller.next_available(active, false).is_none());
        let wheel = controller.next_available(active, true).unwrap();
        assert!(matches!(wheel.value, Value::WheelRange(720)));
        controller.record(wheel, Outcome::Verified(LiveValue::WheelRange(720)), active);
        controller.release(active);
        let mouse = controller.next_available(active, false).unwrap();
        assert!(mouse.releasing && matches!(mouse.value, Value::Dpi(800)));
        controller.record(mouse, Outcome::Applied, active);
        assert!(controller.next_available(active, false).is_none());
        let wheel = controller.next_available(active, true).unwrap();
        assert!(wheel.releasing && matches!(wheel.value, Value::WheelRange(540)));
        controller.record(wheel, Outcome::Verified(LiveValue::WheelRange(540)), active);
        assert!(controller.next(active).is_none());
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
            controller.record(
                action,
                Outcome::Verified(LiveValue::WheelRange(720)),
                now + SETTLE,
            );

            game.devices.get_mut("mouse").unwrap().wheel_range = Some(810);
            controller.update(Some(&game), Some(&fallback), now + SETTLE);
            let action = controller.next(now + SETTLE * 2).unwrap();
            controller.record(
                action,
                Outcome::WriteUncertain {
                    before: LiveValue::WheelRange(before),
                    requested: LiveValue::WheelRange(810),
                    before_owned: false,
                    error: "reply lost".into(),
                },
                now + SETTLE * 2,
            );
            controller.release(now + SETTLE * 2);
            let release = controller.next(now + SETTLE * 2).unwrap();
            let fallback = LiveValue::WheelRange(540);
            assert!(release.permits_write(LiveValue::WheelRange(810), fallback));
            assert_eq!(
                release.permits_write(LiveValue::WheelRange(720), fallback),
                before == 720
            );
            assert!(!release.permits_write(LiveValue::WheelRange(650), fallback));
            assert!(matches!(release.value, Value::WheelRange(540)));
            controller.record(release, Outcome::Relinquished, now + SETTLE * 2);
            assert!(!controller.has_work());
        }
    }
}
