use logilux::{model::*, store::*};
use tempfile::tempdir;

#[test]
fn new_database_is_empty_then_profile_survives_reopen() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("profiles.db");
    let mut store = Store::open(&path).unwrap();
    assert!(store.profiles().unwrap().is_empty());
    let mut p = Profile::new("Desktop").unwrap();
    p.devices
        .insert("headset".into(), DeviceSettings::default());
    let saved = store.save_profile(&p, 0).unwrap();
    assert_eq!(saved.revision, 1);
    store.select_profile(saved.id).unwrap();
    drop(store);
    let reopened = Store::open(&path).unwrap();
    assert_eq!(reopened.profiles().unwrap(), vec![saved.clone()]);
    assert_eq!(reopened.selected_profile().unwrap(), Some(saved.id));
}
#[test]
fn stale_save_preserves_current_data() {
    let mut s = Store::open(std::path::Path::new(":memory:")).unwrap();
    let p = Profile::new("Original").unwrap();
    let mut saved = s.save_profile(&p, 0).unwrap();
    saved.name = "Renamed".into();
    let current = s.save_profile(&saved, 1).unwrap();
    assert_eq!(current.revision, 2);
    assert!(matches!(s.save_profile(&p, 0), Err(StoreError::Conflict)));
    assert_eq!(s.profile(p.id).unwrap().name, "Renamed");
}
#[test]
fn invalid_import_does_not_change_database() {
    let mut s = Store::open(std::path::Path::new(":memory:")).unwrap();
    let p = s
        .save_profile(&Profile::new("Desktop").unwrap(), 0)
        .unwrap();
    let mut bad = p.clone();
    bad.schema_version = 100;
    assert!(
        s.import_profile(&serde_json::to_vec(&bad).unwrap())
            .is_err()
    );
    assert!(s.import_profile(b"not json").is_err());
    assert_eq!(s.profiles().unwrap(), vec![p]);
}
#[test]
fn import_export_preserves_uuid_but_does_not_overwrite_existing() {
    let mut a = Store::open(std::path::Path::new(":memory:")).unwrap();
    let p = a
        .save_profile(&Profile::new("Desktop").unwrap(), 0)
        .unwrap();
    let bytes = a.export_profile(p.id).unwrap();
    let mut b = Store::open(std::path::Path::new(":memory:")).unwrap();
    let q = b.import_profile(&bytes).unwrap();
    assert_eq!(p.id, q.id);
    assert_eq!(q.revision, 1);
    assert!(b.import_profile(&bytes).is_err());
    assert_eq!(b.profiles().unwrap().len(), 1);
}
#[test]
fn deleting_selected_profile_clears_selection() {
    let mut s = Store::open(std::path::Path::new(":memory:")).unwrap();
    let p = s
        .save_profile(&Profile::new("Desktop").unwrap(), 0)
        .unwrap();
    s.select_profile(p.id).unwrap();
    s.delete_profile(p.id).unwrap();
    assert_eq!(s.selected_profile().unwrap(), None);
    assert!(s.profiles().unwrap().is_empty());
}
#[test]
fn macro_survives_reopen_and_invalid_replacement_does_not() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("profiles.db");
    let mut s = Store::open(&path).unwrap();
    let mut m = MacroDefinition::new("Jump");
    m.steps = vec![MacroStep::KeyDown(57), MacroStep::KeyUp(57)];
    s.save_macro(&m).unwrap();
    let mut bad = m.clone();
    bad.steps = vec![MacroStep::KeyUp(57)];
    assert!(s.save_macro(&bad).is_err());
    drop(s);
    let mut s = Store::open(&path).unwrap();
    m.revision = 1;
    assert_eq!(s.macros().unwrap(), vec![m.clone()]);
    s.delete_macro(m.id).unwrap();
    assert!(s.macros().unwrap().is_empty());
}
#[test]
fn assigned_macro_and_profile_survive_a_refused_deletion() {
    let mut store = Store::open(std::path::Path::new(":memory:")).unwrap();
    let mut definition = MacroDefinition::new("Jump");
    definition.steps = vec![MacroStep::Delay(25)];
    store.save_macro(&definition).unwrap();
    let mut profile = Profile::new("Game").unwrap();
    profile.schema_version = PROFILE_SCHEMA - 1;
    profile
        .bindings
        .insert(30, Assignment::Macro(definition.id));
    let profile = store
        .import_profile(&serde_json::to_vec(&profile).unwrap())
        .unwrap();
    let macro_before = store.macros().unwrap();
    assert!(matches!(
        store.delete_macro(definition.id),
        Err(StoreError::MacroAssigned(name)) if name == "Game"
    ));
    assert_eq!(store.macros().unwrap(), macro_before);
    assert_eq!(store.profile(profile.id).unwrap(), profile);

    let mut updated = profile;
    updated.bindings.remove(&30);
    let revision = updated.revision;
    let saved = store.save_profile(&updated, revision).unwrap();
    store.delete_macro(definition.id).unwrap();
    assert!(store.macros().unwrap().is_empty());
    assert_eq!(store.profile(saved.id).unwrap(), saved);
}

#[test]
fn missing_imported_macro_reference_does_not_change_not_found() {
    let mut store = Store::open(std::path::Path::new(":memory:")).unwrap();
    let mut profile = Profile::new("Portable").unwrap();
    let missing_macro = uuid::Uuid::new_v4();
    profile
        .bindings
        .insert(30, Assignment::Macro(missing_macro));
    let imported = store
        .import_profile(&serde_json::to_vec(&profile).unwrap())
        .unwrap();
    assert!(matches!(
        store.delete_macro(missing_macro),
        Err(StoreError::NotFound)
    ));
    assert_eq!(store.profile(imported.id).unwrap(), imported);
}

#[test]
fn rejects_future_database_without_downgrade() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("profiles.db");
    let c = rusqlite::Connection::open(&path).unwrap();
    c.pragma_update(None, "user_version", 999).unwrap();
    drop(c);
    assert!(Store::open(&path).is_err());
    let c = rusqlite::Connection::open(path).unwrap();
    assert_eq!(
        c.query_row("PRAGMA user_version", [], |r| r.get::<_, u32>(0))
            .unwrap(),
        999
    );
}
#[test]
fn cannot_select_missing_profile() {
    let mut s = Store::open(std::path::Path::new(":memory:")).unwrap();
    assert!(s.select_profile(uuid::Uuid::new_v4()).is_err());
}

#[test]
fn stale_macro_edit_cannot_overwrite_saved_work() {
    let mut store = Store::open(std::path::Path::new(":memory:")).unwrap();
    let mut original = MacroDefinition::new("Original");
    original.steps = vec![MacroStep::Delay(1)];
    store.save_macro(&original).unwrap();
    let mut current = store.macros().unwrap().remove(0);
    assert_eq!(current.revision, 1);
    current.name = "Updated elsewhere".into();
    store.save_macro(&current).unwrap();
    assert!(matches!(
        store.save_macro(&original),
        Err(StoreError::Conflict)
    ));
    assert_eq!(store.macros().unwrap()[0].name, "Updated elsewhere");
}
#[test]
fn aggregate_capacity_rejection_preserves_saved_data() {
    let mut store = Store::open(std::path::Path::new(":memory:")).unwrap();
    let mut rejected = false;
    for i in 0..12 {
        let before = store.macros().unwrap();
        let mut m = MacroDefinition::new(&format!("Large {i}"));
        m.steps = vec![MacroStep::Text("a".repeat(8192)); 100];
        if store.save_macro(&m).is_err() {
            assert_eq!(store.macros().unwrap(), before);
            rejected = true;
            break;
        }
    }
    assert!(rejected, "database must stay within the response capacity");
}

#[test]
fn large_accepted_profile_can_reimport_its_own_export() {
    let mut store = Store::open(std::path::Path::new(":memory:")).unwrap();
    let mut profile = Profile::new("Large backup").unwrap();
    for i in 0..256 {
        let settings = DeviceSettings {
            camera: (0..128).map(|key| (u32::MAX - key, i32::MAX)).collect(),
            ..Default::default()
        };
        profile
            .devices
            .insert(format!("{i:03}-{}", "x".repeat(499)), settings);
    }
    let saved = store.save_profile(&profile, 0).unwrap();
    let exported = store.export_profile(saved.id).unwrap();
    let mut target = Store::open(std::path::Path::new(":memory:")).unwrap();
    assert_eq!(target.import_profile(&exported).unwrap(), saved);
}

#[test]
fn duplicate_profile_copies_settings_with_independent_identity() {
    let mut store = Store::open(std::path::Path::new(":memory:")).unwrap();
    let mut source = Profile::new("Desktop").unwrap();
    source.devices.insert(
        "headset".into(),
        DeviceSettings {
            onboard_eq: Some([1, 2, 3, 4, 5]),
            ..Default::default()
        },
    );
    source
        .bindings
        .insert(57, Assignment::Macro(uuid::Uuid::new_v4()));
    let source = store.save_profile(&source, 0).unwrap();
    store.select_profile(source.id).unwrap();
    let mut copy = store.duplicate_profile(source.id, "  Game copy  ").unwrap();
    assert_ne!(copy.id, source.id);
    assert_eq!(copy.revision, 1);
    assert_eq!(copy.name, "Game copy");
    assert_eq!(copy.devices, source.devices);
    assert_eq!(copy.bindings, source.bindings);
    assert_eq!(store.selected_profile().unwrap(), Some(source.id));
    copy.devices.get_mut("headset").unwrap().onboard_eq = Some([0; 5]);
    store.save_profile(&copy, 1).unwrap();
    assert_eq!(store.profile(source.id).unwrap(), source);
}
#[test]
fn duplicate_profile_rejects_missing_source_and_invalid_name() {
    let mut store = Store::open(std::path::Path::new(":memory:")).unwrap();
    let profile = store
        .save_profile(&Profile::new("Desktop").unwrap(), 0)
        .unwrap();
    assert!(store.duplicate_profile(profile.id, " ").is_err());
    assert!(
        store
            .duplicate_profile(uuid::Uuid::new_v4(), "Copy")
            .is_err()
    );
    assert_eq!(store.profiles().unwrap(), vec![profile]);
}

#[test]
fn persistent_override_follows_active_id_and_release_keeps_selection() {
    let t = tempdir().unwrap();
    let path = t.path().join("profiles.db");
    let mut store = Store::open(&path).unwrap();
    let a = store.save_profile(&Profile::new("A").unwrap(), 0).unwrap();
    let b = store.save_profile(&Profile::new("B").unwrap(), 0).unwrap();
    assert_eq!(store.persistent_profile().unwrap(), None);
    store.set_persistent_profile(Some(a.id)).unwrap();
    assert_eq!(store.selected_profile().unwrap(), Some(a.id));
    assert_eq!(store.persistent_profile().unwrap(), Some(a.id));
    store.select_profile(b.id).unwrap();
    assert_eq!(store.persistent_profile().unwrap(), None);
    store.set_persistent_profile(Some(b.id)).unwrap();
    drop(store);
    let mut store = Store::open(&path).unwrap();
    assert_eq!(store.persistent_profile().unwrap(), Some(b.id));
    store.set_persistent_profile(None).unwrap();
    assert_eq!(store.persistent_profile().unwrap(), None);
    assert_eq!(store.selected_profile().unwrap(), Some(b.id));
}
#[test]
fn invalid_or_deleted_persistent_profile_never_leaves_a_dangling_override() {
    let mut store = Store::open(std::path::Path::new(":memory:")).unwrap();
    let a = store.save_profile(&Profile::new("A").unwrap(), 0).unwrap();
    let b = store.save_profile(&Profile::new("B").unwrap(), 0).unwrap();
    store.set_persistent_profile(Some(a.id)).unwrap();
    assert!(
        store
            .set_persistent_profile(Some(uuid::Uuid::new_v4()))
            .is_err()
    );
    assert_eq!(store.persistent_profile().unwrap(), Some(a.id));
    store.delete_profile(b.id).unwrap();
    assert_eq!(store.persistent_profile().unwrap(), Some(a.id));
    store.delete_profile(a.id).unwrap();
    assert_eq!(store.persistent_profile().unwrap(), None);
    assert_eq!(store.selected_profile().unwrap(), None);
}

#[test]
fn activation_opt_in_and_device_settings_use_a_schema_older_writers_refuse() {
    let t = tempfile::tempdir().unwrap();
    let path = t.path().join("profiles.db");
    let mut store = Store::open(&path).unwrap();
    let mut profile = Profile::new("Surround").unwrap();
    profile.application = Some("steam:730".into());
    profile.apply_on_activation = true;
    profile.follow_playback_eq = true;
    profile.follow_microphone = true;
    profile.follow_camera = true;
    profile.follow_wheel_range = true;
    profile.devices.insert(
        "headset".into(),
        DeviceSettings {
            playback_layout: PlaybackLayout::Surround71,
            ..Default::default()
        },
    );
    profile.devices.insert(
        "wheel".into(),
        DeviceSettings {
            wheel_range: Some(540),
            ..Default::default()
        },
    );
    let saved = store.save_profile(&profile, 0).unwrap();
    let exported: serde_json::Value =
        serde_json::from_slice(&store.export_profile(saved.id).unwrap()).unwrap();
    assert_eq!(
        exported["schema_version"], 8,
        "existing releases accept up to schema 7"
    );
    assert_eq!(exported["apply_on_activation"], true);
    assert_eq!(exported["follow_playback_eq"], true);
    assert_eq!(exported["follow_microphone"], true);
    assert_eq!(exported["follow_camera"], true);
    assert_eq!(exported["follow_wheel_range"], true);
    assert_eq!(exported["devices"]["wheel"]["wheel_range"], 540);
    assert_eq!(
        exported["devices"]["headset"]["playback_layout"],
        "Surround71"
    );
    let db = rusqlite::Connection::open(&path).unwrap();
    let version: u32 = db
        .pragma_query_value(None, "user_version", |r| r.get(0))
        .unwrap();
    assert_eq!(
        version, 8,
        "existing releases open up to a schema 7 database"
    );
    assert!(store.profile(saved.id).unwrap().apply_on_activation);
    let copy = store.duplicate_profile(saved.id, "Copy").unwrap();
    assert!(
        !copy.apply_on_activation
            && !copy.follow_playback_eq
            && !copy.follow_microphone
            && !copy.follow_camera
            && !copy.follow_wheel_range
    );
    assert_eq!(copy.devices["wheel"].wheel_range, Some(540));
    let mut import = Store::open(std::path::Path::new(":memory:")).unwrap();
    let imported = import
        .import_profile(&serde_json::to_vec(&exported).unwrap())
        .unwrap();
    assert!(!imported.apply_on_activation);
    assert!(!imported.follow_playback_eq);
    assert!(!imported.follow_microphone);
    assert!(!imported.follow_camera);
    assert!(!imported.follow_wheel_range);
    assert_eq!(imported.devices, saved.devices);
}

#[test]
fn near_limit_legacy_profile_migrates_without_growth_and_its_backup_restores() {
    use logilux::model::{Assignment, DeviceSettings};
    let t = tempfile::tempdir().unwrap();
    let path = t.path().join("legacy.db");
    let mut profile = Profile::new("Legacy").unwrap();
    profile.schema_version = 1;
    profile.revision = 7;
    for i in 0..32 {
        profile
            .devices
            .insert(format!("device-{i}"), DeviceSettings::default());
    }
    let mut json = serde_json::to_value(&profile).unwrap();
    for device in json["devices"].as_object_mut().unwrap().values_mut() {
        device["voice"].as_object_mut().unwrap().remove("high_pass");
    }
    let target_size = 1_048_548;
    let mut key = 1u16;
    while serde_json::to_vec(&json).unwrap().len() + 8300 < target_size {
        json["bindings"][key.to_string()] =
            serde_json::to_value(Assignment::Text("a".repeat(8192))).unwrap();
        key += 1;
    }
    json["bindings"][key.to_string()] =
        serde_json::to_value(Assignment::Text(String::new())).unwrap();
    let padding = target_size - serde_json::to_vec(&json).unwrap().len();
    assert!(padding <= 8192);
    json["bindings"][key.to_string()] =
        serde_json::to_value(Assignment::Text("a".repeat(padding))).unwrap();
    let legacy = serde_json::to_string(&json).unwrap();
    assert_eq!(legacy.len(), target_size);
    // Real old-format database, including metadata and revision, without going
    // through this release's encoder or initialization.
    let db = rusqlite::Connection::open(&path).unwrap();
    db.execute_batch("CREATE TABLE profiles(id TEXT PRIMARY KEY,name TEXT NOT NULL,revision INTEGER NOT NULL,body TEXT NOT NULL);
        CREATE TABLE macros(id TEXT PRIMARY KEY,name TEXT NOT NULL,body TEXT NOT NULL);
        CREATE TABLE metadata(key TEXT PRIMARY KEY,value TEXT NOT NULL); PRAGMA user_version=1;").unwrap();
    db.execute(
        "INSERT INTO profiles VALUES(?1,?2,7,?3)",
        rusqlite::params![profile.id.to_string(), profile.name, legacy],
    )
    .unwrap();
    db.execute(
        "INSERT INTO metadata VALUES('selected_profile',?1)",
        [profile.id.to_string()],
    )
    .unwrap();
    drop(db);
    let mut store = Store::open(&path).unwrap();
    let migrated = store.profile(profile.id).unwrap();
    assert_eq!(migrated.revision, 7);
    assert_eq!(store.selected_profile().unwrap(), Some(profile.id));
    let exported = store.export_profile(profile.id).unwrap();
    assert!(
        exported.len() <= target_size,
        "legacy export grew to {} bytes",
        exported.len()
    );
    assert_eq!(migrated.schema_version, PROFILE_SCHEMA);
    let duplicate = store.duplicate_profile(profile.id, "Copy").unwrap();
    assert_eq!(duplicate.devices, migrated.devices);
    let mut restore = Store::open(&t.path().join("restore.db")).unwrap();
    let restored = restore.import_profile(&exported).unwrap();
    assert_eq!(restored.id, profile.id);
    assert_eq!(restored.devices, migrated.devices);
    assert_eq!(restored.schema_version, PROFILE_SCHEMA);
    let mut legacy_import = Store::open(&t.path().join("legacy-import.db")).unwrap();
    let imported = legacy_import.import_profile(legacy.as_bytes()).unwrap();
    assert_eq!(imported.id, profile.id);
    assert_eq!(imported.schema_version, PROFILE_SCHEMA);
    assert_eq!(imported.devices, migrated.devices);
}
