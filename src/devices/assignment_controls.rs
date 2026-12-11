//! Read the device's HID++ 0x1b04 control table without changing reporting.
use super::{
    Connections, Device,
    hidpp::{Hidpp, malformed},
    registry,
    transport::Transport,
};
use crate::error::{Error, Result};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    path::Path,
    time::{Duration, Instant},
};

const REPROGRAMMABLE_CONTROLS: u16 = 0x1b04;
const GET_COUNT: u8 = 0;
const GET_CONTROL_INFO: u8 = 1;
const GET_CONTROL_REPORTING: u8 = 2;

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Inventory {
    pub feature_version: u8,
    pub controls: Vec<Control>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Control {
    pub id: u16,
    pub default_task: u16,
    pub flags: u16,
    pub position: u8,
    pub group: Option<u8>,
    pub remap_group_mask: Option<u8>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Reporting {
    pub control_id: u16,
    pub flags: u16,
    /// The firmware reports zero when the control acts as itself.
    pub mapped_to: Option<u16>,
}

impl Reporting {
    pub fn temporarily_diverted(&self) -> bool {
        self.flags & 0x01 != 0
    }

    pub fn persistently_diverted(&self) -> bool {
        self.flags & 0x04 != 0
    }

    pub fn raw_movement_diverted(&self) -> bool {
        self.flags & 0x10 != 0
    }
}

impl Control {
    pub fn is_virtual(&self) -> bool {
        self.flags & 0x80 != 0
    }

    pub fn can_reprogram(&self) -> bool {
        self.flags & 0x10 != 0 && !self.is_virtual()
    }

    pub fn can_divert(&self) -> bool {
        self.flags & 0x20 != 0 && !self.is_virtual()
    }
}

pub fn supported_connection(device: &Device) -> bool {
    matches!(device.kind.as_str(), "MOUSE" | "KEYBOARD")
        && device
            .hidpp
            .as_ref()
            .is_some_and(|address| address.reports.long || address.reports.very_long)
}

pub(crate) fn read(
    sysfs: &Path,
    connections: &Connections,
    device: &Device,
) -> Result<Option<Inventory>> {
    read_current(sysfs, connections, device, Hidpp::assignment_controls)
}

pub(crate) fn read_reporting(
    sysfs: &Path,
    connections: &Connections,
    device: &Device,
    control_id: u16,
) -> Result<Reporting> {
    read_current(sysfs, connections, device, |client| {
        client.assignment_reporting(control_id)
    })
}

fn read_current<R>(
    sysfs: &Path,
    connections: &Connections,
    device: &Device,
    read: impl FnOnce(&mut Hidpp<super::transport::Hidraw>) -> Result<R>,
) -> Result<R> {
    let address = device
        .hidpp
        .as_ref()
        .filter(|_| supported_connection(device))
        .ok_or_else(|| Error::Unavailable("This connection has no HID++ button reader".into()))?;
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut client = registry::open_current_verified(sysfs, connections, device, deadline)?;
    let result = read(&mut client)?;
    registry::verify_identity(&mut client, address)?;
    if !connections.owns_hid(sysfs, device) {
        return Err(Error::Unavailable(
            "Device connection changed during the button read".into(),
        ));
    }
    Ok(result)
}

impl<T: Transport> Hidpp<T> {
    pub fn assignment_controls(&mut self) -> Result<Option<Inventory>> {
        let Some(feature) = self.feature(REPROGRAMMABLE_CONTROLS)? else {
            return Ok(None);
        };
        let count = self.request(feature.index, GET_COUNT, &[])?[0];
        let mut controls = Vec::with_capacity(usize::from(count));
        let mut ids = BTreeSet::new();
        for index in 0..count {
            let reply = self.request(feature.index, GET_CONTROL_INFO, &[index])?;
            let control = parse_row(feature.version, &reply)?;
            if !ids.insert(control.id) {
                return Err(malformed(
                    "HID++ button table contains a duplicate control ID",
                ));
            }
            controls.push(control);
        }
        if self.request(feature.index, GET_COUNT, &[])?[0] != count {
            return Err(Error::Unavailable(
                "The device's button table changed during the read. Try again.".into(),
            ));
        }
        Ok(Some(Inventory {
            feature_version: feature.version,
            controls,
        }))
    }

    pub fn assignment_reporting(&mut self, control_id: u16) -> Result<Reporting> {
        if control_id == 0 {
            return Err(malformed(
                "Choose a device control before reading its mapping",
            ));
        }
        let feature = self.feature(REPROGRAMMABLE_CONTROLS)?.ok_or_else(|| {
            Error::Unavailable("The device did not advertise a button table".into())
        })?;
        let reply = self.request(
            feature.index,
            GET_CONTROL_REPORTING,
            &control_id.to_be_bytes(),
        )?;
        parse_reporting(feature.version, control_id, &reply)
    }
}

fn parse_reporting(version: u8, control_id: u16, reply: &[u8]) -> Result<Reporting> {
    let &[id_hi, id_lo, flags, ..] = reply else {
        return Err(malformed("Incomplete HID++ button reporting response"));
    };
    if u16::from_be_bytes([id_hi, id_lo]) != control_id {
        return Err(malformed("The device returned a different control ID"));
    }
    let mapped_to = if version >= 1 {
        let Some(&[target_hi, target_lo]) = reply.get(3..5) else {
            return Err(malformed("Incomplete HID++ button remap target"));
        };
        let target = u16::from_be_bytes([target_hi, target_lo]);
        (target != 0 && target != control_id).then_some(target)
    } else {
        None
    };
    let extended = if version >= 2 {
        reply.get(5).copied().unwrap_or_default()
    } else {
        0
    };
    Ok(Reporting {
        control_id,
        flags: u16::from_le_bytes([flags, extended]),
        mapped_to,
    })
}

fn parse_row(version: u8, reply: &[u8]) -> Result<Control> {
    let &[id_hi, id_lo, task_hi, task_lo, flags, position, ..] = reply else {
        return Err(malformed("Incomplete HID++ button descriptor"));
    };
    let id = u16::from_be_bytes([id_hi, id_lo]);
    if id == 0 {
        return Err(malformed("HID++ button descriptor has a zero control ID"));
    }
    let (group, remap_group_mask) = if version >= 1 {
        let Some(&[group, mask]) = reply.get(6..8) else {
            return Err(malformed("Incomplete HID++ button remap groups"));
        };
        if group > 8 {
            return Err(malformed(
                "HID++ button descriptor has an invalid remap group",
            ));
        }
        (Some(group), Some(mask))
    } else {
        (None, None)
    };
    let mut flags = u16::from(flags);
    if version >= 2 {
        let extended = *reply
            .get(8)
            .ok_or_else(|| malformed("Incomplete extended HID++ button flags"))?;
        flags |= u16::from(extended) << 8;
    } else if version == 0 {
        // The high bit of the original flags byte was reserved in version 0.
        flags &= 0x7f;
    }
    Ok(Control {
        id,
        default_task: u16::from_be_bytes([task_hi, task_lo]),
        flags,
        position,
        group,
        remap_group_mask,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_incomplete_and_invalid_control_metadata() {
        let row = [0, 0x52, 0, 0x3a, 0x31, 1, 2, 1, 0];
        assert!(parse_row(0, &row[..5]).is_err());
        assert!(parse_row(1, &row[..7]).is_err());
        assert!(parse_row(2, &row[..8]).is_err());
        let mut bad = row;
        bad[6] = 9;
        assert!(parse_row(2, &bad).is_err());
        bad = row;
        bad[1] = 0;
        assert!(parse_row(2, &bad).is_err());
    }
}
