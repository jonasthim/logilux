//! Driver-supported pedal response shaping. The driver stores one curve per axis.

use super::{
    BoundWheel, Error, File, Result, WheelProfile, attribute, decimal, io, stale_wheel, text_value,
};
use serde::{Deserialize, Serialize};
use std::{io::Read, path::Path, time::Instant};

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PedalAxis {
    Throttle,
    Brake,
    Clutch,
}

impl PedalAxis {
    pub const ALL: [Self; 3] = [Self::Throttle, Self::Brake, Self::Clutch];

    pub fn index(self) -> usize {
        match self {
            Self::Throttle => 0,
            Self::Brake => 1,
            Self::Clutch => 2,
        }
    }

    fn stem(self) -> &'static str {
        match self {
            Self::Throttle => "throttle",
            Self::Brake => "brake",
            Self::Clutch => "clutch",
        }
    }

    fn attribute(self, suffix: &str) -> String {
        format!("wheel_{}_{suffix}", self.stem())
    }

    #[cfg(feature = "desktop")]
    pub fn label(self) -> &'static str {
        match self {
            Self::Throttle => "Accelerator",
            Self::Brake => "Brake",
            Self::Clutch => "Clutch",
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Sensitivity {
    pub value: u8,
    pub connection: Option<[u64; 6]>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Deadzone {
    pub lower: u8,
    pub upper: u8,
    pub connection: Option<[u64; 6]>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct PedalCurve {
    pub connection: [u64; 6],
    pub loaded_points: u16,
    pub maximum_points: u16,
    pub sensitivity: Option<Sensitivity>,
    pub deadzone: Option<Deadzone>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum PedalCurveEdit {
    Sensitivity(u8),
    Deadzone { lower: u8, upper: u8 },
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct PedalCurveChange {
    pub expected: PedalCurve,
    pub edit: PedalCurveEdit,
}

impl PedalCurveChange {
    pub(crate) fn matches_after(self, actual: PedalCurve) -> bool {
        let mut expected = self.expected;
        let builtin = match self.edit {
            PedalCurveEdit::Sensitivity(value) => {
                let Some(control) = expected.sensitivity.as_mut() else {
                    return false;
                };
                control.value = value;
                value == 50
            }
            PedalCurveEdit::Deadzone { lower, upper } => {
                let Some(control) = expected.deadzone.as_mut() else {
                    return false;
                };
                control.lower = lower;
                control.upper = upper;
                lower == 0 && upper == 0
            }
        };
        expected.loaded_points = if builtin { 0 } else { 64 };
        actual == expected
    }
}

impl BoundWheel<'_> {
    pub(super) fn pedal_curve_access(
        &self,
        profile: Option<WheelProfile>,
    ) -> [Option<[u64; 6]>; 3] {
        if !self.driver.requires_desktop || !self.desktop_allowed(profile) {
            return [None; 3];
        }
        // Opening the cached attribute identity does not issue the driver's
        // live axis-info HID++ read from inventory or input polling.
        PedalAxis::ALL.map(|axis| {
            let reader =
                attribute(&self.observed.path().join(axis.attribute("curve")), false).ok()?;
            self.connection(&reader)
        })
    }
}

pub(super) fn points(value: &str) -> Option<(u16, u16)> {
    let (loaded, maximum) = value
        .trim()
        .strip_suffix(" points loaded (0 = built-in curve)")?
        .split_once('/')?;
    let loaded: u16 = loaded.parse().ok()?;
    let maximum: u16 = maximum.parse().ok()?;
    (maximum > 0 && loaded <= maximum).then_some((loaded, maximum))
}

fn deadzone(value: &str) -> Option<(u8, u8)> {
    let mut fields = value.split_ascii_whitespace();
    let lower: u8 = fields.next()?.parse().ok()?;
    let upper: u8 = fields.next()?.parse().ok()?;
    (u16::from(lower) + u16::from(upper) < 100 && fields.next().is_none()).then_some((lower, upper))
}

fn read_curve(
    wheel: &BoundWheel<'_>,
    profile: Option<WheelProfile>,
    axis: PedalAxis,
    connection: [u64; 6],
    deadline: Instant,
) -> Result<Option<PedalCurve>> {
    let root = wheel.observed.path();
    let current = || {
        wheel.current()
            && wheel.profile() == profile
            && wheel.pedal_curve_access(profile)[axis.index()] == Some(connection)
            && Instant::now() < deadline
    };
    let reader = attribute(&root.join(axis.attribute("curve")), false)?;
    if wheel.connection(&reader) != Some(connection) || !current() {
        return Err(stale_wheel());
    }
    let mut text = String::new();
    match reader.take(97).read_to_string(&mut text) {
        Ok(_) => {}
        Err(error) if error.raw_os_error() == Some(libc::EOPNOTSUPP) && current() => {
            return Ok(None);
        }
        Err(error) => return Err(error.into()),
    }
    let (loaded_points, maximum_points) =
        points(&text).filter(|_| text.len() <= 96).ok_or_else(|| {
            Error::Unavailable("The driver did not report valid pedal curve points.".into())
        })?;
    let sensitivity = (|| {
        let path = root.join(axis.attribute("sensitivity"));
        let reader = attribute(&path, false).ok()?;
        let value = decimal(&reader).filter(|value| *value <= 100)? as u8;
        Some(Sensitivity {
            value,
            connection: (maximum_points >= 64)
                .then(|| wheel.writable_connection(&path, &reader))
                .flatten(),
        })
    })();
    let deadzone = (|| {
        let path = root.join(axis.attribute("deadzone"));
        let reader = attribute(&path, false).ok()?;
        let (lower, upper) = deadzone(&text_value(&reader)?)?;
        Some(Deadzone {
            lower,
            upper,
            connection: (maximum_points >= 64)
                .then(|| wheel.writable_connection(&path, &reader))
                .flatten(),
        })
    })();
    if !current() {
        return Err(stale_wheel());
    }
    Ok(Some(PedalCurve {
        connection,
        loaded_points,
        maximum_points,
        sensitivity,
        deadzone,
    }))
}

pub(super) fn pedal_curve(
    sysfs: &Path,
    device_id: &str,
    axis: PedalAxis,
    connection: [u64; 6],
    change: Option<PedalCurveChange>,
    deadline: Instant,
) -> Result<Option<PedalCurve>> {
    pedal_curve_with_write(
        sysfs,
        device_id,
        axis,
        connection,
        change,
        deadline,
        std::io::Write::write,
    )
}

fn pedal_curve_with_write(
    sysfs: &Path,
    device_id: &str,
    axis: PedalAxis,
    connection: [u64; 6],
    change: Option<PedalCurveChange>,
    deadline: Instant,
    write: impl FnOnce(&mut File, &[u8]) -> io::Result<usize>,
) -> Result<Option<PedalCurve>> {
    let (devices, connections) = crate::devices::discover_with_connections(sysfs);
    let device = devices
        .iter()
        .find(|device| device.id == device_id)
        .ok_or_else(stale_wheel)?;
    let mut candidates = super::observations(sysfs, device, &connections);
    let (wheel, settings) = candidates.next().ok_or_else(stale_wheel)?;
    if candidates.next().is_some() || settings.pedal_curve_access[axis.index()] != Some(connection)
    {
        return Err(stale_wheel());
    }
    let profile = settings.profile;
    let before = read_curve(&wheel, profile, axis, connection, deadline)?;
    let Some(change) = change else {
        return Ok(before);
    };
    if before != Some(change.expected)
        || change.expected.maximum_points < 64
        || change.expected.connection != connection
    {
        return Err(stale_wheel());
    }
    let (suffix, proof, value) = match change.edit {
        PedalCurveEdit::Sensitivity(value) => {
            if value > 100 {
                return Err(Error::Protocol(
                    "Choose pedal sensitivity from 0 to 100.".into(),
                ));
            }
            (
                "sensitivity",
                change
                    .expected
                    .sensitivity
                    .and_then(|control| control.connection),
                format!("{value}\n"),
            )
        }
        PedalCurveEdit::Deadzone { lower, upper } => {
            if u16::from(lower) + u16::from(upper) >= 100 {
                return Err(Error::Protocol(
                    "Combined pedal deadzones must be below 100%.".into(),
                ));
            }
            (
                "deadzone",
                change
                    .expected
                    .deadzone
                    .and_then(|control| control.connection),
                format!("{lower} {upper}\n"),
            )
        }
    };
    let proof = proof.ok_or_else(stale_wheel)?;
    let path = wheel.observed.path().join(axis.attribute(suffix));
    let mut writer = attribute(&path, true)?;
    if wheel.connection(&writer) != Some(proof)
        || wheel.connection(&attribute(&path, false)?) != Some(proof)
        || wheel.profile() != profile
        || !wheel.current()
        || wheel.pedal_curve_access(profile)[axis.index()] != Some(connection)
        || Instant::now() >= deadline
    {
        return Err(stale_wheel());
    }
    // Each generator replaces the one curve on the axis. The other slider's
    // driver cache is not invalidated, so equal cached values never skip Apply.
    let uncertain = || {
        Error::Unavailable(
            "The pedal curve may have changed. Refresh pedal response before retrying.".into(),
        )
    };
    if write(&mut writer, value.as_bytes()).map_err(|_| uncertain())? != value.len() {
        return Err(uncertain());
    }
    let after = read_curve(&wheel, profile, axis, connection, deadline)
        .map_err(|_| uncertain())?
        .ok_or_else(uncertain)?;
    if !change.matches_after(after) {
        return Err(uncertain());
    }
    Ok(Some(after))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::devices::wheel::tests::interface;
    use std::{fs, io::Write, time::Duration};

    const BUILTIN: &str = "0/64 points loaded (0 = built-in curve)\n";
    const CUSTOM: &str = "64/64 points loaded (0 = built-in curve)\n";

    #[test]
    fn pedal_curve_readings_reject_invalid_bounds() {
        assert_eq!(points(BUILTIN), Some((0, 64)));
        assert_eq!(points(CUSTOM), Some((64, 64)));
        assert_eq!(
            points("64/128 points loaded (0 = built-in curve)"),
            Some((64, 128))
        );
        assert!(points("65/64 points loaded (0 = built-in curve)").is_none());
        assert!(points("64/0 points loaded (0 = built-in curve)").is_none());
        assert_eq!(deadzone("5 10"), Some((5, 10)));
        assert!(deadzone("70 30").is_none());
        assert!(deadzone("5 10 3").is_none());
    }

    #[test]
    fn pedal_generators_replace_one_curve_and_confirm_live_count() {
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
            ("wheel_throttle_curve", BUILTIN),
            ("wheel_throttle_sensitivity", "50\n"),
            ("wheel_throttle_deadzone", "0 0\n"),
            ("wheel_brake_curve", CUSTOM),
            ("wheel_brake_sensitivity", "70\n"),
            ("wheel_brake_deadzone", "0 0\n"),
        ] {
            fs::write(native.join(file), value).unwrap();
        }
        let (devices, connections) = crate::devices::discover_with_connections(sysfs);
        let id = &devices[0].id;
        let settings = crate::devices::wheel::readbacks(sysfs, &devices, &connections)[id];
        let access = settings.pedal_curve_access;
        let connection = access[0].unwrap();
        assert!(access[1].is_some() && access[2].is_none());
        let deadline = || Instant::now() + Duration::from_secs(2);
        let read = || {
            pedal_curve(sysfs, id, PedalAxis::Throttle, connection, None, deadline())
                .unwrap()
                .unwrap()
        };
        let initial = read();
        assert_eq!(initial.loaded_points, 0);
        let change = PedalCurveChange {
            expected: initial,
            edit: PedalCurveEdit::Sensitivity(65),
        };
        let write_change = |change, value: &[u8]| {
            pedal_curve_with_write(
                sysfs,
                id,
                PedalAxis::Throttle,
                connection,
                Some(change),
                deadline(),
                |file, bytes| {
                    assert_eq!(bytes, value);
                    let written = file.write(bytes)?;
                    fs::write(native.join("wheel_throttle_curve"), CUSTOM)?;
                    Ok(written)
                },
            )
            .unwrap()
            .unwrap()
        };
        let sensitivity = write_change(change, b"65\n");
        assert!(change.matches_after(sensitivity));
        let change = PedalCurveChange {
            expected: sensitivity,
            edit: PedalCurveEdit::Deadzone {
                lower: 5,
                upper: 10,
            },
        };
        let deadzone = write_change(change, b"5 10\n");
        assert!(change.matches_after(deadzone));
        assert_eq!(deadzone.sensitivity.unwrap().value, 65);
        let change = PedalCurveChange {
            expected: deadzone,
            edit: PedalCurveEdit::Sensitivity(65),
        };
        let same_cached = write_change(change, b"65\n");
        // Both generators share one live curve. A matching stale slider cache
        // must never skip the write needed to replace the deadzone curve.
        assert!(change.matches_after(same_cached));
        let invalid = PedalCurveChange {
            expected: same_cached,
            edit: PedalCurveEdit::Deadzone {
                lower: 60,
                upper: 40,
            },
        };
        assert!(
            pedal_curve_with_write(
                sysfs,
                id,
                PedalAxis::Throttle,
                connection,
                Some(invalid),
                deadline(),
                |_, _| panic!("invalid deadzone must not write")
            )
            .is_err()
        );
        let reset = PedalCurveChange {
            expected: same_cached,
            edit: PedalCurveEdit::Sensitivity(50),
        };
        assert!(
            pedal_curve_with_write(
                sysfs,
                id,
                PedalAxis::Throttle,
                connection,
                Some(reset),
                deadline(),
                |file, bytes| file.write(bytes)
            )
            .unwrap_err()
            .to_string()
            .contains("may have changed")
        );
        let expected = read();
        let reset = PedalCurveChange {
            expected,
            edit: PedalCurveEdit::Sensitivity(50),
        };
        let reset_result = pedal_curve_with_write(
            sysfs,
            id,
            PedalAxis::Throttle,
            connection,
            Some(reset),
            deadline(),
            |file, bytes| {
                let written = file.write(bytes)?;
                fs::write(native.join("wheel_throttle_curve"), BUILTIN)?;
                Ok(written)
            },
        )
        .unwrap()
        .unwrap();
        assert!(reset.matches_after(reset_result));
        assert_eq!(
            fs::read_to_string(native.join("wheel_brake_sensitivity")).unwrap(),
            "70\n"
        );
        let request = PedalCurveChange {
            expected: reset_result,
            edit: PedalCurveEdit::Sensitivity(60),
        };
        fs::rename(
            native.join("wheel_throttle_sensitivity"),
            native.join("old-sensitivity"),
        )
        .unwrap();
        fs::write(native.join("wheel_throttle_sensitivity"), "50\n").unwrap();
        assert!(
            pedal_curve_with_write(
                sysfs,
                id,
                PedalAxis::Throttle,
                connection,
                Some(request),
                deadline(),
                |_, _| panic!("stale attribute must not write")
            )
            .is_err()
        );
        fs::write(native.join("wheel_profile"), "3\n").unwrap();
        fs::write(native.join("wheel_mode"), "onboard\n").unwrap();
        assert!(pedal_curve(sysfs, id, PedalAxis::Throttle, connection, None, deadline()).is_err());
    }
}
