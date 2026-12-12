use super::{Service, boot_id};
use crate::{
    devices::{
        assignment_controls::{MappingRecovery, Restoration, apply_profile_mapping},
        discover_with_connections, registry,
    },
    error::{Error, Result},
    model::Profile,
};
use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};
use uuid::Uuid;

const SETTLE: Duration = Duration::from_millis(350);
const RETRY_DELAY: Duration = Duration::from_secs(2);
const IO_BUDGET: Duration = Duration::from_millis(300);
type Key = (String, u16);

#[derive(Default)]
pub(super) struct ProfileMappings {
    desired: BTreeMap<Key, u16>,
    confirmed: BTreeMap<Key, MappingRecovery>,
    suppressed: BTreeMap<Key, u16>,
    recoveries: BTreeMap<Key, MappingRecovery>,
    retry: BTreeMap<Key, (Instant, String)>,
    ready_at: Option<Instant>,
    notice: Option<String>,
}

impl ProfileMappings {
    pub fn load(&mut self, recoveries: Vec<MappingRecovery>) {
        self.recoveries = recoveries
            .into_iter()
            .map(|entry| {
                let (device, control) = entry.control();
                ((device.to_owned(), control), entry)
            })
            .collect();
    }

    pub fn has_work(&self) -> bool {
        !self.desired.is_empty() || self.has_recoveries()
    }

    pub fn has_recoveries(&self) -> bool {
        !self.recoveries.is_empty()
    }

    pub fn reserves(&self, device: &str, control: u16) -> bool {
        let key = (device.to_owned(), control);
        self.recoveries.contains_key(&key)
            || (self.desired.contains_key(&key) && !self.suppressed.contains_key(&key))
    }

    pub fn diagnostics(&self) -> impl Iterator<Item = &str> {
        self.notice
            .iter()
            .map(String::as_str)
            .chain(self.retry.values().map(|(_, error)| error.as_str()))
    }

    pub fn observe(&mut self, sysfs: &std::path::Path) {
        self.confirmed
            .retain(|_, proof| proof.original_interface_present(sysfs).unwrap_or(true));
    }

    fn set_desired(&mut self, profile: Option<&Profile>, now: Instant) {
        let desired = profile
            .filter(|profile| profile.follow_button_mappings)
            .into_iter()
            .flat_map(|profile| &profile.button_mappings)
            .flat_map(|(id, mappings)| {
                mappings
                    .iter()
                    .map(|(&control, &target)| ((id.clone(), control), target))
            })
            .collect::<BTreeMap<_, _>>();
        if desired != self.desired {
            self.retry
                .retain(|key, _| self.desired.get(key) == desired.get(key));
            self.confirmed
                .retain(|key, proof| desired.get(key) == Some(&proof.target()));
            self.suppressed
                .retain(|key, target| desired.get(key) == Some(target));
            self.desired = desired;
            self.ready_at = Some(now + SETTLE);
        }
    }

    fn restore_next(&self, now: Instant) -> Option<Key> {
        self.recoveries
            .keys()
            .find(|key| !self.confirmed.contains_key(*key) && self.due(key, now))
            .cloned()
    }

    fn apply_next(&self, now: Instant) -> Option<(Key, u16)> {
        if self.ready_at.is_some_and(|ready| now < ready) {
            return None;
        }
        self.desired.iter().find_map(|(key, &target)| {
            (!self.confirmed.contains_key(key)
                && !self.recoveries.contains_key(key)
                && !self.suppressed.contains_key(key)
                && self.due(key, now))
            .then(|| (key.clone(), target))
        })
    }

    fn due(&self, key: &Key, now: Instant) -> bool {
        self.retry.get(key).is_none_or(|(retry, _)| now >= *retry)
    }

    fn record_error(&mut self, key: Key, error: Error) {
        let label = format!("Button 0x{:04X}: {error}", key.1);
        self.retry
            .insert(key, (Instant::now() + RETRY_DELAY, label));
    }

    fn release(&mut self, now: Instant) {
        self.set_desired(None, now);
        self.confirmed.clear();
        self.retry.clear();
    }
}

impl Service {
    pub(super) fn reconcile_profile_mappings(
        &mut self,
        persistent: Option<Uuid>,
        foreground: Option<Uuid>,
        now: Instant,
    ) -> Result<()> {
        let active = persistent.or(foreground).or(self.store.selected_profile()?);
        self.profile_mappings.set_desired(
            self.application_profiles
                .iter()
                .find(|profile| Some(profile.id) == active),
            now,
        );
        if let Some(key) = self.profile_mappings.restore_next(now) {
            self.restore_profile_mapping(key, now + IO_BUDGET);
        } else if let Some((key, target)) = self.profile_mappings.apply_next(now)
            && let Err(error) = self.claim_profile_mapping(&key, target, now + IO_BUDGET)
        {
            self.profile_mappings.record_error(key, error);
        }
        Ok(())
    }

    fn claim_profile_mapping(&mut self, key: &Key, target: u16, deadline: Instant) -> Result<()> {
        let (device_id, control) = key;
        if self
            .button_macros
            .get(device_id)
            .is_some_and(|group| group.bindings.contains_key(control))
            || self
                .store
                .button_diversions()?
                .iter()
                .any(|entry| entry.recovery.target() == (device_id, *control))
        {
            return Err(Error::Unavailable(
                "Restore the button macro before changing its native mapping".into(),
            ));
        }
        let (physical, connections) = discover_with_connections(&self.sysfs);
        let mut device = self
            .device_registry
            .resolve_profile_endpoint(&physical, device_id)?;
        if device.kind == "UNKNOWN" {
            let endpoint = registry::probe_until(&device, deadline)?
                .into_iter()
                .find(|reply| reply.device.id == *device_id)
                .ok_or_else(|| Error::Unavailable("The saved receiver unit is missing".into()))?;
            device = endpoint.device.clone();
            self.device_registry.observe_endpoint(endpoint);
        }
        let boot_id = boot_id()?;
        let proof = apply_profile_mapping(
            &self.sysfs,
            &connections,
            &device,
            (*control, target),
            &boot_id,
            deadline,
            |recovery| {
                if let Some(recovery) = recovery {
                    self.store.record_mapping_recovery(&recovery)?;
                    self.profile_mappings
                        .recoveries
                        .insert(key.clone(), recovery);
                } else {
                    self.store.clear_mapping_recovery(device_id, *control)?;
                    self.profile_mappings.recoveries.remove(key);
                }
                Ok(())
            },
        )?;
        self.assignment_observation = None;
        self.profile_mappings.confirmed.insert(key.clone(), proof);
        self.profile_mappings.retry.remove(key);
        Ok(())
    }

    fn restore_profile_mapping(&mut self, key: Key, deadline: Instant) {
        let recovery = &self.profile_mappings.recoveries[&key];
        let (_, connections) = discover_with_connections(&self.sysfs);
        let result =
            boot_id().and_then(|boot| recovery.restore(&self.sysfs, &connections, &boot, deadline));
        match result.and_then(|outcome| {
            self.store.clear_mapping_recovery(&key.0, key.1)?;
            Ok(outcome)
        }) {
            Ok(outcome) => {
                self.profile_mappings.recoveries.remove(&key);
                self.profile_mappings.retry.remove(&key);
                self.assignment_observation = None;
                match outcome {
                    Restoration::Complete => {}
                    Restoration::Changed => {
                        if let Some(&target) = self.profile_mappings.desired.get(&key) {
                            self.profile_mappings.suppressed.insert(key.clone(), target);
                        }
                        self.profile_mappings.notice = Some(format!(
                            "Button 0x{:04X} changed outside Logilux. Its current mapping was kept.",
                            key.1
                        ));
                    }
                    Restoration::Disconnected => {
                        self.profile_mappings.notice = Some(format!(
                            "Button 0x{:04X} disconnected before its previous mapping could be restored.",
                            key.1
                        ));
                    }
                }
            }
            Err(error) => self.profile_mappings.record_error(key, error),
        }
    }

    pub(super) fn release_profile_mappings(&mut self, deadline: Instant) {
        self.profile_mappings.release(Instant::now());
        while Instant::now() < deadline {
            let now = Instant::now();
            let Some(key) = self.profile_mappings.restore_next(now) else {
                break;
            };
            self.restore_profile_mapping(key, deadline.min(now + IO_BUDGET));
        }
    }

    pub(super) fn require_native_mapping_idle(&self, device: &str, control: u16) -> Result<()> {
        if self.profile_mappings.reserves(device, control) {
            Err(Error::Unavailable("An active profile owns this button mapping. Turn off automatic mappings for the profile or switch profiles first.".into()))
        } else {
            Ok(())
        }
    }
}
