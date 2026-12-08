use logilux::{
    devices::{Device, hidpp_controls::HidppState},
    model::{Assignment, MacroDefinition, Profile},
    protocol::Snapshot,
    support::render_report,
};
fn device() -> Device {
    Device {
        id: "PRIVATE-ID".into(),
        model_id: "pro_x2_gaming_wireless_headset".into(),
        name: "PRIVATE-NAME".into(),
        kind: "HEADSET".into(),
        usb_id: "046D:0AF7".into(),
        hid_path: Some("/home/PRIVATE/hidraw".into()),
        capabilities: vec!["PRIVATE-CAP".into()],
        status: "PRIVATE-STATUS".into(),
        battery: None,
        hidpp: None,
    }
}
#[test]
fn useful_structured_metadata_never_includes_free_form_private_values() {
    let mut s = Snapshot::default();
    s.devices.push(device());
    let mut p = Profile::new("PRIVATE-PROFILE").unwrap();
    p.application = Some("/home/PRIVATE/app".into());
    p.bindings
        .insert(57, Assignment::Text("PRIVATE-TEXT".into()));
    s.profiles.push(p);
    s.macros.push(MacroDefinition::new("PRIVATE-MACRO"));
    s.diagnostics
        .push("PRIVATE-DIAGNOSTIC /home/PRIVATE".into());
    s.voice.input = "PRIVATE-INPUT".into();
    s.voice.output = "PRIVATE-OUTPUT".into();
    s.voice.error = Some("PRIVATE-ERROR".into());
    s.voice.phase = "Processing".into();
    s.voice.peak = f32::NAN;
    s.hidpp_states.insert(
        "PRIVATE-ID".into(),
        HidppState {
            identity: Some("PRIVATE-SERIAL".into()),
            name: Some("PRIVATE-FRIENDLY".into()),
            diagnostics: vec!["PRIVATE-HID".into()],
            ..Default::default()
        },
    );
    let text = render_report(&s, true);
    assert!(!text.contains("PRIVATE"));
    assert!(!text.contains("/home/"));
    let j: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(j["application"]["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(j["devices"][0]["model"], "PRO X 2 LIGHTSPEED");
    assert_eq!(j["devices"][0]["usb_id"], "046d:0af7");
    assert_eq!(j["devices"][0]["probed"]["identity"], true);
    assert_eq!(j["inventory"]["profiles"], 1);
    assert_eq!(j["microphone"]["running"], true);
    assert_eq!(j["microphone"]["error_present"], true);
}
#[test]
fn unknown_model_usb_and_kind_are_not_echoed() {
    let mut s = Snapshot::default();
    let mut d = device();
    d.model_id = "PRIVATE-MODEL".into();
    d.kind = "PRIVATE-KIND".into();
    d.usb_id = "PRIVATE-USB".into();
    s.devices.push(d);
    let text = render_report(&s, false);
    assert!(!text.contains("PRIVATE"));
    let j: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(j["devices"][0]["model"], "Unlisted device");
    assert_eq!(j["devices"][0]["kind"], "UNKNOWN");
    assert!(j["devices"][0]["usb_id"].is_null());
    assert_eq!(j["service"]["connected"], false);
    assert_eq!(j["service"]["snapshot"], "last_received_may_be_stale");
}
#[test]
fn report_has_bounded_device_list_and_deterministic_output() {
    let s = Snapshot {
        devices: vec![device(); 1000],
        ..Default::default()
    };
    let text = render_report(&s, true);
    let j: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(j["devices"].as_array().unwrap().len(), 64);
    assert_eq!(j["inventory"]["devices"], 1000);
    assert_eq!(j["inventory"]["devices_truncated"], true);
    assert!(text.len() < 65536);
    assert_eq!(text, render_report(&s, true));
}
