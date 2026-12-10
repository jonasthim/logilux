//! USB/card association uses a private fake sysfs tree, never host hardware.
use logilux::{audio_device::sink_owner, devices::Device};
use serde_json::{Value, json};
use std::{
    fs,
    os::unix::fs::symlink,
    path::{Path, PathBuf},
};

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
    Device {
        id: port.into(),
        model_id: "pro_x2".into(),
        name: "identical headset".into(),
        kind: "HEADSET".into(),
        usb_id: "046d:0af7".into(),
        hid_path: Some(PathBuf::from(format!("/dev/hidraw{hid}"))),
        capabilities: vec![],
        status: String::new(),
        battery: None,
        hidpp: None,
    }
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
    assert_eq!(sink_owner(root.path(), &devices, &sink("0")), Some(left.id));
    assert_eq!(
        sink_owner(root.path(), &devices, &sink("1")),
        Some(right.id)
    );
}
#[test]
fn missing_conflicting_virtual_or_malformed_card_metadata_never_falls_back() {
    let root = tempfile::tempdir().unwrap();
    let left = unit(root.path(), "1-1", 700, 0);
    for card in ["", "-1", "+0", "../0", "4096", "18446744073709551616"] {
        assert_eq!(
            sink_owner(root.path(), std::slice::from_ref(&left), &sink(card)),
            None
        );
    }
    for field in ["api.alsa.pcm.card", "media.class", "device.api"] {
        let mut row = sink("0");
        row["properties"].as_object_mut().unwrap().remove(field);
        assert_eq!(
            sink_owner(root.path(), std::slice::from_ref(&left), &row),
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
            sink_owner(root.path(), std::slice::from_ref(&left), &row),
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
    let mut row = sink("0");
    row["properties"]["alsa.card"] = json!("0");
    row["properties"]["api.alsa.card"] = json!(0);
    assert_eq!(
        sink_owner(root.path(), &devices, &row),
        Some(left.id.clone())
    );
    let card = root.path().join("class/sound/card0/device");
    fs::remove_file(&card).unwrap();
    symlink(root.path().join("devices/usb-test/1-2/1-2:1.0"), &card).unwrap();
    assert_eq!(
        sink_owner(root.path(), &devices, &row),
        Some(right.id.clone())
    );
    fs::remove_file(root.path().join("class/hidraw/hidraw701/device")).unwrap();
    assert_eq!(sink_owner(root.path(), &devices, &row), None);
}
#[test]
fn physical_identity_must_be_unique_and_match_catalog_usb_id() {
    let root = tempfile::tempdir().unwrap();
    let mut left = unit(root.path(), "1-1", 700, 0);
    assert_eq!(
        sink_owner(root.path(), &[left.clone(), left.clone()], &sink("0")),
        None
    );
    left.usb_id = "046d:ffff".into();
    assert_eq!(sink_owner(root.path(), &[left], &sink("0")), None);
}
#[test]
fn sysfs_links_cannot_escape_the_selected_root_and_usb_fields_are_bounded() {
    let root = tempfile::tempdir().unwrap();
    let left = unit(root.path(), "1-1", 700, 0);
    let outside = tempfile::tempdir().unwrap();
    let other = unit(outside.path(), "1-1", 700, 0);
    let card = root.path().join("class/sound/card0/device");
    fs::remove_file(&card).unwrap();
    symlink(outside.path().join("devices/usb-test/1-1/1-1:1.0"), &card).unwrap();
    assert_eq!(
        sink_owner(root.path(), std::slice::from_ref(&other), &sink("0")),
        None
    );
    fs::remove_file(&card).unwrap();
    symlink(root.path().join("devices/usb-test/1-1/1-1:1.0"), &card).unwrap();
    fs::write(
        root.path().join("devices/usb-test/1-1/idVendor"),
        "0".repeat(1024),
    )
    .unwrap();
    assert_eq!(sink_owner(root.path(), &[left], &sink("0")), None);
}
