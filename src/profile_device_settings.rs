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
}

#[derive(Clone, PartialEq)]
pub(crate) enum Value {
    Dpi(u16),
    ReportRate(u16),
    Lighting(Lighting),
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Key {
    pub device_id: String,
    pub control: Control,
}

pub(crate) struct Action {
    pub key: Key,
    pub value: Value,
    restore: Value,
    releasing: bool,
}

pub(crate) enum Outcome {
    Applied,
    Unavailable(String),
    WriteFailed(String),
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
}

#[derive(Default)]
pub(crate) struct Controller {
    target: BTreeMap<Key, Override>,
    held: BTreeMap<Key, Previous>,
    ready_at: Option<Instant>,
}

impl Value {
    fn from_settings(settings: &DeviceSettings, control: Control) -> Self {
        match control {
            Control::Dpi => Self::Dpi(settings.dpi[settings.active_dpi]),
            Control::ReportRate => Self::ReportRate(settings.report_rate),
            Control::Lighting => Self::Lighting(settings.lighting.clone()),
        }
    }

    pub(crate) fn label(&self) -> &'static str {
        match self {
            Self::Dpi(_) => "DPI",
            Self::ReportRate(_) => "Report rate",
            Self::Lighting(_) => "Lighting",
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

    pub(crate) fn connection_changed(&mut self, id: &str, now: Instant) {
        for (key, held) in &mut self.held {
            if key.device_id == id {
                held.confirmed = None;
                held.retry_at = now;
                held.error = None;
            }
        }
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
                if let Some(settings) = fallback.devices.get(&key.device_id) {
                    previous.restore = Value::from_settings(settings, key.control);
                }
            }
            if let Some(profile) = foreground
                .filter(|profile| profile.apply_on_activation && profile.id != fallback.id)
            {
                for (id, settings) in &profile.devices {
                    let Some(baseline) = fallback.devices.get(id) else {
                        continue;
                    };
                    for control in [Control::Dpi, Control::ReportRate, Control::Lighting] {
                        let value = Value::from_settings(settings, control);
                        let restore = Value::from_settings(baseline, control);
                        if value != restore {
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
                });
            }
        }
        self.target.iter().find_map(|(key, target)| {
            let due = self.held.get(key).is_none_or(|held| {
                now >= held.retry_at && held.confirmed.as_ref() != Some(&target.value)
            });
            due.then(|| Action {
                key: key.clone(),
                value: target.value.clone(),
                restore: target.restore.clone(),
                releasing: false,
            })
        })
    }

    pub(crate) fn record(&mut self, action: Action, outcome: Outcome, now: Instant) {
        if action.releasing && matches!(outcome, Outcome::Applied) {
            self.held.remove(&action.key);
            return;
        }
        let (confirmed, retry_at, error, touched) = match outcome {
            Outcome::Applied => (Some(action.value), now, None, true),
            Outcome::WriteFailed(error) => (None, now + RETRY_DELAY, Some(error), true),
            Outcome::Unavailable(error) => {
                let previous = self.held.get(&action.key);
                (
                    previous.and_then(|held| held.confirmed.clone()),
                    now + RETRY_DELAY,
                    Some(error),
                    previous.is_some_and(|held| held.touched),
                )
            }
        };
        self.held.insert(
            action.key,
            Previous {
                confirmed,
                restore: action.restore,
                retry_at,
                error,
                touched,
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
        controller.connection_changed("mouse", active);
        let action = controller.next(active).unwrap();
        assert!(matches!(action.value, Value::Dpi(1600)));
        controller.record(action, Outcome::Applied, active);
        controller.release(active);
        let action = controller.next(active).unwrap();
        assert!(action.releasing && matches!(action.value, Value::Dpi(800)));
        controller.record(action, Outcome::Applied, active);
        assert!(!controller.has_work());
    }
}
