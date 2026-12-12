use super::{
    Connections, Device, Feature, Hidpp, Reporting, Transport,
    diversion::{original_button_interface_present, verify_before_write},
    known_endpoint, read_current_until, stale_mapping,
};
use crate::{
    devices::HidConnection,
    error::{Error, Result},
};
use serde::{Deserialize, Serialize};
use std::{path::Path, time::Instant};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct MappingRecovery {
    device: Device,
    connection: HidConnection,
    baseline: Reporting,
    applied: Reporting,
    pub boot_id: String,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Restoration {
    Complete,
    Changed,
    Disconnected,
}

impl MappingRecovery {
    pub fn control(&self) -> (&str, u16) {
        (&self.device.id, self.baseline.control_id)
    }

    pub fn target(&self) -> u16 {
        self.applied.mapped_to.unwrap_or(self.applied.control_id)
    }

    pub fn original_interface_present(&self, sysfs: &Path) -> Result<bool> {
        original_button_interface_present(sysfs, &self.device, &self.connection)
    }

    pub fn restore(
        &self,
        sysfs: &Path,
        connections: &Connections,
        boot_id: &str,
        deadline: Instant,
    ) -> Result<Restoration> {
        if self.boot_id != boot_id || !self.original_interface_present(sysfs)? {
            return Ok(Restoration::Disconnected);
        }
        if connections.observed_hid(&self.device) != Some(&self.connection) {
            return Err(stale_mapping());
        }
        read_current_until(sysfs, connections, &self.device, deadline, |client| {
            let feature = client.remapping_feature()?;
            self.restore_control(client, feature, |client| {
                verify_before_write(sysfs, connections, &self.device, client)
            })
        })
    }

    fn restore_control<T: Transport>(
        &self,
        client: &mut Hidpp<T>,
        feature: Feature,
        verify: impl FnOnce(&mut Hidpp<T>) -> Result<()>,
    ) -> Result<Restoration> {
        let current = client.button_reporting(feature, self.baseline.control_id)?;
        if current == self.baseline {
            return Ok(Restoration::Complete);
        }
        if current != self.applied {
            return Ok(Restoration::Changed);
        }
        let target = self.baseline.mapped_to.unwrap_or(self.baseline.control_id);
        client.set_button_target(feature, current, target, verify)?;
        Ok(Restoration::Complete)
    }
}

pub(crate) fn apply_profile_mapping(
    sysfs: &Path,
    connections: &Connections,
    device: &Device,
    (control, target): (u16, u16),
    boot_id: &str,
    deadline: Instant,
    mut record_recovery: impl FnMut(Option<MappingRecovery>) -> Result<()>,
) -> Result<MappingRecovery> {
    if !known_endpoint(device) {
        return Err(stale_mapping());
    }
    let connection = connections.observed_hid(device).ok_or_else(stale_mapping)?;
    read_current_until(sysfs, connections, device, deadline, |client| {
        let feature = client.remapping_feature()?;
        let inventory = client.button_inventory(feature)?;
        if !inventory
            .targets(control)
            .any(|candidate| candidate.id == target)
        {
            return Err(Error::Unavailable(
                "The device does not advertise this profile button mapping".into(),
            ));
        }
        let baseline = client.button_reporting(feature, control)?;
        if baseline.is_diverted() {
            return Err(Error::Unavailable(
                "The button is currently sending its input to software".into(),
            ));
        }
        let original = baseline.mapped_to.unwrap_or(control);
        if !inventory
            .targets(control)
            .any(|candidate| candidate.id == original)
        {
            return Err(Error::Unavailable(
                "The existing button mapping cannot be restored".into(),
            ));
        }
        let mapped_to = (control != target).then_some(target);
        verify_before_write(sysfs, connections, device, client)?;
        let recovery = MappingRecovery {
            device: device.clone(),
            connection: connection.clone(),
            applied: Reporting {
                mapped_to,
                ..baseline.clone()
            },
            baseline: baseline.clone(),
            boot_id: boot_id.into(),
        };
        if baseline != recovery.applied {
            record_recovery(Some(recovery.clone()))?;
            let mut may_have_written = false;
            let result = client.set_button_target(feature, baseline.clone(), target, |client| {
                verify_before_write(sysfs, connections, device, client)?;
                if client.button_reporting(feature, control)? != baseline {
                    return Err(stale_mapping());
                }
                may_have_written = true;
                Ok(())
            });
            if result.is_err() && !may_have_written {
                record_recovery(None)?;
            }
            result?;
        }
        Ok(recovery)
    })
}
