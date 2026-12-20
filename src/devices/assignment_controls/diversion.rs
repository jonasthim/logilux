//! Own the temporary reporting bit without changing a control's native mapping.
use super::{
    Connections, Device, Feature, Hidpp, REPROGRAMMABLE_CONTROLS, Reporting, SET_CONTROL_REPORTING,
    Transport, known_endpoint, read_current_until, registry,
};
use crate::devices::HidConnection;
use crate::error::{Error, Result};
use std::{
    path::Path,
    time::{Duration, Instant},
};

const TEMPORARY: u16 = 0x01;
const UPDATE_TEMPORARY: u8 = 0x02;

#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    Prepared,
    PossiblyDiverted,
    Restored,
}

/// A single-use reservation for one control on an observed HID++ connection.
///
/// Keep the reservation until restoration succeeds. The update may reach the
/// device even if its acknowledgement is lost. No hardware writes run on drop.
#[must_use]
pub struct TemporaryDiversion {
    device: Device,
    connection: HidConnection,
    baseline: Reporting,
    state: State,
}

#[derive(serde::Serialize, serde::Deserialize)]
pub(crate) struct DiversionRecovery {
    device: Device,
    connection: HidConnection,
    baseline: Reporting,
    pub(crate) boot_id: String,
    #[serde(default)]
    pub(crate) macro_id: Option<uuid::Uuid>,
}

impl DiversionRecovery {
    pub(crate) fn target(&self) -> (&str, u16) {
        (&self.device.id, self.baseline.control_id)
    }

    pub(crate) fn original_interface_present(&self, sysfs: &Path) -> Result<bool> {
        original_button_interface_present(sysfs, &self.device, &self.connection)
    }

    pub(crate) fn restore(
        self,
        sysfs: &Path,
        connections: &Connections,
        deadline: Instant,
    ) -> Result<()> {
        TemporaryDiversion {
            device: self.device,
            connection: self.connection,
            baseline: self.baseline,
            state: State::PossiblyDiverted,
        }
        .restore_until(sysfs, connections, deadline)
    }
}

impl TemporaryDiversion {
    /// Inspect capabilities and save the exact reporting state. No settings change.
    pub fn prepare(
        sysfs: &Path,
        connections: &Connections,
        device: &Device,
        control_id: u16,
    ) -> Result<Self> {
        Self::prepare_until(
            sysfs,
            connections,
            device,
            control_id,
            Instant::now() + Duration::from_secs(5),
        )
    }

    pub(crate) fn prepare_until(
        sysfs: &Path,
        connections: &Connections,
        device: &Device,
        control_id: u16,
        deadline: Instant,
    ) -> Result<Self> {
        if !crate::model::valid_macro_button(control_id) || !known_endpoint(device) {
            return Err(Error::Unavailable(
                "Choose a non-primary button on an identified device".into(),
            ));
        }
        let connection = connections
            .observed_hid(device)
            .ok_or_else(connection_changed)?
            .clone();
        let baseline = read_current_until(sysfs, connections, device, deadline, |client| {
            let feature = client.button_diversion_feature()?;
            if !client
                .button_inventory(feature)?
                .controls
                .iter()
                .any(|control| control.id == control_id && control.supports_macro_trigger())
            {
                return Err(Error::Unavailable(
                    "The device does not allow this button to be assigned to software".into(),
                ));
            }
            let reporting = client.button_reporting(feature, control_id)?;
            if reporting.is_diverted() {
                return Err(Error::Unavailable(
                    "The button is already sending its input to software".into(),
                ));
            }
            Ok(reporting)
        })?;
        Ok(Self {
            device: device.clone(),
            connection,
            baseline,
            state: State::Prepared,
        })
    }

    pub(crate) fn matches_reporting(&self, reported: &Reporting) -> bool {
        &self.baseline == reported
    }

    /// Check the prepared state again before enabling temporary reporting.
    pub fn activate(&mut self, sysfs: &Path, connections: &Connections) -> Result<()> {
        self.activate_before_until(
            sysfs,
            connections,
            Instant::now() + Duration::from_secs(5),
            || Ok(()),
        )
    }

    pub(crate) fn recovery(&self, boot_id: String, macro_id: uuid::Uuid) -> DiversionRecovery {
        DiversionRecovery {
            device: self.device.clone(),
            connection: self.connection.clone(),
            baseline: self.baseline.clone(),
            boot_id,
            macro_id: Some(macro_id),
        }
    }

    pub(crate) fn activate_before_until(
        &mut self,
        sysfs: &Path,
        connections: &Connections,
        deadline: Instant,
        record: impl FnOnce() -> Result<()>,
    ) -> Result<()> {
        if self.state != State::Prepared {
            return Err(Error::Unavailable(
                "Prepare a new button reservation before enabling it".into(),
            ));
        }
        self.check_connection(connections)?;
        let device = &self.device;
        let baseline = &self.baseline;
        let state = &mut self.state;
        read_current_until(sysfs, connections, device, deadline, |client| {
            let feature = client.button_diversion_feature()?;
            if client.button_reporting(feature, baseline.control_id)? != *baseline {
                return Err(Error::Unavailable(
                    "Button reporting changed before activation. Read the device again.".into(),
                ));
            }
            verify_before_write(sysfs, connections, device, client)?;
            record()?;
            verify_before_write(sysfs, connections, device, client)?;
            *state = State::PossiblyDiverted;
            client.set_temporary_diversion(feature, baseline, true)
        })
    }

    pub fn needs_restore(&self) -> bool {
        self.state == State::PossiblyDiverted
    }

    /// Restore the original reporting state if the connection and settings still match.
    pub fn restore(&mut self, sysfs: &Path, connections: &Connections) -> Result<()> {
        self.restore_until(sysfs, connections, Instant::now() + Duration::from_secs(5))
    }

    fn restore_until(
        &mut self,
        sysfs: &Path,
        connections: &Connections,
        deadline: Instant,
    ) -> Result<()> {
        if !self.needs_restore() {
            self.state = State::Restored;
            return Ok(());
        }
        self.check_connection(connections)?;
        let baseline = &self.baseline;
        read_current_until(sysfs, connections, &self.device, deadline, |client| {
            let feature = client.button_diversion_feature()?;
            let current = client.button_reporting(feature, baseline.control_id)?;
            if current == *baseline {
                return Ok(());
            }
            if current != diverted(baseline) {
                return Err(Error::Unavailable(
                    "Button settings changed after activation. Review the current mapping before restoring.".into(),
                ));
            }
            verify_before_write(sysfs, connections, &self.device, client)?;
            client.set_temporary_diversion(feature, baseline, false)
        })?;
        self.state = State::Restored;
        Ok(())
    }

    fn check_connection(&self, connections: &Connections) -> Result<()> {
        if connections.observed_hid(&self.device) != Some(&self.connection) {
            return Err(connection_changed());
        }
        Ok(())
    }
}

fn connection_changed() -> Error {
    Error::Unavailable("The connection for this button reservation changed".into())
}

pub(crate) fn original_button_interface_present(
    sysfs: &Path,
    device: &Device,
    connection: &HidConnection,
) -> Result<bool> {
    let path = device.hid_path.as_deref().ok_or_else(connection_changed)?;
    let name = path.file_name().ok_or_else(connection_changed)?;
    let endpoint = sysfs.join("class/hidraw").join(name).join("device");
    if let Some(current) = HidConnection::read(sysfs, &endpoint) {
        return Ok(current == *connection);
    }
    if !endpoint.try_exists()? {
        return Ok(false);
    }
    Err(Error::Unavailable(
        "Could not verify the button connection for restoration".into(),
    ))
}

pub(crate) fn verify_before_write<T: Transport>(
    sysfs: &Path,
    connections: &Connections,
    device: &Device,
    client: &mut Hidpp<T>,
) -> Result<()> {
    registry::verify_identity(
        client,
        device.hidpp.as_ref().ok_or_else(connection_changed)?,
    )?;
    connections
        .owns_hid(sysfs, device)
        .then_some(())
        .ok_or_else(connection_changed)
}

fn diverted(baseline: &Reporting) -> Reporting {
    Reporting {
        flags: baseline.flags | TEMPORARY,
        ..baseline.clone()
    }
}

impl<T: Transport> Hidpp<T> {
    fn button_diversion_feature(&mut self) -> Result<Feature> {
        self.feature(REPROGRAMMABLE_CONTROLS)?
            .ok_or_else(|| Error::Unavailable("The device did not advertise a button table".into()))
    }

    pub(super) fn set_temporary_diversion(
        &mut self,
        feature: Feature,
        baseline: &Reporting,
        enabled: bool,
    ) -> Result<()> {
        let [high, low] = baseline.control_id.to_be_bytes();
        let flags = UPDATE_TEMPORARY | u8::from(enabled);
        // Only dvalid is set. A zero remap leaves the current target in place.
        let payload = [high, low, flags, 0, 0];
        let uncertain = || {
            Error::Unavailable(
                "The device did not confirm the reporting change. Read it again before restoring."
                    .into(),
            )
        };
        let reply = self
            .request(feature.index, SET_CONTROL_REPORTING, &payload)
            .map_err(|_| uncertain())?;
        if reply.get(..payload.len()) != Some(payload.as_slice()) {
            return Err(uncertain());
        }
        let current = self
            .button_reporting(feature, baseline.control_id)
            .map_err(|_| uncertain())?;
        let expected = if enabled {
            diverted(baseline)
        } else {
            baseline.clone()
        };
        if current != expected {
            return Err(uncertain());
        }
        Ok(())
    }
}
