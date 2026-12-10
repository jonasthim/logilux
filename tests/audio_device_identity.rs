//! USB/card association uses a private fake sysfs tree, never host hardware.
use logilux::{audio_device::sink_owner, devices::Device};
use serde_json::{Value, json};
use std::{fs, os::unix::fs::symlink, path::Path};

fn unit(root: &Path, port: &str, hid: u32, card: u32) -> Device {
    let usb = root.join("devices/usb-test").join(port);
    let interface = usb.join(format!("{port}:1.0"));
    let hiddev = interface.join("hid-device");
    fs::create_dir_all(&hiddev).unwrap();
    fs::write(usb.join("idVendor"), "046d\n").unwrap();
    fs::write(usb.join("idProduct"), "0af7\n").unwrap();
    for (class, path) in [
        (format!("class/hidraw/hidraw{hid}"), hiddev),
        (format!("class/sound/card{card}"), interface),
    ] {
        let entry = root.join(class);
        fs::create_dir_all(&entry).unwrap();
        symlink(path, entry.join("device")).unwrap();
    }
    fs::write(
        usb.join(format!("{port}:1.0/hid-device/uevent")),
        "HID_ID=0003:0000046D:00000AF7\nHID_UNIQ=duplicate\n",
    )
    .unwrap();
    fs::write(
        usb.join(format!("{port}:1.0/hid-device/report_descriptor")),
        [0x85, 0x51],
    )
    .unwrap();
    logilux::devices::discover(root)
        .into_iter()
        .find(|d| {
            d.hid_path
                .as_ref()
                .unwrap()
                .ends_with(format!("hidraw{hid}"))
        })
        .unwrap()
}
fn sink(card: &str) -> Value {
    json!({"name":"misleading-name","description":"the OTHER headset","properties":{"media.class":"Audio/Sink","device.api":"alsa","api.alsa.pcm.card":card}})
}
#[test]
fn duplicate_models_and_misleading_names_match_the_exact_usb_parent() {
    let root = tempfile::tempdir().unwrap();
    let left = unit(root.path(), "1-1", 700, 0);
    let right = unit(root.path(), "1-2", 701, 1);
    let devices = [left.clone(), right.clone()];
    let (_, connections) = logilux::devices::discover_with_connections(root.path());
    assert_eq!(
        sink_owner(root.path(), &devices, &connections, &sink("0")),
        Some(left.id)
    );
    assert_eq!(
        sink_owner(root.path(), &devices, &connections, &sink("1")),
        Some(right.id)
    );
}
#[test]
fn missing_conflicting_virtual_or_malformed_card_metadata_never_falls_back() {
    let root = tempfile::tempdir().unwrap();
    let left = unit(root.path(), "1-1", 700, 0);
    let (_, connections) = logilux::devices::discover_with_connections(root.path());
    for card in ["", "-1", "+0", "../0", "4096", "18446744073709551616"] {
        assert_eq!(
            sink_owner(
                root.path(),
                std::slice::from_ref(&left),
                &connections,
                &sink(card)
            ),
            None
        );
    }
    for field in ["api.alsa.pcm.card", "media.class", "device.api"] {
        let mut row = sink("0");
        row["properties"].as_object_mut().unwrap().remove(field);
        assert_eq!(
            sink_owner(root.path(), std::slice::from_ref(&left), &connections, &row),
            None
        );
    }
    for (key, value) in [
        ("alsa.card", json!("1")),
        ("node.virtual", json!("true")),
        ("device.bus", json!("bluetooth")),
    ] {
        let mut row = sink("0");
        row["properties"][key] = value;
        assert_eq!(
            sink_owner(root.path(), std::slice::from_ref(&left), &connections, &row),
            None
        );
    }
}
#[test]
fn consistent_card_aliases_are_supported_but_disconnected_or_reused_cards_are_fresh() {
    let root = tempfile::tempdir().unwrap();
    let left = unit(root.path(), "1-1", 700, 0);
    let right = unit(root.path(), "1-2", 701, 1);
    let devices = [left.clone(), right.clone()];
    let (_, connections) = logilux::devices::discover_with_connections(root.path());
    let mut row = sink("0");
    row["properties"]["alsa.card"] = json!("0");
    row["properties"]["api.alsa.card"] = json!(0);
    assert_eq!(
        sink_owner(root.path(), &devices, &connections, &row),
        Some(left.id.clone())
    );
    let card = root.path().join("class/sound/card0/device");
    fs::remove_file(&card).unwrap();
    symlink(root.path().join("devices/usb-test/1-2/1-2:1.0"), &card).unwrap();
    assert_eq!(
        sink_owner(root.path(), &devices, &connections, &row),
        Some(right.id.clone())
    );
    fs::remove_file(root.path().join("class/hidraw/hidraw701/device")).unwrap();
    assert_eq!(sink_owner(root.path(), &devices, &connections, &row), None);
}
#[test]
fn physical_identity_must_be_unique_and_match_catalog_usb_id() {
    let root = tempfile::tempdir().unwrap();
    let mut left = unit(root.path(), "1-1", 700, 0);
    let (_, connections) = logilux::devices::discover_with_connections(root.path());
    assert_eq!(
        sink_owner(
            root.path(),
            &[left.clone(), left.clone()],
            &connections,
            &sink("0")
        ),
        None
    );
    left.usb_id = "046d:ffff".into();
    assert_eq!(
        sink_owner(root.path(), &[left], &connections, &sink("0")),
        None
    );
}
#[test]
fn sysfs_links_cannot_escape_the_selected_root_and_usb_fields_are_bounded() {
    let root = tempfile::tempdir().unwrap();
    let left = unit(root.path(), "1-1", 700, 0);
    let outside = tempfile::tempdir().unwrap();
    let other = unit(outside.path(), "1-1", 700, 0);
    let (_, connections) = logilux::devices::discover_with_connections(root.path());
    let card = root.path().join("class/sound/card0/device");
    fs::remove_file(&card).unwrap();
    symlink(outside.path().join("devices/usb-test/1-1/1-1:1.0"), &card).unwrap();
    assert_eq!(
        sink_owner(
            root.path(),
            std::slice::from_ref(&other),
            &connections,
            &sink("0")
        ),
        None
    );
    fs::remove_file(&card).unwrap();
    symlink(root.path().join("devices/usb-test/1-1/1-1:1.0"), &card).unwrap();
    fs::write(
        root.path().join("devices/usb-test/1-1/idVendor"),
        "0".repeat(1024),
    )
    .unwrap();
    assert_eq!(
        sink_owner(root.path(), &[left], &connections, &sink("0")),
        None
    );
}

#[test]
fn actual_discovery_keeps_duplicate_serials_distinct_after_either_unplug() {
    for removed in ["1-1", "1-2"] {
        let root = tempfile::tempdir().unwrap();
        unit(root.path(), "1-1", 700, 0);
        unit(root.path(), "1-2", 701, 1);
        let before = logilux::devices::discover(root.path());
        assert_eq!(
            before.len(),
            2,
            "duplicate serial must not collapse USB ports"
        );
        let survivor = before
            .iter()
            .find(|d| {
                d.hid_path.as_ref().unwrap().ends_with(if removed == "1-1" {
                    "hidraw701"
                } else {
                    "hidraw700"
                })
            })
            .unwrap()
            .id
            .clone();
        fs::remove_dir_all(root.path().join(if removed == "1-1" {
            "class/hidraw/hidraw700"
        } else {
            "class/hidraw/hidraw701"
        }))
        .unwrap();
        let after = logilux::devices::discover(root.path());
        assert_eq!(after.len(), 1);
        assert_eq!(after[0].id, survivor);
    }
}
#[test]
fn a_reused_hid_endpoint_cannot_inherit_the_discovered_owner() {
    let root = tempfile::tempdir().unwrap();
    unit(root.path(), "1-1", 700, 0);
    let (before, connections) = logilux::devices::discover_with_connections(root.path());
    assert_eq!(before.len(), 1);
    fs::write(
        root.path()
            .join("devices/usb-test/1-1/1-1:1.0/hid-device/uevent"),
        "HID_ID=0003:0000046D:00000AF7\nHID_UNIQ=replacement\n",
    )
    .unwrap();
    assert_eq!(
        sink_owner(root.path(), &before, &connections, &sink("0")),
        None,
        "old owner must not label a replacement"
    );
}

#[test]
fn a_recreated_connection_with_the_same_serial_requires_new_discovery() {
    let root = tempfile::tempdir().unwrap();
    unit(root.path(), "1-1", 700, 0);
    let (before, connections) = logilux::devices::discover_with_connections(root.path());
    let hid = root.path().join("devices/usb-test/1-1/1-1:1.0/hid-device");
    // Keep the old directory alive to deterministically prevent inode reuse.
    fs::rename(&hid, hid.with_file_name("detached-hid")).unwrap();
    fs::create_dir(&hid).unwrap();
    fs::write(
        hid.join("uevent"),
        "HID_ID=0003:0000046D:00000AF7\nHID_UNIQ=duplicate\n",
    )
    .unwrap();
    assert_eq!(
        sink_owner(root.path(), &before, &connections, &sink("0")),
        None
    );
    let (after, current) = logilux::devices::discover_with_connections(root.path());
    assert_eq!(after[0].id, before[0].id);
    assert_eq!(
        sink_owner(root.path(), &after, &current, &sink("0")),
        Some(after[0].id.clone())
    );
}
