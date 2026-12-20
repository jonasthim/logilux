//! Driver-supported racing accessory detection and mode-specific adjustment.

use super::{BoundWheel, Error, File, Result, WheelProfile, attribute, io, stale_wheel};
use serde::{Deserialize, Serialize};
use std::{io::Read, path::Path, time::Instant};

const INVENTORY: &str = "wheel_accessory";
const MODE: &str = "wheel_accessory_mode";
const ANALOG_CURVE: &str = "wheel_handbrake_curve";

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum AccessoryMode {
    Shifter,
    AnalogHandbrake,
    DigitalHandbrake,
    Unknown,
}

impl AccessoryMode {
    fn parse(value: &str) -> Option<Self> {
        match value {
            "shifter" => Some(Self::Shifter),
            "analog-handbrake" => Some(Self::AnalogHandbrake),
            "digital-handbrake" => Some(Self::DigitalHandbrake),
            value if value.starts_with("unknown (") && value.ends_with(')') => Some(Self::Unknown),
            _ => None,
        }
    }

    fn attribute(self) -> Option<&'static str> {
        match self {
            Self::Shifter => Some("wheel_shift_actuation"),
            Self::AnalogHandbrake => Some("wheel_handbrake_sensitivity"),
            Self::DigitalHandbrake => Some("wheel_handbrake_actuation"),
            Self::Unknown => None,
        }
    }

    pub(crate) fn minimum(self) -> u8 {
        if self == Self::AnalogHandbrake { 0 } else { 1 }
    }

    #[cfg(feature = "desktop")]
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Shifter => "Sequential shifter",
            Self::AnalogHandbrake => "Analog handbrake",
            Self::DigitalHandbrake => "Digital handbrake",
            Self::Unknown => "Unknown accessory mode",
        }
    }

    #[cfg(feature = "desktop")]
    pub(crate) fn setting_label(self) -> &'static str {
        match self {
            Self::Shifter => "Shift actuation",
            Self::DigitalHandbrake => "Handbrake actuation",
            Self::AnalogHandbrake => "Handbrake sensitivity",
            Self::Unknown => "Accessory setting",
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ModeReading {
    pub mode: AccessoryMode,
    pub connection: [u64; 6],
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct HandbrakeCurve {
    pub connection: [u64; 6],
    pub loaded_points: u16,
    pub maximum_points: u16,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct AccessoryControl {
    pub value: u8,
    pub connection: Option<[u64; 6]>,
    pub curve: Option<HandbrakeCurve>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct AccessoryState {
    pub connection: [u64; 6],
    pub connected: Option<String>,
    pub mode: Option<ModeReading>,
    pub desktop: bool,
    pub control: Option<AccessoryControl>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct AccessoryChange {
    pub expected: AccessoryState,
    pub value: u8,
}

impl AccessoryChange {
    pub(crate) fn matches_after(&self, actual: &AccessoryState) -> bool {
        let mut expected = self.expected.clone();
        let Some(control) = expected.control.as_mut() else {
            return false;
        };
        control.value = self.value;
        if let Some(curve) = control.curve.as_mut() {
            curve.loaded_points = if self.value == 50 { 0 } else { 64 };
        }
        &expected == actual
    }
}

impl BoundWheel<'_> {
    pub(super) fn accessory_access(&self) -> Option<[u64; 6]> {
        if !self.driver.requires_desktop {
            return None;
        }
        // Inventory polling never reads this attribute: reading it may queue
        // the driver's accessory presence rescan.
        let reader = attribute(&self.observed.path().join(INVENTORY), false).ok()?;
        self.connection(&reader)
    }
}

fn bounded_text(file: &File, max: usize) -> io::Result<String> {
    let mut value = String::new();
    file.take((max + 1) as u64).read_to_string(&mut value)?;
    if value.len() > max {
        return Err(io::Error::other("Oversized accessory reading"));
    }
    Ok(value.trim().to_owned())
}

fn optional_attribute(path: &Path) -> Result<Option<File>> {
    match attribute(path, false) {
        Ok(reader) => Ok(Some(reader)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.into()),
    }
}

fn optional_text(reader: &File, max: usize) -> Result<Option<String>> {
    match bounded_text(reader, max) {
        Ok(value) => Ok(Some(value)),
        Err(error) if error.raw_os_error() == Some(libc::EOPNOTSUPP) => Ok(None),
        Err(error) => Err(error.into()),
    }
}

fn read_mode(wheel: &BoundWheel<'_>) -> Result<Option<ModeReading>> {
    let Some(reader) = optional_attribute(&wheel.observed.path().join(MODE))? else {
        return Ok(None);
    };
    let Some(value) = optional_text(&reader, 32)? else {
        return Ok(None);
    };
    let mode = AccessoryMode::parse(&value).ok_or_else(|| {
        Error::Unavailable("The driver did not report a valid accessory mode.".into())
    })?;
    Ok(Some(ModeReading {
        mode,
        connection: wheel.connection(&reader).ok_or_else(stale_wheel)?,
    }))
}

fn read_control(
    wheel: &BoundWheel<'_>,
    mode: AccessoryMode,
    desktop: bool,
) -> Result<Option<AccessoryControl>> {
    let Some(name) = mode.attribute() else {
        return Ok(None);
    };
    let path = wheel.observed.path().join(name);
    let Some(reader) = optional_attribute(&path)? else {
        return Ok(None);
    };
    let Some(value) = optional_text(&reader, 16)? else {
        return Ok(None);
    };
    let value = value
        .parse::<u8>()
        .ok()
        .filter(|value| (mode.minimum()..=100).contains(value))
        .ok_or_else(|| {
            Error::Unavailable("The driver did not report a valid accessory setting.".into())
        })?;
    let curve = if mode == AccessoryMode::AnalogHandbrake {
        let Some(reader) = optional_attribute(&wheel.observed.path().join(ANALOG_CURVE))? else {
            return Ok(None);
        };
        let Some(value) = optional_text(&reader, 96)? else {
            return Ok(None);
        };
        let (loaded_points, maximum_points) =
            super::pedal_curve::points(&value).ok_or_else(|| {
                Error::Unavailable("The driver did not report valid handbrake curve points.".into())
            })?;
        Some(HandbrakeCurve {
            connection: wheel.connection(&reader).ok_or_else(stale_wheel)?,
            loaded_points,
            maximum_points,
        })
    } else {
        None
    };
    let connection = (desktop && curve.is_none_or(|curve| curve.maximum_points >= 64))
        .then(|| wheel.writable_connection(&path, &reader))
        .flatten();
    Ok(Some(AccessoryControl {
        value,
        connection,
        curve,
    }))
}

fn read_state(
    wheel: &BoundWheel<'_>,
    profile: Option<WheelProfile>,
    connection: [u64; 6],
    deadline: Instant,
) -> Result<AccessoryState> {
    let current = || {
        wheel.current()
            && wheel.profile() == profile
            && wheel.accessory_access() == Some(connection)
            && Instant::now() < deadline
    };
    let reader = attribute(&wheel.observed.path().join(INVENTORY), false)?;
    if wheel.connection(&reader) != Some(connection) || !current() {
        return Err(stale_wheel());
    }
    let name = bounded_text(&reader, 128)?;
    if name.is_empty() || name.chars().any(char::is_control) {
        return Err(Error::Unavailable(
            "The driver did not report valid accessory inventory.".into(),
        ));
    }
    let connected = (name != "none").then_some(name);
    let mode = if connected.is_some() && current() {
        read_mode(wheel)?
    } else {
        None
    };
    let desktop = wheel.desktop_allowed(profile);
    let control = if let Some(mode) = mode.filter(|_| current()) {
        read_control(wheel, mode.mode, desktop)?
    } else {
        None
    };
    // The physical switch can move at any time. Confirm that the live mode
    // surrounding the setting read agrees before exposing a write proof.
    if !current() || (mode.is_some() && read_mode(wheel)? != mode) || !current() {
        return Err(stale_wheel());
    }
    Ok(AccessoryState {
        connection,
        connected,
        mode,
        desktop,
        control,
    })
}

pub(super) fn accessory(
    sysfs: &Path,
    device_id: &str,
    connection: [u64; 6],
    change: Option<AccessoryChange>,
    deadline: Instant,
) -> Result<AccessoryState> {
    accessory_with_write(
        sysfs,
        device_id,
        connection,
        change,
        deadline,
        std::io::Write::write,
    )
}

fn accessory_with_write(
    sysfs: &Path,
    device_id: &str,
    connection: [u64; 6],
    change: Option<AccessoryChange>,
    deadline: Instant,
    write: impl FnOnce(&mut File, &[u8]) -> io::Result<usize>,
) -> Result<AccessoryState> {
    let (devices, connections) = crate::devices::discover_with_connections(sysfs);
    let device = devices
        .iter()
        .find(|device| device.id == device_id)
        .ok_or_else(stale_wheel)?;
    let mut candidates = super::observations(sysfs, device, &connections);
    let (wheel, settings) = candidates.next().ok_or_else(stale_wheel)?;
    if candidates.next().is_some() || settings.accessory_access != Some(connection) {
        return Err(stale_wheel());
    }
    let profile = settings.profile;
    let before = read_state(&wheel, profile, connection, deadline)?;
    let Some(change) = change else {
        return Ok(before);
    };
    if change.expected != before || !before.desktop {
        return Err(stale_wheel());
    }
    let mode = before.mode.ok_or_else(stale_wheel)?;
    if !(mode.mode.minimum()..=100).contains(&change.value) {
        return Err(Error::Protocol(
            "The accessory setting is outside the driver range.".into(),
        ));
    }
    let control = before.control.ok_or_else(stale_wheel)?;
    let proof = control.connection.ok_or_else(stale_wheel)?;
    let path = wheel
        .observed
        .path()
        .join(mode.mode.attribute().ok_or_else(stale_wheel)?);
    let mut writer = attribute(&path, true)?;
    let current = || {
        wheel.current()
            && wheel.profile() == profile
            && wheel.desktop_allowed(profile)
            && wheel.accessory_access() == Some(connection)
            && attribute(&path, false)
                .ok()
                .and_then(|file| wheel.connection(&file))
                == Some(proof)
            && control.curve.is_none_or(|curve| {
                attribute(&wheel.observed.path().join(ANALOG_CURVE), false)
                    .ok()
                    .and_then(|file| wheel.connection(&file))
                    == Some(curve.connection)
            })
            && Instant::now() < deadline
    };
    if wheel.connection(&writer) != Some(proof)
        || !current()
        || read_mode(&wheel)? != Some(mode)
        || !current()
    {
        return Err(stale_wheel());
    }
    // The shifter driver writes both direction bands but reads only one;
    // an equal displayed value is no reason to skip a requested reapply.
    let value = format!("{}\n", change.value);
    let uncertain = || {
        Error::Unavailable(
            "The accessory setting may have changed. Refresh accessory settings before retrying."
                .into(),
        )
    };
    if write(&mut writer, value.as_bytes()).map_err(|_| uncertain())? != value.len() {
        return Err(uncertain());
    }
    let after = read_state(&wheel, profile, connection, deadline).map_err(|_| uncertain())?;
    if !change.matches_after(&after) {
        return Err(uncertain());
    }
    Ok(after)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::devices::wheel::tests::interface;
    use std::{fs, io::Write, time::Duration};

    const BUILTIN: &str = "0/64 points loaded (0 = built-in curve)\n";
    const CUSTOM: &str = "64/64 points loaded (0 = built-in curve)\n";

    #[test]
    fn accessory_mode_controls_are_live_and_exactly_scoped() {
        let root = tempfile::tempdir().unwrap();
        let sysfs = root.path();
        let native = interface(sysfs, "hidraw1", "1-1", "C276", "logitech-dd");
        fs::write(
            native.parent().unwrap().join("product"),
            "RS50 Base for PlayStation/PC",
        )
        .unwrap();
        for (file, value) in [
            ("wheel_range", "540\n"),
            ("wheel_mode", "desktop\n"),
            ("wheel_profile", "0\n"),
            (INVENTORY, "RS Shifter & Handbrake, RS H-Shifter\n"),
            (MODE, "shifter\n"),
            ("wheel_shift_actuation", "40\n"),
            ("wheel_handbrake_actuation", "45\n"),
            ("wheel_handbrake_sensitivity", "50\n"),
            (ANALOG_CURVE, BUILTIN),
        ] {
            fs::write(native.join(file), value).unwrap();
        }
        let (devices, connections) = crate::devices::discover_with_connections(sysfs);
        let id = &devices[0].id;
        let settings = crate::devices::wheel::readbacks(sysfs, &devices, &connections)[id];
        let connection = settings.accessory_access.unwrap();
        let deadline = || Instant::now() + Duration::from_secs(2);
        let read = || accessory(sysfs, id, connection, None, deadline()).unwrap();
        let shift = read();
        assert_eq!(
            shift.connected.as_deref(),
            Some("RS Shifter & Handbrake, RS H-Shifter")
        );
        assert_eq!(shift.mode.unwrap().mode, AccessoryMode::Shifter);
        assert_eq!(shift.control.unwrap().value, 40);
        let invalid = AccessoryChange {
            expected: shift.clone(),
            value: 0,
        };
        assert!(
            accessory_with_write(
                sysfs,
                id,
                connection,
                Some(invalid),
                deadline(),
                |_, _| panic!("invalid shift value")
            )
            .is_err()
        );
        let change = AccessoryChange {
            expected: shift,
            value: 55,
        };
        let after = accessory_with_write(
            sysfs,
            id,
            connection,
            Some(change.clone()),
            deadline(),
            |file, bytes| {
                assert_eq!(bytes, b"55\n");
                file.write(bytes)
            },
        )
        .unwrap();
        assert!(change.matches_after(&after));
        let same = AccessoryChange {
            expected: after.clone(),
            value: 55,
        };
        let confirmed = accessory_with_write(
            sysfs,
            id,
            connection,
            Some(same.clone()),
            deadline(),
            |file, bytes| {
                // Even the same reported band must reapply both through the driver.
                assert_eq!(bytes, b"55\n");
                file.write(bytes)
            },
        )
        .unwrap();
        assert!(same.matches_after(&confirmed));
        fs::write(native.join(MODE), "digital-handbrake\n").unwrap();
        assert!(
            accessory_with_write(
                sysfs,
                id,
                connection,
                Some(same),
                deadline(),
                |_, _| panic!("stale physical mode")
            )
            .is_err()
        );
        let digital = read();
        assert_eq!(digital.mode.unwrap().mode, AccessoryMode::DigitalHandbrake);
        assert_eq!(digital.control.unwrap().value, 45);
        let change = AccessoryChange {
            expected: digital,
            value: 75,
        };
        let after = accessory_with_write(
            sysfs,
            id,
            connection,
            Some(change.clone()),
            deadline(),
            |file, bytes| {
                assert_eq!(bytes, b"75\n");
                file.write(bytes)
            },
        )
        .unwrap();
        assert!(change.matches_after(&after));
        assert_eq!(
            fs::read_to_string(native.join("wheel_shift_actuation")).unwrap(),
            "55\n"
        );
        let change = AccessoryChange {
            expected: after,
            value: 85,
        };
        let uncertain = accessory_with_write(
            sysfs,
            id,
            connection,
            Some(change),
            deadline(),
            |file, bytes| {
                let written = file.write(bytes)?;
                fs::write(native.join(MODE), "analog-handbrake\n")?;
                Ok(written)
            },
        );
        assert!(
            uncertain
                .unwrap_err()
                .to_string()
                .contains("may have changed")
        );
        let analog = read();
        assert_eq!(analog.mode.unwrap().mode, AccessoryMode::AnalogHandbrake);
        assert_eq!(analog.control.unwrap().curve.unwrap().loaded_points, 0);
        let change = AccessoryChange {
            expected: analog,
            value: 70,
        };
        let updated = accessory_with_write(
            sysfs,
            id,
            connection,
            Some(change.clone()),
            deadline(),
            |file, bytes| {
                assert_eq!(bytes, b"70\n");
                let written = file.write(bytes)?;
                fs::write(native.join(ANALOG_CURVE), CUSTOM)?;
                Ok(written)
            },
        )
        .unwrap();
        assert!(change.matches_after(&updated));
        let reset = AccessoryChange {
            expected: updated,
            value: 50,
        };
        assert!(
            accessory_with_write(
                sysfs,
                id,
                connection,
                Some(reset),
                deadline(),
                |file, bytes| file.write(bytes)
            )
            .unwrap_err()
            .to_string()
            .contains("may have changed")
        );
        let reset = AccessoryChange {
            expected: read(),
            value: 50,
        };
        assert!(
            accessory_with_write(
                sysfs,
                id,
                connection,
                Some(reset.clone()),
                deadline(),
                |file, bytes| {
                    let written = file.write(bytes)?;
                    fs::write(native.join(ANALOG_CURVE), BUILTIN)?;
                    Ok(written)
                }
            )
            .is_ok_and(|after| reset.matches_after(&after))
        );
        let stale = AccessoryChange {
            expected: read(),
            value: 65,
        };
        fs::rename(native.join(MODE), native.join("old-accessory-mode")).unwrap();
        fs::write(native.join(MODE), "analog-handbrake\n").unwrap();
        assert!(
            accessory_with_write(
                sysfs,
                id,
                connection,
                Some(stale),
                deadline(),
                |_, _| panic!("replaced mode attribute")
            )
            .is_err()
        );
        fs::write(native.join("wheel_profile"), "3\n").unwrap();
        fs::write(native.join("wheel_mode"), "onboard\n").unwrap();
        let onboard = read();
        assert!(!onboard.desktop && onboard.control.unwrap().connection.is_none());
        assert!(
            accessory_with_write(
                sysfs,
                id,
                connection,
                Some(AccessoryChange {
                    expected: onboard,
                    value: 60
                }),
                deadline(),
                |_, _| panic!("onboard write")
            )
            .is_err()
        );
        fs::write(native.join(MODE), "unknown (9)\n").unwrap();
        assert!(read().control.is_none());
        fs::write(native.join(INVENTORY), "none\n").unwrap();
        let absent = read();
        assert!(absent.connected.is_none() && absent.mode.is_none() && absent.control.is_none());
    }
}
