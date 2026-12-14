//! Match a connected USB model to fwupd's inventory before querying upgrades.
use super::super::{Connections, Device, usb::UsbIdentity};
use crate::error::{Error, Result};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashMap},
    fs,
    path::Path,
    time::Duration,
};
use uuid::Uuid;
use zbus::{
    blocking::{Connection, Proxy, connection::Builder},
    zvariant::{Array, OwnedValue},
};

mod install;
pub use install::InstallResult;
pub(crate) use install::{ConfirmedOffer, install};

const SERVICE: &str = "org.freedesktop.fwupd";
const NOTHING_TO_DO: &str = "org.freedesktop.fwupd.NothingToDo";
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

#[derive(Debug)]
pub(crate) struct CheckedUpdates {
    pub updates: UpdateCheck,
    pub(crate) selected: Option<CheckedTarget>,
}

#[derive(Debug)]
pub(crate) struct CheckedTarget {
    pub id: String,
    pub versions: BTreeMap<String, String>,
}

impl From<UpdateCheck> for CheckedUpdates {
    fn from(updates: UpdateCheck) -> Self {
        Self {
            updates,
            selected: None,
        }
    }
}

pub fn supported(device: &Device) -> bool {
    device.usb_id.starts_with("046d:")
        // Discovery uses this prefix only with an observed sysfs USB parent.
        && device
            .id
            .strip_prefix(&device.usb_id)
            .is_some_and(|location| location.starts_with(":usb-path:"))
        && device.hidpp.as_ref().is_none_or(|address| {
            !address.bluetooth && address.index == 0xff && address.parent_id.is_none()
        })
}

pub(crate) fn check(
    sysfs: &Path,
    connections: &Connections,
    device: &Device,
) -> Result<CheckedUpdates> {
    check_with(sysfs, connections, device, |guid| {
        let connection = Builder::system()
            .and_then(|builder| builder.method_timeout(Duration::from_secs(3)).build())
            .map_err(|_| {
                Error::Unavailable("Could not connect to the system firmware service".into())
            })?;
        query(&connection, guid)
    })
}

fn check_with(
    sysfs: &Path,
    connections: &Connections,
    device: &Device,
    lookup: impl FnOnce(Uuid) -> Result<CheckedUpdates>,
) -> Result<CheckedUpdates> {
    let changed =
        || Error::Unavailable("Device connection changed during the firmware check".into());
    if !supported(device) {
        return Err(Error::Unavailable(
            "Firmware update checks require a direct Logitech USB device".into(),
        ));
    }
    let path = connections
        .current_usb_path(sysfs, device)
        .ok_or_else(changed)?;
    if !unique_usb_model(sysfs, path, &device.usb_id)? {
        return Ok(UpdateCheck::Ambiguous.into());
    }
    let guid = model_guid(&device.usb_id).ok_or_else(changed)?;
    let mut checked = lookup(guid)?;
    if connections.current_usb_path(sysfs, device) != Some(path) {
        return Err(changed());
    }
    checked.updates = verify_result(sysfs, connections, device, checked.updates)?;
    Ok(checked)
}

pub(crate) fn verify_result(
    sysfs: &Path,
    connections: &Connections,
    device: &Device,
    updates: UpdateCheck,
) -> Result<UpdateCheck> {
    let path = connections.current_usb_path(sysfs, device).ok_or_else(|| {
        Error::Unavailable("Device connection changed during the firmware check".into())
    })?;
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

fn query(connection: &Connection, guid: Uuid) -> Result<CheckedUpdates> {
    let proxy = proxy(connection)?;
    let target = match fwupd_target(&proxy, guid)? {
        TargetMatch::Missing => return Ok(UpdateCheck::NotListed.into()),
        TargetMatch::Ambiguous => return Ok(UpdateCheck::Ambiguous.into()),
        TargetMatch::Matched(target) => target,
    };
    let rows = upgrade_rows(&proxy, &target.id)?;
    let mut versions = Vec::new();
    for row in &rows {
        let upgrade = version(row)
            .ok_or_else(|| Error::Protocol("fwupd reported an invalid upgrade version".into()))?;
        if !versions.contains(&upgrade) {
            versions.push(upgrade);
        }
    }
    match fwupd_target(&proxy, guid)? {
        TargetMatch::Matched(current) if current == target => {}
        TargetMatch::Ambiguous => return Ok(UpdateCheck::Ambiguous.into()),
        _ => {
            return Err(Error::Unavailable(
                "The fwupd device changed during the firmware check. Check again.".into(),
            ));
        }
    }
    if versions.is_empty() {
        return Ok(UpdateCheck::NoUpgrades {
            installed: target.installed,
        }
        .into());
    }
    let selected =
        (!target.composite_shared && target.installed.is_some()).then(|| CheckedTarget {
            id: target.id,
            versions: install::offer_checksums(&rows),
        });
    Ok(CheckedUpdates {
        updates: UpdateCheck::Available {
            installed: target.installed,
            versions,
        },
        selected,
    })
}

fn proxy(connection: &Connection) -> Result<Proxy<'_>> {
    Proxy::new(connection, SERVICE, "/", SERVICE)
        .map_err(|_| Error::Unavailable("The system firmware service is unavailable".into()))
}

fn upgrade_rows(proxy: &Proxy<'_>, id: &str) -> Result<Vec<Row>> {
    match proxy.call("GetUpgrades", &(id,)) {
        Ok(rows) => Ok(rows),
        Err(error) if nothing_to_do(&error) => Ok(Vec::new()),
        Err(_) => Err(Error::Unavailable(
            "fwupd could not check upgrades for the matched device".into(),
        )),
    }
}

#[derive(PartialEq, Eq)]
struct FirmwareTarget {
    id: String,
    installed: Option<String>,
    composite_shared: bool,
    guids: Vec<Uuid>,
}

enum TargetMatch {
    Missing,
    Ambiguous,
    Matched(FirmwareTarget),
}

fn fwupd_target(proxy: &Proxy<'_>, guid: Uuid) -> Result<TargetMatch> {
    let devices: Vec<Row> = match proxy.call("GetDevices", &()) {
        Ok(devices) => devices,
        Err(error) if nothing_to_do(&error) => return Ok(TargetMatch::Missing),
        Err(_) => {
            return Err(Error::Unavailable(
                "Could not read the fwupd device list. Check that fwupd is running.".into(),
            ));
        }
    };
    let mut matched = devices.iter().filter(|row| matches_guid(row, guid));
    let Some(row) = matched.next() else {
        return Ok(TargetMatch::Missing);
    };
    if matched.next().is_some() {
        return Ok(TargetMatch::Ambiguous);
    }
    let id = string(row, "DeviceId")
        .filter(|id| id.len() == 40 && id.bytes().all(|byte| byte.is_ascii_hexdigit()))
        .ok_or_else(|| Error::Protocol("fwupd reported an invalid device ID".into()))?;
    if devices.iter().any(|other| {
        !std::ptr::eq(row, other)
            && string(other, "DeviceId").is_some_and(|other_id| other_id.eq_ignore_ascii_case(id))
    }) {
        return Ok(TargetMatch::Ambiguous);
    }
    Ok(TargetMatch::Matched(FirmwareTarget {
        id: id.to_owned(),
        installed: version(row),
        composite_shared: string(row, "ParentDeviceId").is_some()
            || devices.iter().any(|other| {
                !std::ptr::eq(row, other)
                    && (string(other, "ParentDeviceId") == Some(id)
                        || string(row, "CompositeId").is_some_and(|group| {
                            !group.is_empty() && string(other, "CompositeId") == Some(group)
                        }))
            }),
        guids: {
            let mut guids: Vec<_> = guids(row).collect();
            guids.sort_unstable();
            guids.dedup();
            guids
        },
    }))
}

fn nothing_to_do(error: &zbus::Error) -> bool {
    matches!(error, zbus::Error::MethodError(name, _, _) if name.as_str() == NOTHING_TO_DO)
}

fn matches_guid(row: &Row, guid: Uuid) -> bool {
    guids(row).any(|reported| reported == guid)
}

fn guids(row: &Row) -> impl Iterator<Item = Uuid> + '_ {
    row.get("Guid")
        .and_then(|value| <&Array>::try_from(value).ok())
        .into_iter()
        .flat_map(|values| values.iter())
        .filter_map(|value| <&str>::try_from(value).ok())
        .filter_map(|value| Uuid::parse_str(value).ok())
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
    use std::{
        collections::VecDeque,
        os::unix::{fs::symlink, net::UnixStream},
        sync::{Arc, Mutex},
    };
    use zbus::zvariant::Value;

    #[test]
    fn check_requires_observed_usb_even_without_hidraw() {
        let mut device: Device = serde_json::from_value(serde_json::json!({
            "id": "046d:0af7:bluetooth-address",
            "model_id": "fixture", "name": "Fixture", "kind": "HEADSET",
            "usb_id": "046d:0af7", "hid_path": "/dev/hidraw1",
            "capabilities": [], "status": "Connected", "battery": null,
        }))
        .unwrap();
        assert!(!supported(&device));
        device.id = "046d:0af7:usb-path::devices/fixture".into();
        device.hid_path = None;
        assert!(supported(&device));
        assert!(
            check_with(
                Path::new("/unused"),
                &Connections::default(),
                &device,
                |_| { unreachable!("no observed USB connection") }
            )
            .is_err()
        );
    }

    #[test]
    fn checks_the_observed_brio_and_rejects_reuse_of_its_usb_port() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let bus = root.join("bus/usb/devices");
        let usb = root.join("devices/usb5/5-2");
        let video = root.join("class/video4linux/video0");
        let interface = usb.join("5-2:1.0");
        for dir in [&bus, &video, &interface] {
            fs::create_dir_all(dir).unwrap();
        }
        for (attr, value) in [
            ("idVendor", "046d"),
            ("idProduct", "086b"),
            ("busnum", "5"),
            ("devnum", "14"),
        ] {
            fs::write(usb.join(attr), value).unwrap();
        }
        symlink(&usb, bus.join("5-2")).unwrap();
        symlink(&interface, video.join("device")).unwrap();
        let (devices, connections) = crate::devices::discover_with_connections(root);
        let [device] = devices.as_slice() else {
            panic!("expected one BRIO camera")
        };
        assert!(device.hid_path.is_none());
        let expected = model_guid("046d:086b").unwrap();
        let result = check_with(root, &connections, device, |guid| {
            assert_eq!(guid, expected);
            Ok(UpdateCheck::NotListed.into())
        });
        assert_eq!(result.unwrap().updates, UpdateCheck::NotListed);

        let changed = check_with(root, &connections, device, |guid| {
            assert_eq!(guid, expected);
            fs::write(usb.join("devnum"), "15").unwrap();
            Ok(UpdateCheck::Available {
                installed: None,
                versions: vec!["2.0".into()],
            }
            .into())
        });
        assert!(
            matches!(changed, Err(Error::Unavailable(message)) if message.contains("connection changed"))
        );
    }

    #[derive(Debug, zbus::DBusError)]
    #[zbus(prefix = "org.freedesktop.fwupd")]
    enum FwupdError {
        NothingToDo(String),
    }

    struct FirmwareService {
        inventories: VecDeque<std::result::Result<Vec<Row>, FwupdError>>,
        upgrades: std::result::Result<Vec<Row>, FwupdError>,
        requested: Arc<Mutex<Vec<String>>>,
    }

    #[zbus::interface(name = "org.freedesktop.fwupd")]
    impl FirmwareService {
        fn get_devices(&mut self) -> std::result::Result<Vec<Row>, FwupdError> {
            self.inventories
                .pop_front()
                .expect("unexpected firmware inventory request")
        }

        fn get_upgrades(&mut self, device: &str) -> std::result::Result<Vec<Row>, FwupdError> {
            self.requested.lock().unwrap().push(device.to_owned());
            std::mem::replace(&mut self.upgrades, Ok(Vec::new()))
        }
    }

    fn usb_row(guid: Uuid, id: &str) -> Row {
        let mut row = version_row("1.42");
        row.insert("Guid".into(), owned(Value::from(vec![guid.to_string()])));
        row.insert("DeviceId".into(), owned(Value::from(id)));
        row
    }

    fn version_row(version: &str) -> Row {
        [("Version".into(), owned(Value::from(version)))].into()
    }

    fn owned(value: Value<'_>) -> OwnedValue {
        OwnedValue::try_from(value).unwrap()
    }

    #[test]
    fn queries_a_unique_match_and_handles_fwupd_dbus_results() {
        let guid = model_guid("046d:0af7").unwrap();
        let unrelated = model_guid("046d:0af8").unwrap();
        let selected = "1".repeat(40);
        let foreign = "2".repeat(40);
        let matched = || usb_row(guid, &selected);
        let upgraded = || {
            let mut row = matched();
            row.insert("Version".into(), owned(Value::from("1.44")));
            row
        };
        let nothing = || FwupdError::NothingToDo("empty".into());
        let cases = [
            (
                vec![
                    Ok(vec![usb_row(unrelated, &foreign), matched()]),
                    Ok(vec![matched(), usb_row(unrelated, &foreign)]),
                ],
                Ok(vec![
                    version_row("1.43"),
                    version_row("1.43"),
                    version_row("1.44"),
                ]),
                Ok(UpdateCheck::Available {
                    installed: Some("1.42".into()),
                    versions: vec!["1.43".into(), "1.44".into()],
                }),
                true,
            ),
            (
                vec![Err(nothing())],
                Ok(vec![]),
                Ok(UpdateCheck::NotListed),
                false,
            ),
            (
                vec![Ok(vec![usb_row(unrelated, &foreign)])],
                Ok(vec![]),
                Ok(UpdateCheck::NotListed),
                false,
            ),
            (
                vec![Ok(vec![matched(), usb_row(guid, &foreign)])],
                Ok(vec![]),
                Ok(UpdateCheck::Ambiguous),
                false,
            ),
            (
                vec![Ok(vec![matched()]), Ok(vec![matched()])],
                Err(nothing()),
                Ok(UpdateCheck::NoUpgrades {
                    installed: Some("1.42".into()),
                }),
                true,
            ),
            (
                vec![Ok(vec![matched()])],
                Ok(vec![version_row("\n")]),
                Err("fwupd reported an invalid upgrade version"),
                true,
            ),
            (
                vec![Ok(vec![usb_row(guid, "malformed")])],
                Ok(vec![]),
                Err("fwupd reported an invalid device ID"),
                false,
            ),
            (
                vec![Ok(vec![matched()]), Ok(vec![usb_row(guid, &foreign)])],
                Ok(vec![version_row("1.43")]),
                Err("fwupd device changed during the firmware check"),
                true,
            ),
            (
                vec![Ok(vec![matched()]), Ok(vec![upgraded()])],
                Ok(vec![version_row("1.43")]),
                Err("fwupd device changed during the firmware check"),
                true,
            ),
            (
                vec![Ok(vec![matched()]), Err(nothing())],
                Ok(vec![version_row("1.43")]),
                Err("fwupd device changed during the firmware check"),
                true,
            ),
            (
                vec![
                    Ok(vec![matched()]),
                    Ok(vec![matched(), usb_row(guid, &foreign)]),
                ],
                Ok(vec![version_row("1.43")]),
                Ok(UpdateCheck::Ambiguous),
                true,
            ),
            (
                vec![Ok(vec![matched(), usb_row(unrelated, &selected)])],
                Ok(vec![]),
                Ok(UpdateCheck::Ambiguous),
                false,
            ),
        ];
        for (inventories, upgrades, expected, expect_query) in cases {
            let requested = Arc::new(Mutex::new(Vec::new()));
            let service = FirmwareService {
                inventories: inventories.into(),
                upgrades,
                requested: requested.clone(),
            };
            let (a, b) = UnixStream::pair().unwrap();
            let server = std::thread::spawn(move || {
                Builder::async_io_unix_stream(a)
                    .server(zbus::Guid::generate())
                    .unwrap()
                    .p2p()
                    .name(SERVICE)
                    .unwrap()
                    .serve_at("/", service)
                    .unwrap()
                    .build()
                    .unwrap()
            });
            let client = Builder::async_io_unix_stream(b)
                .p2p()
                .method_timeout(Duration::from_secs(3))
                .build()
                .unwrap();
            let _server = server.join().unwrap();
            match expected {
                Ok(expected) => assert_eq!(query(&client, guid).unwrap().updates, expected),
                Err(expected) => assert!(
                    query(&client, guid)
                        .unwrap_err()
                        .to_string()
                        .contains(expected)
                ),
            }
            let expected = if expect_query {
                std::slice::from_ref(&selected)
            } else {
                &[]
            };
            assert_eq!(requested.lock().unwrap().as_slice(), expected);
        }
    }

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
