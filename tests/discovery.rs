use logilux::devices::discover;
use std::fs;
fn node(root: &std::path::Path, name: &str, id: &str, label: &str, phys: &str) {
    let p = root.join("class/hidraw").join(name).join("device");
    fs::create_dir_all(&p).unwrap();
    fs::write(
        p.join("uevent"),
        format!("HID_ID=0003:{id}\nHID_NAME={label}\nHID_PHYS={phys}\nHID_UNIQ=0000000000000000\n"),
    )
    .unwrap();
}
#[test]
fn composite_device_is_deduplicated_with_stable_identity() {
    let t = tempfile::tempdir().unwrap();
    node(
        t.path(),
        "hidraw1",
        "0000046D:00000AF7",
        "Logitech PRO X 2 LIGHTSPEED",
        "usb-port2/input3",
    );
    node(
        t.path(),
        "hidraw4",
        "0000046D:00000AF7",
        "Logitech PRO X 2 LIGHTSPEED",
        "usb-port2/input0",
    );
    let d = discover(t.path());
    assert_eq!(d.len(), 1);
    assert_eq!(d[0].model_id, "pro_x2_gaming_wireless_headset");
    assert_eq!(d[0].kind, "HEADSET");
    assert!(d[0].id.contains("usb-port2"));
    assert_eq!(d[0].battery, None);
}
#[test]
fn unknown_logitech_device_remains_visible() {
    let t = tempfile::tempdir().unwrap();
    node(
        t.path(),
        "hidraw2",
        "0000046D:0000FFFF",
        "Unknown Logitech",
        "usb-port4/input0",
    );
    let d = discover(t.path());
    assert_eq!(d.len(), 1);
    assert_eq!(d[0].name, "Unknown Logitech");
    assert!(!d[0].status.is_empty());
}
#[test]
fn unrelated_vendor_is_not_claimed_as_supported() {
    let t = tempfile::tempdir().unwrap();
    node(
        t.path(),
        "hidraw2",
        "00001532:00000090",
        "Razer",
        "usb-port4/input0",
    );
    assert!(discover(t.path()).is_empty());
}
#[test]
fn missing_fields_do_not_crash_discovery() {
    let t = tempfile::tempdir().unwrap();
    let p = t.path().join("class/hidraw/hidraw2/device");
    fs::create_dir_all(&p).unwrap();
    fs::write(p.join("uevent"), "HID_ID=malformed\n").unwrap();
    assert!(discover(t.path()).is_empty());
}

#[test]
fn control_interface_wins_over_composite_input_nodes_regardless_of_directory_order() {
    let t = tempfile::tempdir().unwrap();
    node(
        t.path(),
        "hidraw1",
        "0000046D:0000C08B",
        "Mouse",
        "usb-port7/input0",
    );
    node(
        t.path(),
        "hidraw8",
        "0000046D:0000C08B",
        "Mouse",
        "usb-port7/input2",
    );
    std::fs::write(
        t.path()
            .join("class/hidraw/hidraw8/device/report_descriptor"),
        [
            6, 0, 255, 0x85, 16, 0x75, 8, 0x95, 6, 0x81, 0, 0x91, 0, 0x85, 17, 0x95, 19, 0x81, 0,
            0x91, 0,
        ],
    )
    .unwrap();
    let devices = discover(t.path());
    assert_eq!(devices.len(), 1);
    assert_eq!(
        devices[0].hid_path.as_deref(),
        Some(std::path::Path::new("/dev/hidraw8"))
    );
    assert!(devices[0].hidpp.as_ref().unwrap().reports.long);
}

#[test]
fn unrelated_report_51_never_outranks_a_real_hidpp_interface() {
    let t = tempfile::tempdir().unwrap();
    node(
        t.path(),
        "hidraw1",
        "0000046D:0000C08B",
        "Mouse",
        "usb-port7/input0",
    );
    node(
        t.path(),
        "hidraw8",
        "0000046D:0000C08B",
        "Mouse",
        "usb-port7/input2",
    );
    fs::write(
        t.path()
            .join("class/hidraw/hidraw1/device/report_descriptor"),
        [0x85, 0x51],
    )
    .unwrap();
    fs::write(
        t.path()
            .join("class/hidraw/hidraw8/device/report_descriptor"),
        [6, 0, 255, 0x85, 16, 0x75, 8, 0x95, 6, 0x81, 0, 0x91, 0],
    )
    .unwrap();
    assert_eq!(
        discover(t.path())[0].hid_path.as_deref(),
        Some(std::path::Path::new("/dev/hidraw8"))
    );
}
