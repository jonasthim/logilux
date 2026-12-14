use super::{Service, boot_id};
use crate::{
    devices::{
        assignment_controls::{MappingRecovery, Restoration, apply_profile_mapping},
        discover_with_connections,
    },
    error::{Error, Result},
    model::Profile,
    store::{MappingJournal, Store},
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
    suppressed: BTreeMap<Key, MappingRecovery>,
    recoveries: BTreeMap<Key, MappingRecovery>,
    retry: BTreeMap<Key, (Instant, String)>,
    ready_at: Option<Instant>,
    notice: Option<String>,
}

impl ProfileMappings {
    pub fn load(&mut self, journal: Vec<MappingJournal>) {
        for entry in journal {
            let (records, recovery) = match entry {
                MappingJournal::Pending(recovery) => (&mut self.recoveries, recovery),
                MappingJournal::Suppressed { recovery } => (&mut self.suppressed, recovery),
            };
            let (device, control) = recovery.control();
            records.insert((device.to_owned(), control), recovery);
        }
    }

    pub fn has_work(&self) -> bool {
        !self.desired.is_empty() || self.has_recoveries() || !self.suppressed.is_empty()
    }

    pub fn has_recoveries(&self) -> bool {
        !self.recoveries.is_empty()
    }

    pub fn has_pending_device(&self, matches: impl Fn(&str) -> bool) -> bool {
        self.recoveries.keys().any(|(device, _)| matches(device))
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
            .chain((!self.suppressed.is_empty()).then_some(
                "A mapping changed outside Logilux. Automatic updates are paused for that button while its saved target and connection stay the same."
            ))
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
            self.desired = desired;
            self.ready_at = Some(now + SETTLE);
        }
    }

    fn clear_stale_suppression(&mut self, store: &Store, sysfs: &std::path::Path) -> Result<()> {
        if self.suppressed.is_empty() {
            return Ok(());
        }
        let boot = boot_id()?;
        let stale = self
            .suppressed
            .iter()
            .filter(|&(key, proof)| {
                self.desired.get(key) != Some(&proof.target())
                    || proof.boot_id != boot
                    || !proof.original_interface_present(sysfs).unwrap_or(true)
            })
            .map(|(key, _)| key.clone())
            .collect::<Vec<_>>();
        for key in stale {
            store.clear_mapping_recovery(&key.0, key.1)?;
            self.suppressed.remove(&key);
        }
        Ok(())
    }

    fn restore_next(&self, now: Instant) -> Option<Key> {
        self.recoveries
            .keys()
            .find(|key| !self.confirmed.contains_key(*key) && self.due(key, now))
            .cloned()
    }

    fn apply_next(&self, now: Instant, available: impl Fn(&str) -> bool) -> Option<(Key, u16)> {
        if self.ready_at.is_some_and(|ready| now < ready) {
            return None;
        }
        self.desired.iter().find_map(|(key, &target)| {
            (available(&key.0)
                && !self.confirmed.contains_key(key)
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

    fn release(&mut self) {
        // Keep the intended targets through shutdown so any outside change
        // detected during restoration is still respected on the next launch.
        self.confirmed.clear();
        self.retry.clear();
    }
}

impl Service {
    fn refresh_profile_mapping_reservations(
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
        self.profile_mappings
            .clear_stale_suppression(&self.store, &self.sysfs)
    }

    pub(super) fn reconcile_profile_mappings(
        &mut self,
        persistent: Option<Uuid>,
        foreground: Option<Uuid>,
        now: Instant,
    ) -> Result<()> {
        self.refresh_profile_mapping_reservations(persistent, foreground, now)?;
        if let Some(key) = self.profile_mappings.restore_next(now) {
            self.restore_profile_mapping(key, now + IO_BUDGET);
        } else if let Some((key, target)) = self
            .profile_mappings
            .apply_next(now, |id| !self.pairing.blocks(id))
            && let Err(error) = self.claim_profile_mapping(&key, target, now + IO_BUDGET)
        {
            self.profile_mappings.record_error(key, error);
        }
        Ok(())
    }

    pub(super) fn guard_manual_button_mappings(
        &mut self,
        device: &str,
        controls: impl IntoIterator<Item = u16>,
    ) -> Result<()> {
        // A request can arrive after a profile change and before the next tick.
        let persistent = self.store.persistent_profile()?;
        let foreground = self.foreground_application(persistent);
        self.refresh_profile_mapping_reservations(persistent, foreground, Instant::now())?;
        controls
            .into_iter()
            .try_for_each(|control| self.require_native_mapping_idle(device, control))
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
            let endpoint = self
                .read_hidpp_current(&connections, &device, deadline, super::HidppRead::Profile)?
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
            let suppress = matches!(outcome, Restoration::Changed | Restoration::AlreadyBaseline)
                && self.profile_mappings.desired.get(&key) == Some(&recovery.target());
            if suppress {
                self.store.suppress_mapping_recovery(recovery)?;
            } else {
                self.store.clear_mapping_recovery(&key.0, key.1)?;
            }
            Ok((outcome, suppress))
        }) {
            Ok((outcome, suppress)) => {
                let recovery = self.profile_mappings.recoveries.remove(&key);
                if suppress && let Some(recovery) = recovery {
                    self.profile_mappings
                        .suppressed
                        .insert(key.clone(), recovery);
                }
                self.profile_mappings.retry.remove(&key);
                self.assignment_observation = None;
                match outcome {
                    Restoration::Restored | Restoration::AlreadyBaseline => {}
                    Restoration::Changed => {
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
        self.profile_mappings.release();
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
