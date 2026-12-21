//! Connection-bound recovery for script input subscriptions.
use super::{
    Connections, Device, HidConnection,
    assignment_controls::{original_button_interface_present, verify_before_write},
    gaming_keys::GamingKeyEvent,
    hidpp_controls::LightingSoftwareIds,
    mouse_buttons::MouseButtonEvent,
    registry,
};
use crate::error::{Error, Result};
use serde::{Deserialize, Serialize};
use std::{path::Path, time::Instant};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ScriptInputKind {
    Keyboard,
    Mouse,
}

impl ScriptInputKind {
    pub(crate) const ALL: [Self; 2] = [Self::Keyboard, Self::Mouse];

    pub(crate) fn device_kind(self) -> &'static str {
        match self {
            Self::Keyboard => "KEYBOARD",
            Self::Mouse => "MOUSE",
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Keyboard => "Gaming-key routing",
            Self::Mouse => "Mouse-button notifications",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) enum ScriptInputEvent {
    Keyboard(GamingKeyEvent),
    Mouse(MouseButtonEvent),
}

/// Each kind has a separate persistent reservation. Keep the serialized fields
/// compatible with the original gaming-key recovery record.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct ScriptInputRoute {
    pub(crate) boot_id: String,
    pub(crate) device: Device,
    connection: HidConnection,
}

impl ScriptInputRoute {
    pub(crate) fn prepare(
        device: &Device,
        connections: &Connections,
        boot_id: String,
    ) -> Result<Self> {
        let connection = connections.observed_hid(device).ok_or_else(|| {
            Error::Unavailable("The script input device connection is unavailable".into())
        })?;
        Ok(Self {
            boot_id,
            device: device.clone(),
            connection: connection.clone(),
        })
    }

    pub(crate) fn original_interface_present(&self, sysfs: &Path) -> Result<bool> {
        original_button_interface_present(sysfs, &self.device, &self.connection)
    }

    pub(crate) fn set_mkey_bank(
        &self,
        sysfs: &Path,
        connections: &Connections,
        bank: u8,
        deadline: Instant,
        software_id: u8,
        software_ids: &mut LightingSoftwareIds,
    ) -> Result<()> {
        if connections.observed_hid(&self.device) != Some(&self.connection) {
            return Err(Error::HidDeviceChanged(
                "Script keyboard connection changed",
            ));
        }
        let mut client = registry::open_lighting_verified(
            sysfs,
            connections,
            &self.device,
            deadline,
            software_id,
            software_ids,
            true,
        )?;
        let result = client.set_mkey_bank(bank, |client| {
            verify_before_write(sysfs, connections, &self.device, client)
        });
        if !client.is_healthy() {
            software_ids.retire(software_id);
        }
        result
    }

    pub(crate) fn set(
        &self,
        sysfs: &Path,
        connections: &Connections,
        kind: ScriptInputKind,
        enabled: bool,
        deadline: Instant,
        before_set: impl FnOnce() -> Result<()>,
    ) -> Result<()> {
        if connections.observed_hid(&self.device) != Some(&self.connection) {
            return Err(Error::HidDeviceChanged(
                "Script input device connection changed",
            ));
        }
        let mut client =
            registry::open_current_verified(sysfs, connections, &self.device, deadline)?;
        let verify = |client: &mut _| verify_before_write(sysfs, connections, &self.device, client);
        match kind {
            ScriptInputKind::Keyboard => {
                client.set_gaming_key_diversion(enabled, verify, before_set)
            }
            ScriptInputKind::Mouse => client.set_mouse_button_spy(enabled, verify, before_set),
        }
    }
}
