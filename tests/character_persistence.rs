use logilux::{
    dsp::VoiceConfig,
    model::{DeviceSettings, Profile},
    store::Store,
};

fn character_profile(name: &str, character: &str) -> serde_json::Value {
    let mut p = Profile::new(name).unwrap();
    p.devices
        .insert("headset".into(), DeviceSettings::default());
    let mut value = serde_json::to_value(p).unwrap();
    value["devices"]["headset"]["voice"]["character"] = character.into();
    value
}
#[test]
fn default_character_is_omitted_and_missing_field_means_off() {
    let value = serde_json::to_value(VoiceConfig::default()).unwrap();
    assert!(value.get("character").is_none());
    let restored: VoiceConfig = serde_json::from_value(value.clone()).unwrap();
    assert_eq!(serde_json::to_value(restored).unwrap(), value);
    let mut explicit = value.clone();
    explicit["character"] = "off".into();
    let restored: VoiceConfig = serde_json::from_value(explicit).unwrap();
    assert_eq!(serde_json::to_value(restored).unwrap(), value);
}
#[test]
fn character_choice_survives_real_save_reopen_export_and_import() {
    let t = tempfile::tempdir().unwrap();
    let path = t.path().join("profiles.sqlite3");
    let input = character_profile("Character demo", "chipmunk");
    let profile: Profile = serde_json::from_value(input).unwrap();
    let mut store = Store::open(&path).unwrap();
    let saved = store.save_profile(&profile, 0).unwrap();
    assert_eq!(
        serde_json::to_value(&saved).unwrap()["devices"]["headset"]["voice"]["character"],
        "chipmunk"
    );
    drop(store);
    let store = Store::open(&path).unwrap();
    let exported = store.export_profile(saved.id).unwrap();
    let mut imported = Store::open(&t.path().join("import.sqlite3")).unwrap();
    let restored = imported.import_profile(&exported).unwrap();
    assert_eq!(
        serde_json::to_value(&restored).unwrap()["devices"]["headset"]["voice"]["character"],
        "chipmunk"
    );
    assert_eq!(restored.id, saved.id);
}
#[test]
fn unknown_character_is_rejected_without_changing_saved_profiles() {
    let t = tempfile::tempdir().unwrap();
    let mut store = Store::open(&t.path().join("profiles.sqlite3")).unwrap();
    let before = store
        .save_profile(&Profile::new("Keep me").unwrap(), 0)
        .unwrap();
    let invalid = character_profile("Invalid", "unknown_character");
    assert!(
        store
            .import_profile(invalid.to_string().as_bytes())
            .is_err()
    );
    assert_eq!(store.profiles().unwrap(), vec![before]);
}
