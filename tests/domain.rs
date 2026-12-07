use logilux::model::*;

#[test]
fn profile_rejects_empty_name() {
    assert!(Profile::new("  ").is_err());
}
#[test]
fn profile_rejects_long_name() {
    assert!(Profile::new(&"a".repeat(81)).is_err());
}
#[test]
fn profile_trims_name() {
    assert_eq!(Profile::new("  Desktop  ").unwrap().name, "Desktop");
}
#[test]
fn dpi_rejects_zero_and_empty() {
    let mut s = DeviceSettings {
        dpi: vec![0],
        ..Default::default()
    };
    assert!(s.validate().is_err());
    s.dpi.clear();
    assert!(s.validate().is_err());
}
#[test]
fn dpi_rejects_out_of_range() {
    let s = DeviceSettings {
        dpi: vec![49, 44001],
        ..Default::default()
    };
    assert!(s.validate().is_err());
}
#[test]
fn dpi_selection_must_exist() {
    let s = DeviceSettings {
        active_dpi: 10,
        ..Default::default()
    };
    assert!(s.validate().is_err());
}
#[test]
fn report_rate_is_validated() {
    let s = DeviceSettings {
        report_rate: 777,
        ..Default::default()
    };
    assert!(s.validate().is_err());
}

#[test]
fn every_legacy_hidpp_report_period_can_be_saved() {
    for hz in [125, 142, 166, 200, 250, 333, 500, 1000] {
        let s = DeviceSettings {
            report_rate: hz,
            ..Default::default()
        };
        assert!(s.validate().is_ok(), "{hz} Hz");
    }
}
#[test]
fn equalizer_rejects_non_finite() {
    let mut s = DeviceSettings::default();
    s.eq[3] = f32::NAN;
    assert!(s.validate().is_err());
}
#[test]
fn equalizer_rejects_excess_gain() {
    let mut s = DeviceSettings::default();
    s.eq[0] = 12.1;
    assert!(s.validate().is_err());
}
#[test]
fn headset_rejects_excess_sidetone() {
    let mut s = DeviceSettings::default();
    s.headset.sidetone = 101;
    assert!(s.validate().is_err());
}
#[test]
fn lighting_rejects_invalid_period() {
    let mut s = DeviceSettings::default();
    s.lighting.period_ms = 0;
    assert!(s.validate().is_err());
}
#[test]
fn nested_profile_settings_are_validated() {
    let mut p = Profile::new("Desktop").unwrap();
    let mut s = DeviceSettings::default();
    s.headset.volume = 200;
    p.devices.insert("headset".into(), s);
    assert!(p.validate().is_err());
}
#[test]
fn profile_rejects_unknown_schema() {
    let mut p = Profile::new("Desktop").unwrap();
    p.schema_version = 999;
    assert!(p.validate().is_err());
}
#[test]
fn macro_rejects_invalid_key_and_delay() {
    let mut m = MacroDefinition::new("Macro");
    m.steps = vec![MacroStep::KeyDown(900)];
    assert!(m.validate().is_err());
    m.steps = vec![MacroStep::Delay(60001)];
    assert!(m.validate().is_err());
}
#[test]
fn macro_rejects_unpaired_release() {
    let mut m = MacroDefinition::new("Macro");
    m.steps = vec![MacroStep::KeyUp(30)];
    assert!(m.validate().is_err());
}
#[test]
fn macro_rejects_zero_repeats() {
    let mut m = MacroDefinition::new("Macro");
    m.steps = vec![MacroStep::KeyDown(30), MacroStep::KeyUp(30)];
    m.mode = RepeatMode::Count(0);
    assert!(m.validate().is_err());
}
#[test]
fn profile_roundtrip_preserves_identity_and_bindings() {
    let mut p = Profile::new("Desktop").unwrap();
    p.devices
        .insert("headset".into(), DeviceSettings::default());
    p.bindings.insert(1, Assignment::Chord(vec![29, 30]));
    let q: Profile = serde_json::from_slice(&serde_json::to_vec(&p).unwrap()).unwrap();
    q.validate().unwrap();
    assert_eq!(p, q);
}
#[test]
fn macro_accepts_open_press_for_runtime_cleanup() {
    let mut m = MacroDefinition::new("Hold");
    m.steps = vec![MacroStep::KeyDown(30), MacroStep::Delay(20)];
    m.validate().unwrap();
}
