use logilux::audio::parse_sinks;

#[test]
fn microphone_inventory_distinguishes_monitors_and_our_virtual_source() {
    let rows = logilux::audio::parse_sources(br#"[{"name":"real-mic","description":"Headset"},{"name":"output.monitor"},{"name":"logilux_microphone_test"}]"#).unwrap();
    assert_eq!(rows.len(), 3);
    assert!(!rows[0].monitor && !rows[0].processed);
    assert!(rows[1].monitor);
    assert!(rows[2].processed);
    assert!(logilux::audio::parse_sources(br#"[{}]"#).is_err());
}
#[test]
fn audio_inventory_reads_actual_channel_values() {
    let data=br#"[{"name":"alsa_output.usb-Logitech","description":"PRO X 2","mute":false,"volume":{"front-left":{"value_percent":"70%"},"front-right":{"value_percent":"80%"}}}]"#;
    let sinks = parse_sinks(data).unwrap();
    assert_eq!(sinks.len(), 1);
    assert_eq!(sinks[0].name, "alsa_output.usb-Logitech");
    assert_eq!(sinks[0].volume, 75);
    assert!(!sinks[0].muted);
}
#[test]
fn malformed_audio_output_is_not_empty_success() {
    assert!(parse_sinks(b"not json").is_err());
    assert!(parse_sinks(br#"{}"#).is_err());
}

#[test]
fn prototype_and_logilux_outputs_cannot_be_selected_as_raw_microphones() {
    let rows=logilux::audio::parse_sources(br#"[{"name":"ghub_linux_microphone_old"},{"name":"logilux_microphone_new"},{"name":"ordinary-input"}]"#).unwrap();
    assert!(
        rows[0].processed,
        "prototype output exposed as raw capture input"
    );
    assert!(rows[1].processed);
    assert!(!rows[2].processed);
}
