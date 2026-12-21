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
fn shared_usb_ids_do_not_assign_the_first_catalogue_model() {
    let root = tempfile::tempdir().unwrap();
    node(
        root.path(),
        "hidraw4",
        "0000046D:0000AAB3",
        "Logitech USB device",
        "usb-port1/input0",
    );
    let devices = discover(root.path());
    let [device] = devices.as_slice() else {
        panic!("expected one device");
    };
    assert_eq!(device.name, "Logitech USB device");
    assert!(device.model_id.is_empty());
    assert_eq!(device.kind, "UNKNOWN");
    assert!(device.capabilities.is_empty());
    assert!(device.status.contains("Shared USB ID"));
}

#[test]
fn receiver_catalogue_identity_requires_the_matching_usb_device() {
    for (pid, parent_pid, expected) in [
        ("c543", "c543", Some("receiver_c543")),
        ("c54f", "c54f", Some("receiver_c54f")),
        ("c547", "c547", Some("receiver_c547")),
        ("c54f", "c547", None),
    ] {
        let root = tempfile::tempdir().unwrap();
        let class = root.path().join("class/hidraw");
        let usb = root.path().join("devices/usb5/5-2");
        let hid = usb.join("5-2:1.2/HID");
        fs::create_dir_all(&hid).unwrap();
        fs::write(usb.join("idVendor"), "046d\n").unwrap();
        fs::write(usb.join("idProduct"), format!("{parent_pid}\n")).unwrap();
        fs::write(
            hid.join("uevent"),
            format!("HID_ID=0003:0000046D:0000{pid}\nHID_NAME=USB Receiver\n"),
        )
        .unwrap();
        fs::create_dir_all(class.join("hidraw4")).unwrap();
        std::os::unix::fs::symlink(&hid, class.join("hidraw4/device")).unwrap();
        let devices = discover(root.path());
        let [device] = devices.as_slice() else {
            panic!("expected one device");
        };
        assert_eq!(device.model_id, expected.unwrap_or_default());
        assert_eq!(
            device.kind,
            if expected.is_some() {
                "RECEIVER"
            } else {
                "UNKNOWN"
            }
        );
        assert!(device.capabilities.is_empty());
    }
    let root = tempfile::tempdir().unwrap();
    node(
        root.path(),
        "hidraw4",
        "0000046D:0000C54F",
        "USB Receiver",
        "usb-port1/input0",
    );
    let devices = discover(root.path());
    assert_eq!(devices[0].kind, "UNKNOWN");
    assert!(devices[0].model_id.is_empty());
}

#[test]
fn racing_models_with_shared_ids_need_a_matching_usb_parent_and_product() {
    for (pid, parent_pid, product, expected) in [
        (
            "c272",
            "c272",
            "Logitech PRO Racing Wheel",
            "pro_racing_wheel",
        ),
        ("c268", "c268", "PRO Racing Wheel", "pro_racing_wheel"),
        (
            "c276",
            "c276",
            "RS50 Base for PlayStation/PC",
            "rs50_base_drive",
        ),
        (
            "c272",
            "c272",
            "Logitech RS50 Base for PlayStation/PC",
            "rs50_base_drive",
        ),
        ("c276", "c276", "RS50 Base for PC", "rs50_base_drive"),
        ("c272", "c272", "RS50 Base for PC", ""),
        ("c276", "c276", "RS50 Base for PC accessory", ""),
        ("c272", "c272", "PRO Racing Wheel accessory", ""),
        ("c272", "c272", "", ""),
        ("c272", "c276", "Logitech RS50 Base for PlayStation/PC", ""),
    ] {
        let root = tempfile::tempdir().unwrap();
        let class = root.path().join("class/hidraw");
        let usb = root.path().join("devices/usb5/5-2");
        let hid = usb.join("5-2:1.0/HID");
        fs::create_dir_all(&hid).unwrap();
        fs::write(usb.join("idVendor"), "046d\n").unwrap();
        fs::write(usb.join("idProduct"), format!("{parent_pid}\n")).unwrap();
        fs::write(usb.join("product"), format!("{product}\n")).unwrap();
        fs::write(
            hid.join("uevent"),
            format!("HID_ID=0003:0000046D:0000{pid}\nHID_NAME=PRO Racing Wheel\n"),
        )
        .unwrap();
        fs::create_dir_all(class.join("hidraw4")).unwrap();
        std::os::unix::fs::symlink(&hid, class.join("hidraw4/device")).unwrap();

        let devices = discover(root.path());
        let [device] = devices.as_slice() else {
            panic!("expected one device");
        };
        assert_eq!(device.model_id, expected, "{pid} {parent_pid} {product:?}");
        assert_eq!(
            device.kind,
            if expected.is_empty() {
                "UNKNOWN"
            } else {
                "STEERING_WHEEL"
            }
        );
        assert_eq!(device.capabilities.is_empty(), expected.is_empty());
        assert!(device.id.ends_with("/5-2"));
    }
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
fn g522_prefers_the_bidirectional_addressed_interface() {
    let root = tempfile::tempdir().unwrap();
    let class = root.path().join("class/hidraw");
    let usb = root.path().join("devices/usb5/5-2");
    fs::create_dir_all(&usb).unwrap();
    fs::write(usb.join("idVendor"), "046d\n").unwrap();
    fs::write(usb.join("idProduct"), "0b18\n").unwrap();
    fs::write(usb.join("product"), "G522 LIGHTSPEED - Wireless Mode\n").unwrap();
    for (number, index, input_only) in [(0, 3, true), (1, 2, false), (2, 3, false)] {
        let interface = usb.join(format!("interface{number}"));
        let hid = interface.join("HID");
        fs::create_dir_all(&hid).unwrap();
        fs::write(interface.join("bInterfaceNumber"), format!("{index:02}\n")).unwrap();
        fs::write(hid.join("uevent"), "HID_ID=0003:0000046D:00000B18\n").unwrap();
        let mut descriptor = vec![0x06, 0xa0, 0xff, 0x85, 0x50, 0x75, 8, 0x95, 63, 0x81, 0];
        if !input_only {
            descriptor.extend([0x91, 0]);
        }
        fs::write(hid.join("report_descriptor"), descriptor).unwrap();
        let entry = class.join(format!("hidraw{number}"));
        fs::create_dir_all(&entry).unwrap();
        std::os::unix::fs::symlink(&hid, entry.join("device")).unwrap();
    }
    let devices = discover(root.path());
    let [device] = devices.as_slice() else {
        panic!("expected one physical headset");
    };
    assert_eq!(device.model_id, "g522");
    assert!(device.supports_centurion_read());
    assert_eq!(
        device.hid_path.as_deref(),
        Some(std::path::Path::new("/dev/hidraw2"))
    );
}

#[test]
fn g522_wired_prefers_the_unique_bidirectional_addressed_interface() {
    let root = tempfile::tempdir().unwrap();
    let class = root.path().join("class/hidraw");
    let usb = root.path().join("devices/usb5/5-2");
    fs::create_dir_all(&usb).unwrap();
    fs::write(usb.join("idVendor"), "046d\n").unwrap();
    fs::write(usb.join("idProduct"), "0b19\n").unwrap();
    fs::write(usb.join("product"), "G522 LIGHTSPEED - Wired Mode\n").unwrap();
    for (number, index, input_only) in [(0, 3, true), (1, 7, false)] {
        let interface = usb.join(format!("interface{number}"));
        let hid = interface.join("HID");
        fs::create_dir_all(&hid).unwrap();
        fs::write(interface.join("bInterfaceNumber"), format!("{index:02}\n")).unwrap();
        fs::write(hid.join("uevent"), "HID_ID=0003:0000046D:00000B19\n").unwrap();
        let mut descriptor = vec![0x06, 0xa0, 0xff, 0x85, 0x50, 0x75, 8, 0x95, 63, 0x81, 0];
        if !input_only {
            descriptor.extend([0x91, 0]);
        }
        fs::write(hid.join("report_descriptor"), descriptor).unwrap();
        let entry = class.join(format!("hidraw{number}"));
        fs::create_dir_all(&entry).unwrap();
        std::os::unix::fs::symlink(&hid, entry.join("device")).unwrap();
    }
    let devices = discover(root.path());
    let [device] = devices.as_slice() else {
        panic!("expected one physical headset");
    };
    assert_eq!(device.model_id, "g522");
    assert!(device.supports_centurion_read());
    assert_eq!(
        device.hid_path.as_deref(),
        Some(std::path::Path::new("/dev/hidraw1"))
    );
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

fn video_usb(
    root: &std::path::Path,
    port: &str,
    vid: &str,
    pid: &str,
    serial: &str,
    names: &[&str],
) -> std::path::PathBuf {
    let usb = root.join("devices/pci0000:00/0000:00:14.0/usb5").join(port);
    let interface = usb.join(format!("{port}:1.0"));
    fs::create_dir_all(&interface).unwrap();
    for (name, value) in [
        ("idVendor", vid),
        ("idProduct", pid),
        ("serial", serial),
        ("product", "BRIO 4K Stream Edition"),
    ] {
        fs::write(usb.join(name), value).unwrap();
    }
    for name in names {
        let entry = root.join("class/video4linux").join(name);
        fs::create_dir_all(&entry).unwrap();
        std::os::unix::fs::symlink(&interface, entry.join("device")).unwrap();
    }
    usb
}

#[test]
fn video_only_brio_is_visible_without_any_hidraw_directory() {
    let t = tempfile::tempdir().unwrap();
    video_usb(
        t.path(),
        "5-2",
        "046d",
        "086b",
        "BRIO-A",
        &["video4", "video5"],
    );
    let d = discover(t.path());
    assert_eq!(
        d.len(),
        1,
        "video interfaces must discover a camera independently of HID"
    );
    assert_eq!(d[0].usb_id, "046d:086b");
    assert_eq!(d[0].model_id, "4kpro");
    assert_eq!(d[0].kind, "CAMERA");
    assert!(d[0].id.starts_with("046d:086b:usb-path:"));
    assert!(d[0].id.ends_with("5-2"));
    assert_eq!(d[0].hid_path, None);
}

#[test]
fn same_model_cameras_remain_distinct_even_with_missing_or_duplicate_serials() {
    for (first, second) in [
        ("BRIO-A", "BRIO-B"),
        ("", "00000000"),
        ("duplicate", "duplicate"),
    ] {
        let t = tempfile::tempdir().unwrap();
        video_usb(
            t.path(),
            "5-2",
            "046d",
            "086b",
            first,
            &["video4", "video5"],
        );
        video_usb(
            t.path(),
            "5-3",
            "046d",
            "086b",
            second,
            &["video6", "video7"],
        );
        let d = discover(t.path());
        assert_eq!(d.len(), 2, "serials {first:?}, {second:?}");
        assert_ne!(d[0].id, d[1].id);
        assert_eq!(discover(t.path()), d);
    }
}

#[test]
fn hid_and_video_for_the_same_usb_camera_join_on_the_same_physical_identity() {
    let t = tempfile::tempdir().unwrap();
    let usb = video_usb(
        t.path(),
        "5-2",
        "046d",
        "086b",
        "BRIO-A",
        &["video4", "video5"],
    );
    let hid = usb.join("5-2:1.2/0003:046D:086B.0001");
    fs::create_dir_all(&hid).unwrap();
    fs::write(hid.join("uevent"), "HID_ID=0003:0000046D:0000086B\nHID_NAME=BRIO\nHID_UNIQ=BRIO-A\nHID_PHYS=usb-controller-port/input0\n").unwrap();
    let entry = t.path().join("class/hidraw/hidraw4");
    fs::create_dir_all(&entry).unwrap();
    std::os::unix::fs::symlink(&hid, entry.join("device")).unwrap();
    let d = discover(t.path());
    assert_eq!(d.len(), 1);
    assert!(d[0].id.starts_with("046d:086b:usb-path:"));
    assert!(d[0].id.ends_with("5-2"));
    assert_eq!(
        d[0].hid_path.as_deref(),
        Some(std::path::Path::new("/dev/hidraw4"))
    );
}

#[test]
fn unknown_logitech_video_is_a_camera_but_unrelated_video_is_not_claimed() {
    let t = tempfile::tempdir().unwrap();
    video_usb(t.path(), "5-2", "046d", "ffff", "A", &["video4"]);
    video_usb(t.path(), "5-3", "1234", "5678", "B", &["video6"]);
    let d = discover(t.path());
    assert_eq!(d.len(), 1);
    assert_eq!(d[0].kind, "CAMERA");
    assert_eq!(d[0].model_id, "");
}

#[test]
fn duplicate_serial_hid_video_cameras_do_not_steal_each_others_hid_interface() {
    let t = tempfile::tempdir().unwrap();
    for (port, video, hidname) in [("5-2", "video4", "hidraw4"), ("5-3", "video6", "hidraw6")] {
        let usb = video_usb(t.path(), port, "046d", "086b", "duplicate", &[video]);
        let hid = usb.join(format!("{port}:1.2/hid"));
        fs::create_dir_all(&hid).unwrap();
        fs::write(
            hid.join("uevent"),
            "HID_ID=0003:0000046D:0000086B\nHID_UNIQ=duplicate\n",
        )
        .unwrap();
        let entry = t.path().join("class/hidraw").join(hidname);
        fs::create_dir_all(&entry).unwrap();
        std::os::unix::fs::symlink(&hid, entry.join("device")).unwrap();
    }
    let d = discover(t.path());
    assert_eq!(d.len(), 2);
    for (port, hid) in [("5-2", "/dev/hidraw4"), ("5-3", "/dev/hidraw6")] {
        let camera = d
            .iter()
            .find(|d| d.id.ends_with(port))
            .expect("ambiguous serial must use physical identity");
        assert_eq!(camera.hid_path.as_deref(), Some(std::path::Path::new(hid)));
    }
}

#[test]
fn video_node_renumbering_keeps_no_serial_camera_identity_and_malformed_usb_is_ignored() {
    let t = tempfile::tempdir().unwrap();
    video_usb(t.path(), "5-2", "046D", "086B", "00000", &["video4"]);
    video_usb(t.path(), "5-3", "malformed", "086b", "", &["video6"]);
    let before = discover(t.path());
    assert_eq!(before.len(), 1);
    fs::rename(
        t.path().join("class/video4linux/video4"),
        t.path().join("class/video4linux/video42"),
    )
    .unwrap();
    assert_eq!(before, discover(t.path()));
}

#[test]
fn video_serial_cannot_overwrite_another_units_hid_identity_even_without_its_video_node() {
    for first_has_video in [true, false] {
        let t = tempfile::tempdir().unwrap();
        let usb = video_usb(t.path(), "5-2", "046d", "086b", "A", &["video4"]);
        if !first_has_video {
            fs::remove_dir_all(t.path().join("class/video4linux/video4")).unwrap();
        }
        let hid = usb.join("5-2:1.2/hid");
        fs::create_dir_all(&hid).unwrap();
        fs::write(
            hid.join("uevent"),
            "HID_ID=0003:0000046D:0000086B\nHID_UNIQ=X\n",
        )
        .unwrap();
        let entry = t.path().join("class/hidraw/hidraw4");
        fs::create_dir_all(&entry).unwrap();
        std::os::unix::fs::symlink(&hid, entry.join("device")).unwrap();
        video_usb(t.path(), "5-3", "046d", "086b", "X", &["video6"]);
        let d = discover(t.path());
        assert_eq!(
            d.len(),
            2,
            "cross-source identity collision, first_has_video={first_has_video}"
        );
        assert_ne!(d[0].id, d[1].id);
        assert_eq!(d.iter().filter(|d| d.hid_path.is_some()).count(), 1);
    }
}

#[test]
fn video_join_preserves_descriptor_scored_hid_control_interface_and_address() {
    let t = tempfile::tempdir().unwrap();
    let usb = video_usb(t.path(), "5-2", "046d", "086b", "BRIO-A", &["video4"]);
    fs::remove_dir_all(t.path().join("class/video4linux")).unwrap();
    for (name, reports) in [("hidraw1", false), ("hidraw8", true)] {
        let hid = usb.join(format!("5-2:1.2/{name}"));
        fs::create_dir_all(&hid).unwrap();
        fs::write(
            hid.join("uevent"),
            "HID_ID=0003:0000046D:0000086B\nHID_UNIQ=BRIO-A\n",
        )
        .unwrap();
        if reports {
            fs::write(
                hid.join("report_descriptor"),
                [6, 0, 255, 0x85, 16, 0x75, 8, 0x95, 6, 0x81, 0, 0x91, 0],
            )
            .unwrap();
        }
        let entry = t.path().join("class/hidraw").join(name);
        fs::create_dir_all(&entry).unwrap();
        std::os::unix::fs::symlink(&hid, entry.join("device")).unwrap();
    }
    let before = discover(t.path()).remove(0);
    assert!(before.hidpp.is_some());
    let entry = t.path().join("class/video4linux/video4");
    fs::create_dir_all(&entry).unwrap();
    std::os::unix::fs::symlink(usb.join("5-2:1.0"), entry.join("device")).unwrap();
    let after = discover(t.path()).remove(0);
    assert_eq!(after.id, before.id);
    assert_eq!(after.hid_path, before.hid_path);
    assert_eq!(after.hidpp, before.hidpp);
}

#[test]
fn camera_identity_never_transfers_when_a_duplicate_serial_unit_attaches_or_disconnects() {
    for first_has_hid in [false, true] {
        let t = tempfile::tempdir().unwrap();
        let add_hid = |usb: &std::path::Path, name: &str| {
            let hid = usb.join(format!("hid/{name}"));
            fs::create_dir_all(&hid).unwrap();
            fs::write(
                hid.join("uevent"),
                "HID_ID=0003:0000046D:0000086B\nHID_UNIQ=S\n",
            )
            .unwrap();
            let entry = t.path().join("class/hidraw").join(name);
            fs::create_dir_all(&entry).unwrap();
            std::os::unix::fs::symlink(&hid, entry.join("device")).unwrap();
        };
        let first = video_usb(t.path(), "5-3", "046d", "086b", "S", &["video6"]);
        if first_has_hid {
            add_hid(&first, "hidraw6");
        }
        let original_id = discover(t.path()).remove(0).id;
        let second = video_usb(t.path(), "5-2", "046d", "086b", "S", &["video4"]);
        add_hid(&second, "hidraw4");
        let both = discover(t.path());
        assert_eq!(both.len(), 2);
        let retained = both
            .iter()
            .find(|d| d.id == original_id)
            .expect("first camera ID must stay stable after attach");
        assert_eq!(
            retained.hid_path.as_deref(),
            first_has_hid.then(|| std::path::Path::new("/dev/hidraw6")),
            "first camera's ID cannot transfer to the second camera"
        );
        let second_id = both
            .iter()
            .find(|d| d.hid_path.as_deref() == Some(std::path::Path::new("/dev/hidraw4")))
            .unwrap()
            .id
            .clone();
        assert_ne!(original_id, second_id);
        fs::remove_dir_all(t.path().join("class/video4linux/video4")).unwrap();
        fs::remove_dir_all(t.path().join("class/hidraw/hidraw4")).unwrap();
        let remaining = discover(t.path());
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].id, original_id);
        assert_ne!(
            remaining[0].id, second_id,
            "disconnected unit's identity must not transfer"
        );
    }
}
