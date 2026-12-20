//! Installed versions cached by the direct-drive wheel driver at probe time.

use super::{BoundWheel, Connections, Device, Driver, Error, Result, attribute, bound_wheels, io};
use crate::devices::firmware::{Component, Entity, Versions};
use std::{
    fs::File,
    io::Read,
    path::{Path, PathBuf},
};

const ATTRIBUTE: &str = "wheel_firmware";
const MAX_REPORT_BYTES: u64 = 128;

pub(crate) fn firmware_candidate(device: &Device) -> bool {
    Driver::for_device(device)
        .iter()
        .any(|driver| driver.requires_desktop)
}

impl BoundWheel<'_> {
    pub(super) fn firmware_access(&self) -> Option<[u64; 6]> {
        if !self.driver.requires_desktop || !self.current() {
            return None;
        }
        let file = attribute(&self.observed.path().join(ATTRIBUTE), false).ok()?;
        self.connection(&file)
    }
}

fn candidate<'a>(
    sysfs: &'a Path,
    device: &'a Device,
    connections: &'a Connections,
) -> Result<Option<(BoundWheel<'a>, PathBuf, File)>> {
    let mut candidates = bound_wheels(sysfs, device, connections)
        .filter(|wheel| wheel.driver.requires_desktop && wheel.current())
        .filter_map(|wheel| {
            let path = wheel.observed.path().join(ATTRIBUTE);
            let file = match attribute(&path, false) {
                Ok(file) => file,
                Err(error) if error.kind() == io::ErrorKind::NotFound => return None,
                Err(error) => return Some(Err(Error::from(error))),
            };
            Some(Ok((wheel, path, file)))
        });
    let Some(candidate) = candidates.next() else {
        return Ok(None);
    };
    let candidate = candidate?;
    if candidates.next().is_some() {
        return Err(Error::Unavailable(
            "More than one wheel interface reports firmware versions.".into(),
        ));
    }
    Ok(Some(candidate))
}

pub(super) fn firmware_access(
    sysfs: &Path,
    device: &Device,
    connections: &Connections,
) -> Option<[u64; 6]> {
    let (wheel, _, file) = candidate(sysfs, device, connections).ok().flatten()?;
    wheel.connection(&file)
}

pub(crate) fn firmware_versions(
    sysfs: &Path,
    device: &Device,
    connections: &Connections,
) -> Result<Option<Vec<Versions>>> {
    let Some((wheel, path, file)) = candidate(sysfs, device, connections)? else {
        return Ok(None);
    };
    let changed =
        || Error::Unavailable("Wheel connection changed during the firmware read.".into());
    let connection = wheel.connection(&file).ok_or_else(changed)?;
    let mut report = String::new();
    let result = file.take(MAX_REPORT_BYTES + 1).read_to_string(&mut report);
    if !wheel.current()
        || attribute(&path, false)
            .ok()
            .and_then(|current| wheel.connection(&current))
            != Some(connection)
    {
        return Err(changed());
    }
    match result {
        Err(error) if error.raw_os_error() == Some(libc::EOPNOTSUPP) => Ok(Some(vec![
            unreported(Component::WheelBase),
            unreported(Component::WheelMotor),
        ])),
        Err(error) => Err(error.into()),
        Ok(_) => parse_report(&report).map(Some),
    }
}

fn unreported(component: Component) -> Versions {
    Versions {
        component,
        entities: Vec::new(),
        issue: Some("The driver did not report this version.".into()),
    }
}

fn valid_version(value: &str) -> bool {
    // DeviceInfo contributes at most three printable name bytes followed
    // by four two-digit hexadecimal version bytes.
    let (name, number) = value.rsplit_once(' ').unwrap_or(("", value));
    let [a, b, b'.', c, d, b'.', b'B', e, f, g, h] = number.as_bytes() else {
        return false;
    };
    name.len() <= 3
        && [a, b, c, d, e, f, g, h]
            .iter()
            .all(|byte| byte.is_ascii_hexdigit())
}

fn parse_report(report: &str) -> Result<Vec<Versions>> {
    let invalid = || Error::Protocol("Invalid wheel firmware version report.".into());
    if report.len() as u64 > MAX_REPORT_BYTES || !report.ends_with('\n') {
        return Err(invalid());
    }
    let mut lines = report.lines();
    let mut versions = Vec::new();
    for (prefix, component) in [
        ("base: ", Component::WheelBase),
        ("motor: ", Component::WheelMotor),
    ] {
        let value = lines
            .next()
            .and_then(|line| line.strip_prefix(prefix))
            .ok_or_else(invalid)?;
        if value == "?" {
            versions.push(unreported(component));
        } else {
            if value.is_empty()
                || value.len() > 64
                || !value
                    .bytes()
                    .all(|byte| byte.is_ascii_graphic() || byte == b' ')
                || value.trim_end() != value
                || !valid_version(value)
            {
                return Err(invalid());
            }
            versions.push(Versions {
                component,
                entities: vec![Entity {
                    name: String::new(),
                    kind: 0,
                    // An empty firmware name leaves the driver's separator space.
                    version: value.trim_start_matches(' ').into(),
                }],
                issue: None,
            });
        }
    }
    if lines.next().is_some() {
        return Err(invalid());
    }
    Ok(versions)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn driver_versions_preserve_reported_text_and_partial_availability() {
        let versions = parse_report("base: U1 65.03.B0038\nmotor: SC 02.01.B0042\n").unwrap();
        assert_eq!(versions[0].component, Component::WheelBase);
        assert_eq!(versions[0].entities[0].version, "U1 65.03.B0038");
        assert_eq!(versions[1].component, Component::WheelMotor);
        assert_eq!(versions[1].entities[0].version, "SC 02.01.B0042");
        let unnamed = parse_report("base:  65.03.B0038\nmotor: SC 02.01.B0042\n").unwrap();
        assert_eq!(unnamed[0].entities[0].version, "65.03.B0038");
        assert_eq!(unnamed[1].entities[0].version, "SC 02.01.B0042");
        let hex = parse_report("base: A B 6a.f0.B0cde\nmotor:  ff.02.B000a\n").unwrap();
        assert_eq!(hex[0].entities[0].version, "A B 6a.f0.B0cde");
        assert_eq!(hex[1].entities[0].version, "ff.02.B000a");
        let partial = parse_report("base: ?\nmotor: SC 02.01.B0042\n").unwrap();
        assert!(partial[0].entities.is_empty());
        assert!(partial[0].issue.is_some());
        assert_eq!(partial[1].entities[0].version, "SC 02.01.B0042");
        for malformed in [
            "base: U1 65.03.B0038",
            "base: ?\nmotor: ?",
            "base: ?\nbase: ?\n",
            "base: \nmotor: ?\n",
            "base: U1 65.03.B0038 \nmotor: ?\n",
            "base: invalid\nmotor: ?\n",
            "base: U1 65.03.B003\nmotor: ?\n",
            "base: U1 65.03.B00xz\nmotor: ?\n",
            "base: U1 65.03.0038\nmotor: ?\n",
            "base: LONG 65.03.B0038\nmotor: ?\n",
            "base: ?\nmotor: 03.1.B0000\n",
            "base: U1\u{001b}[3m\nmotor: ?\n",
            "base: ?\nmotor: ?\nextra: ?\n",
        ] {
            assert!(parse_report(malformed).is_err());
        }
        assert!(parse_report(&format!("base: {}\nmotor: ?\n", "A".repeat(128))).is_err());
    }
}
