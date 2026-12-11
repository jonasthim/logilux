use logilux::{
    model::{Assignment, DeviceSettings, PROFILE_SCHEMA, Profile},
    recovery::{draft_export, edited_copy},
    store::Store,
};
#[test]
fn draft_backup_imports_beside_original_with_current_edits() {
    let t = tempfile::tempdir().unwrap();
    let mut store = Store::open(&t.path().join("profiles.db")).unwrap();
    let original = store
        .save_profile(&Profile::new("Desktop").unwrap(), 0)
        .unwrap();
    let mut draft = original.clone();
    draft
        .devices
        .insert("headset".into(), DeviceSettings::default());
    draft.devices.get_mut("headset").unwrap().headset.volume = 42;
    draft
        .bindings
        .insert(57, Assignment::Text("unsaved text".into()));
    draft.persistent = true;
    let before = draft.clone();
    let json = draft_export(&draft).unwrap();
    let recovered = store.import_profile(json.as_bytes()).unwrap();
    assert_ne!(recovered.id, original.id);
    assert_eq!(recovered.schema_version, PROFILE_SCHEMA);
    assert!(recovered.name.ends_with(" recovery"));
    assert!(!recovered.persistent);
    assert_eq!(recovered.devices, draft.devices);
    assert_eq!(recovered.bindings, draft.bindings);
    assert_eq!(store.profile(original.id).unwrap(), original);
    assert_eq!(draft, before);
    assert_eq!(store.profiles().unwrap().len(), 2);
}
#[test]
fn edited_copy_resets_identity_and_keeps_settings_with_unicode_name_bounds() {
    let mut draft = Profile::new(&"å".repeat(80)).unwrap();
    draft.revision = 7;
    draft.persistent = true;
    draft.application = Some("/fixture/game".into());
    draft.follow_wheel_range = true;
    draft.devices.entry("wheel".into()).or_default().wheel_range = Some(540);
    let copy = edited_copy(&draft, "Gaming copy").unwrap();
    assert_ne!(copy.id, draft.id);
    assert_eq!(copy.revision, 0);
    assert!(!copy.persistent);
    assert!(!copy.follow_wheel_range);
    assert_eq!(copy.application, draft.application);
    assert_eq!(copy.devices, draft.devices);
    assert_eq!(copy.name, "Gaming copy");
    let recovered: Profile = serde_json::from_str(&draft_export(&draft).unwrap()).unwrap();
    assert_eq!(recovered.name.chars().count(), 80);
    assert!(!recovered.follow_wheel_range);
    assert_eq!(recovered.application, draft.application);
    assert_eq!(recovered.devices, draft.devices);
    recovered.validate().unwrap();
}
#[test]
fn invalid_or_oversized_backups_fail_without_changing_the_source() {
    let mut draft = Profile::new("Large").unwrap();
    for key in 1..=140 {
        draft
            .bindings
            .insert(key, Assignment::Text("x".repeat(8192)));
    }
    draft.validate().unwrap();
    let before = draft.clone();
    assert!(draft_export(&draft).is_err());
    assert_eq!(draft, before);
    draft.name.clear();
    assert!(draft_export(&draft).is_err());
    assert!(edited_copy(&draft, "New").is_err());
}

#[test]
fn edited_copy_recovers_work_after_a_real_optimistic_revision_conflict() {
    let t = tempfile::tempdir().unwrap();
    let mut store = Store::open(&t.path().join("profiles.db")).unwrap();
    let original = store
        .save_profile(&Profile::new("Desktop").unwrap(), 0)
        .unwrap();
    let mut stale = original.clone();
    stale.name = "My unsaved edits".into();
    let mut remote = original.clone();
    remote.name = "Changed elsewhere".into();
    let latest = store.save_profile(&remote, original.revision).unwrap();
    assert!(matches!(
        store.save_profile(&stale, original.revision),
        Err(logilux::store::StoreError::Conflict)
    ));
    let copy = edited_copy(&stale, "Recovered copy").unwrap();
    let saved = store.save_profile(&copy, 0).unwrap();
    assert_eq!(saved.name, "Recovered copy");
    assert_ne!(saved.id, original.id);
    assert_eq!(store.profile(original.id).unwrap(), latest);
    assert_eq!(stale.name, "My unsaved edits");
}
