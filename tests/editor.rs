use logilux::{model::Profile, protocol::Snapshot, view_model::EditorState};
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

#[test]
fn changed_save_result_never_replaces_the_submitted_edits() {
    let mut submitted = Profile::new("My edits").unwrap();
    submitted.revision = 1;
    let mut altered = submitted.clone();
    altered.revision = 2;
    altered.name = "Different content".into();
    let mut editor = EditorState {
        draft: Some(submitted.clone()),
        dirty: true,
        ..Default::default()
    };
    editor.acknowledge_save(
        &submitted,
        Snapshot {
            profiles: vec![altered],
            ..Default::default()
        },
    );
    assert_eq!(editor.draft, Some(submitted));
    assert!(editor.dirty);
}

#[test]
fn a_save_requires_the_exact_next_revision() {
    for returned_revision in [0, 1, 3, u64::MAX] {
        let mut submitted = Profile::new("My edits").unwrap();
        submitted.revision = 1;
        let mut returned = submitted.clone();
        returned.revision = returned_revision;
        let mut editor = EditorState {
            draft: Some(submitted.clone()),
            dirty: true,
            ..Default::default()
        };
        editor.acknowledge_save(
            &submitted,
            Snapshot {
                profiles: vec![returned],
                ..Default::default()
            },
        );
        assert_eq!(editor.draft, Some(submitted));
        assert!(
            editor.dirty,
            "revision {returned_revision} did not confirm the write"
        );
    }
}

#[test]
fn revision_overflow_cannot_confirm_a_save() {
    let mut submitted = Profile::new("My edits").unwrap();
    submitted.revision = u64::MAX;
    let mut editor = EditorState {
        draft: Some(submitted.clone()),
        dirty: true,
        ..Default::default()
    };
    editor.acknowledge_save(
        &submitted,
        Snapshot {
            profiles: vec![submitted.clone()],
            ..Default::default()
        },
    );
    assert_eq!(editor.draft, Some(submitted));
    assert!(editor.dirty);
}

#[test]
fn an_old_acknowledgement_cannot_rewind_a_newer_saved_editor() {
    let mut submitted = Profile::new("Old request").unwrap();
    submitted.revision = 1;
    let mut saved = submitted.clone();
    saved.revision = 2;
    let mut current = submitted.clone();
    current.revision = 5;
    current.name = "Newer saved work".into();
    let mut editor = EditorState {
        draft: Some(current.clone()),
        dirty: false,
        ..Default::default()
    };
    editor.acknowledge_save(
        &submitted,
        Snapshot {
            profiles: vec![saved],
            ..Default::default()
        },
    );
    assert_eq!(editor.draft, Some(current));
    assert!(!editor.dirty);
}

#[test]
fn a_clean_restored_editor_adopts_the_actual_confirmed_save() {
    let mut original = Profile::new("Original saved name").unwrap();
    original.revision = 1;
    let mut submitted = original.clone();
    submitted.name = "Confirmed new name".into();
    let mut saved = submitted.clone();
    saved.revision = 2;
    let mut editor = EditorState {
        draft: Some(original),
        dirty: false,
        ..Default::default()
    };
    editor.acknowledge_save(
        &submitted,
        Snapshot {
            profiles: vec![saved.clone()],
            ..Default::default()
        },
    );
    assert_eq!(editor.draft, Some(saved));
    assert!(!editor.dirty);
}

#[test]
fn duplicate_saved_profile_ids_cannot_confirm_or_replace_edits() {
    for different_body in [false, true] {
        let mut submitted = Profile::new("Current edits").unwrap();
        submitted.revision = 1;
        let mut exact = submitted.clone();
        exact.revision = 2;
        let mut first = exact.clone();
        if different_body {
            first.name = "Changed body".into();
        }
        let mut editor = EditorState {
            draft: Some(submitted.clone()),
            dirty: true,
            ..Default::default()
        };
        let confirmed = editor.acknowledge_save(
            &submitted,
            Snapshot {
                profiles: vec![first, exact],
                ..Default::default()
            },
        );
        assert!(!confirmed);
        assert_eq!(editor.draft, Some(submitted));
        assert!(editor.dirty);
    }
}
