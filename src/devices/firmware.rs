//! Firmware versions reported by the selected live device.
pub mod updates;
use super::{
    Connections, Device, centurion::Centurion, hidpp::Hidpp, registry, transport::Transport,
};
use crate::error::{Error, Result};
use serde::{Deserialize, Serialize};
use std::{
    path::Path,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum Component {
    Device,
    Receiver,
    Headset,
    WheelBase,
    WheelMotor,
}

impl Component {
    pub fn label(self) -> &'static str {
        match self {
            Self::Device => "Device",
            Self::Receiver => "USB receiver",
            Self::Headset => "Headset",
            Self::WheelBase => "Wheel base",
            Self::WheelMotor => "Motor unit",
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Entity {
    pub name: String,
    pub kind: u8,
    pub version: String,
}

impl Entity {
    pub fn label(&self) -> &'static str {
        match self.kind {
            0 => "Application",
            1 => "Bootloader",
            2 => "Hardware revision",
            _ => "Firmware entity",
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Versions {
    pub component: Component,
    pub entities: Vec<Entity>,
    pub issue: Option<String>,
}

impl Versions {
    pub(super) fn read(
        component: Component,
        count: u8,
        mut read: impl FnMut(u8) -> Result<Option<Entity>>,
    ) -> Self {
        let mut versions = Self {
            component,
            entities: Vec::new(),
            issue: None,
        };
        for index in 0..count {
            match read(index) {
                Ok(Some(entity)) => versions.entities.push(entity),
                Ok(None) => break,
                Err(error) => {
                    versions.issue = Some(error.to_string());
                    break;
                }
            }
        }
        versions
    }
}

pub fn supported(device: &Device) -> bool {
    crate::camera::firmware_supported(device)
        || (device.hid_path.is_some()
            && (device.supports_centurion_read()
                || device.hidpp.as_ref().is_some_and(|address| {
                    address.reports.available()
                        && (address.parent_id.is_none() || address.identity.is_some())
                })))
}

pub(crate) fn camera_version([minor, major, low, high]: [u8; 4]) -> Versions {
    Versions {
        component: Component::Device,
        entities: vec![Entity {
            name: String::new(),
            kind: 0,
            version: format!("{major}.{minor}.{}", u16::from_le_bytes([low, high])),
        }],
        issue: None,
    }
}

pub(crate) fn read(
    sysfs: &Path,
    connections: &Connections,
    device: &Device,
) -> Result<Vec<Versions>> {
    if let Some(versions) = super::wheel::firmware_versions(sysfs, device, connections)? {
        return Ok(versions);
    }
    if !supported(device) {
        return Err(Error::Unavailable(
            "Installed firmware versions are unavailable for this connection.".into(),
        ));
    }
    let deadline = Instant::now() + Duration::from_secs(3);
    if device.supports_centurion_read() {
        Centurion::with_current(sysfs, connections, device, deadline, |client| {
            Ok(client.reported_versions())
        })
    } else {
        let address = device
            .hidpp
            .as_ref()
            .ok_or_else(|| Error::Unavailable("HID++ endpoint is missing".into()))?;
        let versions = {
            let mut client = registry::open_current_verified(sysfs, connections, device, deadline)?;
            hidpp_versions(&mut client)?
        };
        if address.parent_id.is_some() {
            registry::open_current_verified(sysfs, connections, device, deadline)?;
        }
        Ok(vec![versions])
    }
}

fn hidpp_versions<T: Transport>(client: &mut Hidpp<T>) -> Result<Versions> {
    let feature = client.feature(0x0003)?.ok_or_else(|| {
        Error::Unavailable("The device did not advertise firmware version reporting".into())
    })?;
    let count = *client
        .request(feature.index, 0, &[])?
        .first()
        .ok_or_else(|| Error::Protocol("Missing HID++ firmware entity count".into()))?;
    if count > 16 {
        return Err(Error::Protocol(
            "Invalid HID++ firmware entity count".into(),
        ));
    }
    Ok(Versions::read(Component::Device, count, |index| {
        let data = client.request(feature.index, 1, &[index])?;
        parse_hidpp(&data).map(Some)
    }))
}

fn parse_hidpp(data: &[u8]) -> Result<Entity> {
    let kind = *data
        .first()
        .ok_or_else(|| Error::Protocol("Empty firmware entity".into()))?
        & 0x0f;
    let (name, version) = match kind {
        0 | 1 => {
            let [_, a, b, c, major, minor, high, low, ..] = data else {
                return Err(Error::Protocol("Incomplete HID++ firmware version".into()));
            };
            let name = parse_name(&[*a, *b, *c])?;
            let mut version = format!("{major:02X}.{minor:02X}");
            if *high != 0 || *low != 0 {
                version.push_str(&format!(".B{high:02X}{low:02X}"));
            }
            (name, version)
        }
        2 => {
            let revision = data
                .get(1)
                .ok_or_else(|| Error::Protocol("Incomplete HID++ hardware revision".into()))?;
            (String::new(), revision.to_string())
        }
        _ => (String::new(), String::new()),
    };
    Ok(Entity {
        name,
        kind,
        version,
    })
}

pub(super) fn parse_centurion(data: &[u8]) -> Result<Entity> {
    if data.len() < 5 || data.len() < 5 + usize::from(data[4]) {
        return Err(Error::Protocol(
            "Incomplete Centurion firmware version".into(),
        ));
    }
    Ok(Entity {
        name: parse_name(&data[5..5 + usize::from(data[4])])?,
        kind: data[0],
        version: format!("{}.{:02}", data[2], data[3]),
    })
}

fn parse_name(bytes: &[u8]) -> Result<String> {
    let name = std::str::from_utf8(bytes)
        .map_err(|_| Error::Protocol("Invalid firmware name encoding".into()))?
        .trim_end_matches('\0');
    if !name.bytes().all(|b| b.is_ascii_graphic() || b == b' ') {
        return Err(Error::Protocol(
            "Invalid characters in firmware name".into(),
        ));
    }
    Ok(name.trim().into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn camera_application_version_uses_minor_major_and_little_endian_build_number() {
        for (payload, reported) in [
            ([7, 2, 0x5d, 0x02], "2.7.605"),
            ([1, 1, 0x8a, 0x01], "1.1.394"),
        ] {
            let version = camera_version(payload);
            assert_eq!(version.component, Component::Device);
            assert_eq!(version.entities[0].label(), "Application");
            assert_eq!(version.entities[0].version, reported);
        }
    }

    #[test]
    fn firmware_versions_preserve_protocol_specific_version_formats() {
        let hidpp = parse_hidpp(&[0x80, b'R', b'Q', b'M', 0x34, 0x01, 0x00, 0x19]).unwrap();
        assert_eq!(
            (hidpp.name.as_str(), hidpp.version.as_str()),
            ("RQM", "34.01.B0019")
        );
        let revision = parse_hidpp(&[2, 4]).unwrap();
        assert_eq!(
            (revision.label(), revision.version.as_str()),
            ("Hardware revision", "4")
        );
        // Direct, physical PRO X 2 USB receiver reply, with the three-byte frame header removed.
        let receiver = parse_centurion(&[1, 2, 0, 2, 0]).unwrap();
        assert_eq!(
            (receiver.label(), receiver.version.as_str()),
            ("Bootloader", "0.02")
        );
        let headset = parse_centurion(&[0, 0, 3, 32, 4, b'H', b'S', b'1', 0]).unwrap();
        assert_eq!(
            (headset.name.as_str(), headset.version.as_str()),
            ("HS1", "3.32")
        );
    }

    #[test]
    fn truncated_or_invalid_entities_are_never_reported_as_versions() {
        for data in [&[][..], &[0, 1], &[2]] {
            assert!(parse_hidpp(data).is_err());
        }
        for data in [&[][..], &[1, 2, 0, 2, 3, b'X'], &[1, 2, 0, 2, 1, b'\n']] {
            assert!(parse_centurion(data).is_err());
        }
    }

    #[test]
    fn partial_read_preserves_entities_and_reports_the_error() {
        let mut requested = Vec::new();
        let versions = Versions::read(Component::Receiver, 8, |index| {
            requested.push(index);
            if index == 0 {
                parse_centurion(&[1, 2, 0, 2, 0]).map(Some)
            } else {
                Err(Error::Timeout)
            }
        });
        assert_eq!(requested, [0, 1]);
        assert_eq!(versions.entities.len(), 1);
        assert!(versions.issue.is_some());
    }
}
