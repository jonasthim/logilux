use super::Service;
use crate::{
    button_macro::ButtonMacro,
    devices::assignment_controls::TemporaryDiversion,
    error::{Error, Result},
    model::Profile,
};
use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};
use uuid::Uuid;

const ARM_BUDGET: Duration = Duration::from_millis(300);
const RETRY_DELAY: Duration = Duration::from_secs(2);
type Owner = (Uuid, u64);

#[derive(Default)]
pub(super) struct ProfileButtons {
    owner: Option<Owner>,
    paused: Option<Owner>,
    manual: bool,
    retries: BTreeMap<String, BTreeMap<u16, Instant>>,
    retiring: BTreeMap<(String, u16), Instant>,
}

impl ProfileButtons {
    pub fn has_work(&self) -> bool {
        self.owner.is_some() || !self.retiring.is_empty()
    }

    pub fn set_manual(&mut self, manual: bool) {
        self.manual = manual;
    }

    pub fn is_manual(&self) -> bool {
        self.manual
    }

    fn is_paused(&self) -> bool {
        self.paused.is_some() && self.paused == self.owner
    }

    fn pause(&mut self, owner: Option<Owner>) {
        self.paused = owner;
    }

    pub fn retry_restore(&mut self, device_id: String, control_id: u16) {
        self.retiring
            .entry((device_id, control_id))
            .or_insert_with(|| Instant::now() + RETRY_DELAY);
    }

    fn update_owner(&mut self, owner: Option<Owner>) -> bool {
        if self.owner == owner {
            return false;
        }
        self.owner = owner;
        if self.paused != owner {
            self.paused = None;
        }
        self.retries.clear();
        true
    }
}

fn effective_profile(
    profiles: &[Profile],
    persistent: Option<Uuid>,
    foreground: Option<Uuid>,
    selected: Option<Uuid>,
) -> Option<&Profile> {
    let active = persistent.or(foreground).or(selected)?;
    profiles.iter().find(|profile| {
        profile.id == active && profile.follow_button_macros && !profile.button_macros.is_empty()
    })
}

impl Service {
    fn selected_button_profile(
        &self,
        persistent: Option<Uuid>,
        foreground: Option<Uuid>,
    ) -> Result<Option<&Profile>> {
        Ok(effective_profile(
            &self.application_profiles,
            persistent,
            foreground,
            self.store.selected_profile()?,
        ))
    }

    pub(super) fn can_dispatch_button_press(&self) -> Result<bool> {
        if self.profile_buttons.manual {
            return Ok(true);
        }
        let expected = self.current_button_profile()?;
        Ok(expected.is_some()
            && expected == self.profile_buttons.owner
            && expected != self.profile_buttons.paused)
    }

    fn current_button_profile(&self) -> Result<Option<Owner>> {
        let persistent = self.store.persistent_profile()?;
        let foreground = self.foreground_application(persistent);
        Ok(self
            .selected_button_profile(persistent, foreground)?
            .map(|profile| (profile.id, profile.revision)))
    }

    pub(super) fn pause_profile_buttons(&mut self) -> Result<()> {
        let owner = self.current_button_profile();
        self.profile_buttons.pause(
            owner
                .as_ref()
                .copied()
                .unwrap_or(self.profile_buttons.owner),
        );
        owner.map(|_| ())
    }

    fn retry_profile_button_restore(&mut self, now: Instant) -> Result<()> {
        let retiring = self
            .profile_buttons
            .retiring
            .iter()
            .find(|((device, control), retry)| {
                now >= **retry
                    && self
                        .button_macros
                        .get(device)
                        .is_none_or(|group| !group.bindings.contains_key(control))
            })
            .map(|(key, _)| key.clone());
        if let Some((device, control)) = retiring {
            let restore = self
                .restore_button_diversions_until(Instant::now() + ARM_BUDGET, |record| {
                    record.target() == (device.as_str(), control)
                });
            let key = (device, control);
            if restore.is_ok() {
                self.profile_buttons.retiring.remove(&key);
            } else {
                self.profile_buttons
                    .retiring
                    .insert(key, Instant::now() + RETRY_DELAY);
            }
            restore?;
        }
        Ok(())
    }

    pub(super) fn reconcile_profile_buttons(
        &mut self,
        persistent: Option<Uuid>,
        foreground: Option<Uuid>,
        now: Instant,
    ) -> Result<()> {
        let desired = self
            .selected_button_profile(persistent, foreground)?
            .map(|profile| (profile.id, profile.revision));
        if self.profile_buttons.update_owner(desired) && !self.profile_buttons.manual {
            self.stop_button_groups(|_| true)?;
        }
        let restore = self.retry_profile_button_restore(now);
        self.reap_macro();
        let manual_playback = self.macro_job.as_ref().is_some_and(|(cancel, _)| {
            !self
                .button_macros
                .values()
                .any(|group| group.playback_control(cancel).is_some())
        });
        if self.profile_buttons.is_paused() || self.profile_buttons.manual || manual_playback {
            return restore;
        }
        let target = self
            .selected_button_profile(persistent, foreground)?
            .and_then(|profile| {
                profile.button_macros.iter().find_map(|(id, controls)| {
                    if self.pairing.blocks(id) {
                        return None;
                    }
                    let group = self.button_macros.get(id);
                    let retries = self.profile_buttons.retries.get(id);
                    controls.iter().find_map(|(&control, &macro_id)| {
                        (group.is_none_or(|group| !group.bindings.contains_key(&control))
                            && retries
                                .and_then(|controls| controls.get(&control))
                                .is_none_or(|&retry| now >= retry))
                        .then(|| (id.clone(), control, macro_id))
                    })
                })
            });
        if let Some((device, control, macro_id)) = target {
            if let Err(error) =
                self.arm_profile_button(&device, control, macro_id, Instant::now() + ARM_BUDGET)
            {
                if self
                    .store
                    .button_diversions()?
                    .iter()
                    .any(|row| row.recovery.target() == (device.as_str(), control))
                {
                    self.profile_buttons.retry_restore(device.clone(), control);
                }
                self.profile_buttons
                    .retries
                    .entry(device)
                    .or_default()
                    .insert(control, Instant::now() + RETRY_DELAY);
                return Err(error);
            }
            self.profile_buttons.retiring.remove(&(device, control));
            self.macro_status = Some("Profile button macros armed".into());
            self.macro_error = None;
        }
        restore
    }

    fn arm_profile_button(
        &mut self,
        device_id: &str,
        control_id: u16,
        macro_id: Uuid,
        deadline: Instant,
    ) -> Result<()> {
        self.require_native_mapping_idle(device_id, control_id)?;
        let definition = self.saved_macro(macro_id)?;
        Self::validate_playback_steps(&definition)?;
        Self::require_macro_output()?;
        let (physical, connections) = crate::devices::discover_with_connections(&self.sysfs);
        let mut device = self
            .device_registry
            .resolve_profile_endpoint(&physical, device_id)?;
        if device.kind == "UNKNOWN" {
            let observed = self
                .read_hidpp_current(&connections, &device, deadline, super::HidppRead::Profile)?
                .into_iter()
                .find(|reply| reply.device.id == device_id)
                .ok_or_else(|| Error::Unavailable("The saved receiver unit is missing".into()))?;
            device = observed.device.clone();
            self.device_registry.observe_endpoint(observed);
        }
        if self
            .button_macros
            .get(device_id)
            .is_some_and(|group| !group.shares_connection(&connections, &device))
        {
            self.stop_button_groups(|group| group.device.id == device_id)?;
            return Err(Error::Unavailable("The button device reconnected".into()));
        }
        self.restore_button_diversions_until(deadline, |record| {
            record.target() == (device_id, control_id)
        })?;
        let mut reservation = TemporaryDiversion::prepare_until(
            &self.sysfs,
            &connections,
            &device,
            control_id,
            deadline,
        )?;
        let observer = if self.button_macros.contains_key(device_id) {
            None
        } else {
            Some(ButtonMacro::observer(
                &self.sysfs,
                &connections,
                &device,
                deadline,
            )?)
        };
        self.activate_button(&connections, &mut reservation, macro_id, deadline, true)?;
        if let Some(observer) = observer {
            self.button_macros.insert(
                device_id.into(),
                ButtonMacro::start(
                    observer,
                    self.sysfs.clone(),
                    device,
                    connections,
                    [(control_id, definition)].into(),
                ),
            );
        } else {
            self.button_macros
                .get_mut(device_id)
                .expect("existing observer")
                .add_binding(control_id, definition);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn usable_profile(name: &str) -> Profile {
        let mut profile = Profile::new(name).unwrap();
        profile.follow_button_macros = true;
        profile
            .button_macros
            .insert("mouse".into(), [(0x56, Uuid::new_v4())].into());
        profile
    }

    #[test]
    fn persistent_and_foreground_profiles_override_desktop_preferences() {
        let desktop = usable_profile("Desktop");
        let game = usable_profile("Game");
        let unarmed = Profile::new("No buttons").unwrap();
        let profiles = [desktop.clone(), game.clone(), unarmed.clone()];
        let active = |persistent, foreground| {
            effective_profile(&profiles, persistent, foreground, Some(desktop.id))
                .map(|profile| profile.id)
        };
        assert_eq!(active(None, None), Some(desktop.id));
        assert_eq!(active(None, Some(game.id)), Some(game.id));
        assert_eq!(active(None, Some(unarmed.id)), None);
        assert_eq!(active(Some(unarmed.id), Some(game.id)), None);
        assert_eq!(active(Some(desktop.id), Some(game.id)), Some(desktop.id));
    }

    #[test]
    fn stop_remains_paused_until_the_effective_saved_revision_changes() {
        let mut state = ProfileButtons::default();
        let id = Uuid::new_v4();
        assert!(state.update_owner(Some((id, 1))));
        // Stop can see revision 2 before the next profile tick does.
        state.pause(Some((id, 2)));
        assert!(state.update_owner(Some((id, 2))));
        assert!(state.is_paused());
        assert!(!state.update_owner(Some((id, 2))));
        assert!(state.is_paused());
        assert!(state.update_owner(Some((id, 3))));
        assert!(!state.is_paused());
    }
}
