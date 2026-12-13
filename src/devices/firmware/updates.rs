//! Match a connected USB model to fwupd's inventory before querying upgrades.
use super::super::{Connections, Device, usb::UsbIdentity};
use crate::error::{Error, Result};
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, fs, path::Path, time::Duration};
use uuid::Uuid;
use zbus::{
    blocking::{Connection, Proxy, connection::Builder},
    zvariant::{Array, OwnedValue},
};

const SERVICE: &str = "org.freedesktop.fwupd";
type Row = HashMap<String, OwnedValue>;

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum UpdateCheck {
    NotListed,
    Ambiguous,
    NoUpgrades {
        installed: Option<String>,
    },
    Available {
        installed: Option<String>,
        versions: Vec<String>,
    },
}

pub fn supported(device: &Device) -> bool {
    device.hid_path.is_some()
        && device.usb_id.starts_with("046d:")
        && device.hidpp.as_ref().is_none_or(|address| {
            !address.bluetooth && address.index == 0xff && address.parent_id.is_none()
        })
}

pub(crate) fn check(
    sysfs: &Path,
    connections: &Connections,
    device: &Device,
) -> Result<UpdateCheck> {
    let changed =
        || Error::Unavailable("Device connection changed during the firmware check".into());
    if !supported(device) {
        return Err(Error::Unavailable(
            "Firmware update checks require a direct Logitech USB device".into(),
        ));
    }
    let path = connections
        .observed_hid(device)
        .and_then(|hid| hid.usb_path())
        .ok_or_else(|| Error::Unavailable("No USB connection found for this device".into()))?;
    if !connections.owns_usb(sysfs, device, path) {
        return Err(changed());
    }
    if !unique_usb_model(sysfs, path, &device.usb_id)? {
        return Ok(UpdateCheck::Ambiguous);
    }
    let guid = model_guid(&device.usb_id).ok_or_else(changed)?;
    let connection = Builder::system()
        .and_then(|builder| builder.method_timeout(Duration::from_secs(3)).build())
        .map_err(|_| {
            Error::Unavailable("Could not connect to the system firmware service".into())
        })?;
    let updates = query(&connection, guid)?;
    if !connections.owns_usb(sysfs, device, path) {
        return Err(changed());
    }
    if !unique_usb_model(sysfs, path, &device.usb_id)? {
        return Ok(UpdateCheck::Ambiguous);
    }
    Ok(updates)
}

fn unique_usb_model(sysfs: &Path, selected: &Path, usb_id: &str) -> Result<bool> {
    let root = fs::canonicalize(sysfs)?.join("devices");
    let list = fs::read_dir(sysfs.join("bus/usb/devices"))?;
    let mut matched = false;
    for entry in list {
        let entry = entry?;
        let Ok(path) = entry.path().canonicalize() else {
            continue;
        };
        if !path.starts_with(&root) {
            continue;
        }
        if UsbIdentity::read(path.clone()).is_some_and(|identity| identity.usb_id == usb_id) {
            if path != selected {
                return Ok(false);
            }
            matched = true;
        }
    }
    if matched {
        Ok(true)
    } else {
        Err(Error::Unavailable(
            "The selected USB device is no longer listed".into(),
        ))
    }
}

fn model_guid(usb_id: &str) -> Option<Uuid> {
    let (vid, pid) = usb_id.split_once(':')?;
    let vid = u16::from_str_radix(vid, 16).ok()?;
    let pid = u16::from_str_radix(pid, 16).ok()?;
    let instance = format!(r"USB\VID_{vid:04X}&PID_{pid:04X}");
    Some(Uuid::new_v5(&Uuid::NAMESPACE_DNS, instance.as_bytes()))
}

fn query(connection: &Connection, guid: Uuid) -> Result<UpdateCheck> {
    let proxy = Proxy::new(connection, SERVICE, "/", SERVICE)
        .map_err(|_| Error::Unavailable("The system firmware service is unavailable".into()))?;
    let devices: Vec<Row> = proxy.call("GetDevices", &()).map_err(|_| {
        Error::Unavailable(
            "Could not read the fwupd device list. Check that fwupd is running.".into(),
        )
    })?;
    let mut matches = devices.iter().filter(|row| matches_guid(row, guid));
    let Some(row) = matches.next() else {
        return Ok(UpdateCheck::NotListed);
    };
    if matches.next().is_some() {
        return Ok(UpdateCheck::Ambiguous);
    }
    let id = string(row, "DeviceId")
        .filter(|id| id.len() == 40 && id.bytes().all(|byte| byte.is_ascii_hexdigit()))
        .ok_or_else(|| Error::Protocol("fwupd reported an invalid device ID".into()))?;
    let installed = version(row);
    let rows: Vec<Row> = match proxy.call("GetUpgrades", &(id,)) {
        Ok(rows) => rows,
        Err(zbus::Error::MethodError(name, _, _))
            if name.as_str() == "org.freedesktop.fwupd.NothingToDo" =>
        {
            Vec::new()
        }
        Err(_) => {
            return Err(Error::Unavailable(
                "fwupd could not check upgrades for the matched device".into(),
            ));
        }
    };
    let mut versions = Vec::new();
    for row in &rows {
        let upgrade = version(row)
            .ok_or_else(|| Error::Protocol("fwupd reported an invalid upgrade version".into()))?;
        if !versions.contains(&upgrade) {
            versions.push(upgrade);
        }
    }
    if versions.is_empty() {
        Ok(UpdateCheck::NoUpgrades { installed })
    } else {
        Ok(UpdateCheck::Available {
            installed,
            versions,
        })
    }
}

fn matches_guid(row: &Row, guid: Uuid) -> bool {
    row.get("Guid")
        .and_then(|value| <&Array>::try_from(value).ok())
        .is_some_and(|values| {
            values.iter().any(|value| {
                <&str>::try_from(value)
                    .ok()
                    .and_then(|value| Uuid::parse_str(value).ok())
                    == Some(guid)
            })
        })
}

fn string<'a>(row: &'a Row, key: &str) -> Option<&'a str> {
    row.get(key).and_then(|value| <&str>::try_from(value).ok())
}

fn version(row: &Row) -> Option<String> {
    string(row, "Version")
        .filter(|value| {
            !value.trim().is_empty() && value.len() <= 128 && !value.chars().any(char::is_control)
        })
        .map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;
    use zbus::zvariant::Value;

    #[test]
    fn matching_uses_the_exact_fwupd_usb_model_guid() {
        let expected = Uuid::parse_str("bdf4954c-5264-598a-8c9d-12b9dc5e1df1").unwrap();
        assert_eq!(model_guid("046d:0af7"), Some(expected));
        assert_eq!(model_guid("046D:0AF7"), Some(expected));
        assert_ne!(model_guid("046d:0af8"), Some(expected));
        let row: Row = [(
            "Guid".into(),
            OwnedValue::try_from(Value::from(vec![expected.to_string()])).unwrap(),
        )]
        .into();
        assert!(matches_guid(&row, expected));
        assert!(!matches_guid(&row, model_guid("046d:0af8").unwrap()));
        assert!(!matches_guid(&Row::new(), expected));
    }

    #[test]
    fn usb_model_must_be_present_and_unambiguous() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let bus = root.join("bus/usb/devices");
        fs::create_dir_all(&bus).unwrap();
        let add = |name: &str, pid: &str| {
            let path = root.join("devices").join(name);
            fs::create_dir_all(&path).unwrap();
            fs::write(path.join("idVendor"), "046d\n").unwrap();
            fs::write(path.join("idProduct"), pid).unwrap();
            symlink(&path, bus.join(name)).unwrap();
            path
        };
        let selected = add("3-1", "0af7\n");
        add("3-2", "0af8\n");
        assert!(unique_usb_model(root, &selected, "046d:0af7").unwrap());
        let duplicate = add("3-3", "0af7\n");
        assert!(!unique_usb_model(root, &selected, "046d:0af7").unwrap());
        fs::remove_dir_all(duplicate).unwrap();
        fs::remove_dir_all(&selected).unwrap();
        assert!(unique_usb_model(root, &selected, "046d:0af7").is_err());
    }
}
