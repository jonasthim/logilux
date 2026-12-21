//! Slot-specific removal on a live modern LIGHTSPEED receiver.
use super::{
    PairedSlot, PairingSlot, pairing_feature, read_receiver_inventory_until,
    read_slot_with_feature, slot_bytes,
};
use crate::{
    devices::{
        Connections, Device,
        hidpp::{Feature, Hidpp},
        hidpp_controls::LightingSoftwareIds,
        observation::Hid,
        registry,
        transport::Transport,
    },
    error::{Error, Result},
};
use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

/// The complete observed slot record is a connection-bound fingerprint.
/// It is kept in the service, never in the desktop confirmation token.
#[derive(Clone, Eq, PartialEq)]
pub(crate) struct ModernRemovalTarget {
    pub slot: u8,
    pub(super) feature: Feature,
    pub(super) record: PairedSlot,
}

pub(crate) struct ModernRemovalResult {
    pub observed: Option<Vec<PairingSlot>>,
    pub status: String,
}

#[derive(Clone, PartialEq)]
pub(crate) struct ModernReceiverConnection {
    sysfs: PathBuf,
    device: Device,
    observed: Hid,
}

impl ModernReceiverConnection {
    pub(crate) fn observe(
        sysfs: &Path,
        connections: &Connections,
        device: &Device,
    ) -> Result<Self> {
        let address = device
            .hidpp
            .as_ref()
            .filter(|address| {
                address.index == 0xff && address.parent_id.is_none() && !address.bluetooth
            })
            .ok_or_else(|| Error::Unavailable("Select the USB receiver itself".into()))?;
        if !device.usb_id.starts_with("046d:") || !address.reports.available() {
            return Err(Error::Unavailable("No receiver control interface".into()));
        }
        let observed = connections
            .observed_hid(device)
            .filter(|hid| {
                hid.text.lines().any(|line| {
                    line.strip_prefix("HID_ID=")
                        .and_then(|id| id.split(':').next())
                        .and_then(|bus| u16::from_str_radix(bus, 16).ok())
                        == Some(3)
                })
            })
            .ok_or_else(|| Error::Unavailable("The selected USB receiver changed".into()))?;
        let connection = Self {
            sysfs: sysfs.to_owned(),
            device: device.clone(),
            observed: observed.clone(),
        };
        connection.check()?;
        Ok(connection)
    }

    fn connections(&self) -> Connections {
        let mut connections = Connections::default();
        if let Some(path) = self.device.hid_path.clone() {
            connections.insert(path, self.device.id.clone(), self.observed.clone());
        }
        connections
    }

    pub(crate) fn check(&self) -> Result<()> {
        self.connections()
            .owns_hid(&self.sysfs, &self.device)
            .then_some(())
            .ok_or_else(|| Error::Unavailable("The selected USB receiver changed".into()))
    }

    pub(crate) fn matches_physical(&self, connections: &Connections) -> bool {
        connections
            .physical_interfaces(&self.device.id)
            .any(|(_, observed)| self.observed.same_physical_connection(observed))
    }

    pub(crate) fn advertises_pairing(&self) -> Result<bool> {
        super::read_current(
            &self.sysfs,
            &self.connections(),
            &self.device,
            Instant::now() + Duration::from_secs(2),
            |client| Ok(client.feature(super::LIGHTSPEED_PAIRING)?.is_some()),
        )
    }

    pub(crate) fn inspect_slots(&self) -> Result<(Vec<PairingSlot>, Vec<ModernRemovalTarget>)> {
        let deadline = Instant::now() + Duration::from_secs(5);
        let connections = self.connections();
        let slots =
            read_receiver_inventory_until(&self.sysfs, &connections, &self.device, deadline)?;
        let mut targets = Vec::new();
        if !slots.is_empty() {
            let inspection = super::read_current(
                &self.sysfs,
                &connections,
                &self.device,
                deadline,
                |client| {
                    let feature = pairing_feature(client)?;
                    for slot in &slots {
                        match read_slot_with_feature(client, feature, slot.slot) {
                            Ok(record) if same_summary(&record, slot) => {
                                targets.push(ModernRemovalTarget {
                                    slot: slot.slot,
                                    feature,
                                    record,
                                });
                            }
                            Ok(_) | Err(Error::HidppRejected { .. }) => {}
                            Err(error) => return Err(error),
                        }
                    }
                    Ok(())
                },
            );
            // Incomplete identity reads cannot authorize removal. Keep the
            // already observed slot list available for a later refresh.
            if inspection.is_err() {
                targets.clear();
            }
        }
        self.check()?;
        Ok((slots, targets))
    }

    pub(crate) fn journal_endpoint(&self) -> Result<(&Path, &Hid)> {
        self.check()?;
        let endpoint =
            self.device.hid_path.as_deref().ok_or_else(|| {
                Error::Unavailable("The selected receiver has no HID path".into())
            })?;
        Ok((endpoint, &self.observed))
    }

    pub(crate) fn remove(
        &self,
        target: &ModernRemovalTarget,
        software_id: u8,
        software_ids: &mut LightingSoftwareIds,
    ) -> Result<ModernRemovalResult> {
        let deadline = Instant::now() + Duration::from_secs(5);
        let connections = self.connections();
        let mut client = registry::open_lighting_verified(
            &self.sysfs,
            &connections,
            &self.device,
            deadline,
            software_id,
            software_ids,
            false,
        )?;
        let result = remove_once(&mut client, target, || self.check());
        if !client.is_healthy() {
            software_ids.retire(software_id);
        }
        let status = result?;
        drop(client);
        self.check()?;
        let observed =
            read_receiver_inventory_until(&self.sysfs, &connections, &self.device, deadline).ok();
        self.check()?;
        Ok(ModernRemovalResult { observed, status })
    }
}

fn same_summary(record: &PairedSlot, slot: &PairingSlot) -> bool {
    record.slot == slot.slot
        && record.wireless_pid == slot.wireless_pid
        && record.name == slot.name
        && record.device_type == slot.device_type
}

pub(super) fn remove_once<T: Transport>(
    client: &mut Hidpp<T>,
    target: &ModernRemovalTarget,
    check_connection: impl Fn() -> Result<()>,
) -> Result<String> {
    let feature = pairing_feature(client)?;
    if feature != target.feature
        || read_slot_with_feature(client, feature, target.slot)? != target.record
    {
        return Err(Error::Unavailable(
            "The selected pairing changed. Refresh pairings before removal.".into(),
        ));
    }
    check_connection()?;
    // The pinned native caller requires the requested slot back in the
    // acknowledgement. Send the removal exactly once.
    match client.request_echo(feature.index, 4, &[target.slot]) {
        Ok(_) => {}
        Err(error @ Error::HidppRejected { .. }) => return Err(error),
        Err(error) => {
            return Err(Error::Unavailable(format!(
                "Removal acknowledgement unavailable ({error}). Refresh pairings before retrying."
            )));
        }
    };
    check_connection()?;
    let status = match client.request(feature.index, 6, &[target.slot]) {
        Ok(reply) => match slot_bytes::<12>(&reply, target.slot) {
            Ok(record) if record == target.record.information => {
                "The previous slot record is still reported. Refresh before another attempt."
            }
            Ok(_) => {
                "The slot now reports a different record. Refresh to check the current device."
            }
            Err(_) => "The follow-up slot reply could not be verified.",
        },
        Err(Error::HidppRejected { .. }) => "The receiver rejected the follow-up slot read.",
        Err(_) => "The follow-up slot read could not be completed.",
    };
    check_connection()?;
    Ok(status.into())
}
