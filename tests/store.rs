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
