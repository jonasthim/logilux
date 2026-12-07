use ghub_linux::audio::parse_sinks;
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
