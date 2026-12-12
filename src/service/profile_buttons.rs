use super::Service;
use crate::{
    button_macro::ButtonMacro,
    devices::{assignment_controls::TemporaryDiversion, registry},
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
    paused: bool,
    manual: bool,
    retries: BTreeMap<String, BTreeMap<u16, Instant>>,
}

impl ProfileButtons {
    pub fn has_owner(&self) -> bool {
        self.owner.is_some()
    }

    pub fn set_manual(&mut self, manual: bool) {
        self.manual = manual;
    }

    pub fn pause(&mut self) {
        self.paused = self.owner.is_some();
    }

    fn update_owner(&mut self, owner: Option<Owner>) -> bool {
        if self.owner == owner {
            return false;
        }
        self.owner = owner;
        self.paused = false;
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
        let persistent = self.store.persistent_profile()?;
        let foreground = self.foreground_application(persistent);
        let expected = self
            .selected_button_profile(persistent, foreground)?
            .map(|profile| (profile.id, profile.revision));
        Ok(!self.profile_buttons.paused
            && expected.is_some()
            && expected == self.profile_buttons.owner)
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
        self.reap_macro();
        if self.profile_buttons.paused || self.profile_buttons.manual || self.macro_job.is_some() {
            return Ok(());
        }
        let target = self
            .selected_button_profile(persistent, foreground)?
            .and_then(|profile| {
                profile.button_macros.iter().find_map(|(id, controls)| {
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
                self.profile_buttons
                    .retries
                    .entry(device)
                    .or_default()
                    .insert(control, Instant::now() + RETRY_DELAY);
                return Err(error);
            }
            self.macro_status = Some("Profile button macros armed".into());
            self.macro_error = None;
        }
        Ok(())
    }

    fn arm_profile_button(
        &mut self,
        device_id: &str,
        control_id: u16,
        macro_id: Uuid,
        deadline: Instant,
    ) -> Result<()> {
        let definition = self.saved_macro(macro_id)?;
        Self::validate_playback_steps(&definition)?;
        Self::require_macro_output()?;
        let (physical, connections) = crate::devices::discover_with_connections(&self.sysfs);
        let mut device = self
            .device_registry
            .resolve_profile_endpoint(&physical, device_id)?;
        if device.kind == "UNKNOWN" {
            let observed = registry::probe_until(&device, deadline)?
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
        state.pause();
        assert!(!state.update_owner(Some((id, 1))));
        assert!(state.paused);
        assert!(state.update_owner(Some((id, 2))));
        assert!(!state.paused);
    }
}
