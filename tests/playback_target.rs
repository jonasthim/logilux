use logilux::playback::target::OutputTarget;
use serde_json::{Value, json};
fn sink(name: &str, index: u32, serial: &str) -> Value {
    json!({"name":name,"index":index,"description":"Test output","channel_map":"front-left,front-right","properties":{"object.serial":serial,"node.name":name,"media.class":"Audio/Sink"}})
}
fn clients() -> Vec<u8> {
    inventory(
        json!([{"index":72,"driver":"PipeWire","owner_module":"2","properties":{"object.id":"59","object.serial":"72","pipewire.sec.pid":"123","application.process.id":"123"}}]),
    )
}
fn inventory(rows: Value) -> Vec<u8> {
    serde_json::to_vec(&rows).unwrap()
}
#[test]
fn exact_sink_is_pinned_to_serial_and_never_uses_default_or_a_name_only_fallback() {
    let rows = inventory(json!([sink("speakers", 3, "42"), sink("headset", 4, "84")]));
    let target = OutputTarget::from_pactl(&rows, "headset").unwrap();
    assert_eq!(target.name, "headset");
    assert_eq!(target.index, 4);
    assert_eq!(target.serial, 84);
    assert!(OutputTarget::from_pactl(&rows, "missing").is_err());
    assert!(OutputTarget::from_pactl(&rows, "default").is_err());
    let mut broken = sink("headset", 4, "84");
    broken["properties"]
        .as_object_mut()
        .unwrap()
        .remove("object.serial");
    assert!(OutputTarget::from_pactl(&inventory(json!([broken])), "headset").is_err());
}
#[test]
fn output_target_preserves_auxiliary_layout_and_rejects_in_place_map_changes() {
    let mut row = sink("headset", 4, "84");
    row["channel_map"] = json!("aux0,aux1");
    let target = OutputTarget::from_pactl(&inventory(json!([row.clone()])), "headset").unwrap();
    assert_eq!(
        serde_json::to_value(&target).unwrap()["layout"],
        "AuxStereo"
    );
    row["channel_map"] = json!("front-left,front-right");
    assert!(target.require_current(&inventory(json!([row]))).is_err());
}
#[test]
fn unsupported_playback_layouts_fail_before_native_startup_with_the_map() {
    for map in [
        "mono",
        "aux0",
        "aux1,aux0",
        "front-left,front-right,rear-left,rear-right",
        "",
    ] {
        let mut row = sink("headset", 4, "84");
        row["channel_map"] = json!(map);
        let error = OutputTarget::from_pactl(&inventory(json!([row])), "headset")
            .expect_err("unsupported layouts must fail before spawning a helper")
            .to_string();
        assert!(
            error.contains("channel layout") && error.contains(map),
            "{error}"
        );
    }
}
#[test]
fn output_inventory_rejects_a_sample_channel_count_that_disagrees_with_its_map() {
    let mut row = sink("headset", 4, "84");
    row["sample_specification"] = json!("float32le 8ch 48000Hz");
    assert!(OutputTarget::from_pactl(&inventory(json!([row])), "headset").is_err());
}
#[test]
fn duplicate_name_or_serial_and_invalid_indexes_are_rejected() {
    for rows in [
        json!([sink("headset", 4, "84"), sink("headset", 5, "85")]),
        json!([sink("headset", 4, "84"), sink("other", 5, "84")]),
        json!([sink("headset", u32::MAX, "84")]),
    ] {
        assert!(OutputTarget::from_pactl(&inventory(rows), "headset").is_err());
    }
    for serial in ["0", "-1", "+84", " 84", "18446744073709551616", "NaN"] {
        assert!(
            OutputTarget::from_pactl(&inventory(json!([sink("headset", 4, serial)])), "headset")
                .is_err(),
            "{serial}"
        );
    }
}
#[test]
fn logilux_exports_cannot_be_chosen_as_output_targets() {
    let name = "logilux_headphones_0123456789abcdef0123456789abcdef";
    assert!(OutputTarget::from_pactl(&inventory(json!([sink(name, 4, "84")])), name).is_err());
    let mut ordinary = sink("explicit-other-virtual-output", 4, "84");
    ordinary["properties"]["node.virtual"] = json!(true);
    assert!(
        OutputTarget::from_pactl(
            &inventory(json!([ordinary])),
            "explicit-other-virtual-output"
        )
        .is_ok()
    );
}
#[test]
fn playback_properties_disable_retargeting_and_keep_the_exact_serial() {
    let target =
        OutputTarget::from_pactl(&inventory(json!([sink("headset", 4, "84")])), "headset").unwrap();
    let props = target.stream_properties("logilux_playback_test");
    assert_eq!(props["target.object"], "84");
    assert_eq!(props["node.name"], "logilux_playback_test");
    for flag in [
        "node.dont-fallback",
        "node.dont-reconnect",
        "node.dont-move",
    ] {
        assert_eq!(props[flag], true);
    }
    assert_eq!(props["node.follow-default-target"], false);
    assert_eq!(props["object.linger"], false);
}
#[test]
fn startup_requires_the_owning_playback_stream_to_link_to_the_pinned_sink() {
    let target =
        OutputTarget::from_pactl(&inventory(json!([sink("headset", 4, "84")])), "headset").unwrap();
    let own = json!({"index":10,"client":"72","sink":4,"properties":{"node.name":"eq-node","client.id":"59"}});
    assert!(
        target
            .playback_connected(&inventory(json!([own.clone()])), &clients(), "eq-node", 123)
            .unwrap()
    );
    assert!(
        !target
            .playback_connected(&inventory(json!([])), &clients(), "eq-node", 123)
            .unwrap()
    );
    let mut unlinked = own.clone();
    unlinked["sink"] = json!(u32::MAX);
    assert!(
        !target
            .playback_connected(&inventory(json!([unlinked])), &clients(), "eq-node", 123)
            .unwrap()
    );
    let mut wrong = own.clone();
    wrong["sink"] = json!(3);
    assert!(
        target
            .playback_connected(&inventory(json!([wrong])), &clients(), "eq-node", 123)
            .is_err()
    );
    assert!(
        target
            .playback_connected(&inventory(json!([own.clone()])), &clients(), "eq-node", 456)
            .is_err()
    );
    assert!(
        target
            .playback_connected(
                &inventory(json!([own.clone(), own])),
                &clients(),
                "eq-node",
                123
            )
            .is_err()
    );
}
#[test]
fn inventory_bounds_malformed_rows_and_control_characters_fail_safely() {
    for rows in [
        json!({}),
        json!([{"name":"headset","index":4,"properties":[]}]),
        json!(vec![sink("headset", 4, "84"); 257]),
    ] {
        assert!(OutputTarget::from_pactl(&inventory(rows), "headset").is_err());
    }
    assert!(OutputTarget::from_pactl(&vec![b' '; 1048577], "headset").is_err());
    assert!(
        OutputTarget::from_pactl(&inventory(json!([sink("bad\nname", 4, "84")])), "bad\nname")
            .is_err()
    );
}
#[test]
fn same_name_replacement_or_removed_output_cannot_renew_the_original_target() {
    let target =
        OutputTarget::from_pactl(&inventory(json!([sink("headset", 4, "84")])), "headset").unwrap();
    assert!(
        target
            .require_current(&inventory(json!([sink("headset", 4, "84")])))
            .is_ok()
    );
    for changed in [
        json!([sink("headset", 4, "85")]),
        json!([sink("headset", 5, "84")]),
        json!([sink("alternate", 4, "84")]),
        json!([]),
    ] {
        assert!(target.require_current(&inventory(changed)).is_err());
    }
}
#[test]
fn native_pipewire_stream_identity_lives_on_its_client_not_on_the_stream() {
    let target =
        OutputTarget::from_pactl(&inventory(json!([sink("headset", 4, "84")])), "headset").unwrap();
    let stream = json!({"index":73,"client":"72","sink":4,"properties":{"node.name":"eq-node","client.id":"59","object.serial":"73"}});
    assert!(
        target
            .playback_connected(&inventory(json!([stream])), &clients(), "eq-node", 123)
            .unwrap()
    );
}
