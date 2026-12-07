use ghub_linux::{model::Profile, protocol::Snapshot, view_model::EditorState};
#[test]
fn first_snapshot_opens_active_profile() {
    let a = Profile::new("A").unwrap();
    let b = Profile::new("B").unwrap();
    let mut e = EditorState::default();
    e.reconcile(Snapshot {
        profiles: vec![a, b.clone()],
        selected: Some(b.id),
        ..Default::default()
    });
    assert_eq!(e.draft.unwrap().id, b.id);
}
#[test]
fn background_refresh_preserves_unsaved_edits() {
    let p = Profile::new("Desktop").unwrap();
    let mut e = EditorState::default();
    let snapshot = Snapshot {
        profiles: vec![p.clone()],
        ..Default::default()
    };
    e.reconcile(snapshot.clone());
    e.draft.as_mut().unwrap().name = "Unsaved".into();
    e.dirty = true;
    e.reconcile(snapshot);
    assert_eq!(e.draft.unwrap().name, "Unsaved");
    assert!(e.dirty);
}
#[test]
fn edits_during_save_keep_content_but_advance_revision() {
    let mut p = Profile::new("Desktop").unwrap();
    p.revision = 1;
    let mut e = EditorState {
        draft: Some(p.clone()),
        dirty: true,
        ..Default::default()
    };
    e.draft.as_mut().unwrap().name = "Edited while saving".into();
    let mut saved = p.clone();
    saved.revision = 2;
    e.acknowledge_save(
        &p,
        Snapshot {
            profiles: vec![saved],
            ..Default::default()
        },
    );
    let draft = e.draft.unwrap();
    assert_eq!(draft.name, "Edited while saving");
    assert_eq!(draft.revision, 2);
    assert!(e.dirty);
}
#[test]
fn acknowledgement_clears_dirty_only_for_saved_content() {
    let p = Profile::new("Desktop").unwrap();
    let mut saved = p.clone();
    saved.revision = 1;
    let mut e = EditorState {
        draft: Some(p.clone()),
        dirty: true,
        ..Default::default()
    };
    e.acknowledge_save(
        &p,
        Snapshot {
            profiles: vec![saved.clone()],
            ..Default::default()
        },
    );
    assert_eq!(e.draft, Some(saved));
    assert!(!e.dirty);
}

#[test]
fn deleting_another_profile_preserves_dirty_draft() {
    let a = Profile::new("A").unwrap();
    let b = Profile::new("B edited").unwrap();
    let mut editor = EditorState {
        draft: Some(b.clone()),
        dirty: true,
        ..Default::default()
    };
    editor.acknowledge_delete(a.id, Snapshot::default());
    assert_eq!(editor.draft, Some(b));
    assert!(editor.dirty);
}
#[test]
fn deleting_current_profile_removes_only_that_draft() {
    let a = Profile::new("A").unwrap();
    let mut editor = EditorState {
        draft: Some(a.clone()),
        dirty: true,
        ..Default::default()
    };
    editor.acknowledge_delete(a.id, Snapshot::default());
    assert!(editor.draft.is_none());
    assert!(!editor.dirty);
}

#[test]
fn duplicated_profile_response_keeps_newer_draft_edits() {
    let source = Profile::new("Source").unwrap();
    let created = Profile::new("Source copy").unwrap();
    let mut editor = EditorState {
        draft: Some(source.clone()),
        dirty: true,
        ..Default::default()
    };
    editor.acknowledge_created(source.id, created.clone());
    assert_eq!(editor.draft, Some(source));
    assert!(editor.dirty);
    assert!(editor.snapshot.profiles.contains(&created));
}
#[test]
fn duplicated_profile_opens_only_if_still_editing_the_source() {
    let source = Profile::new("Source").unwrap();
    let other = Profile::new("Other").unwrap();
    let created = Profile::new("Source copy").unwrap();
    let mut editor = EditorState {
        draft: Some(other.clone()),
        ..Default::default()
    };
    editor.acknowledge_created(source.id, created.clone());
    assert_eq!(editor.draft, Some(other));
    editor.draft = Some(source.clone());
    editor.acknowledge_created(source.id, created.clone());
    assert_eq!(editor.draft, Some(created));
    assert_eq!(editor.snapshot.profiles.len(), 1);
}
