use ghub_linux::{model::*, store::*};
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
