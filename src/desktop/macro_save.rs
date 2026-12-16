use super::*;

impl App {
    pub(super) fn can_save_macro(&self) -> bool {
        self.macro_dirty
            && self.foreground_idle()
            && !self.modal_open()
            && !self.palette_open
            && self.macro_recording.is_none()
    }

    pub(super) fn save_macro(&mut self) {
        if !self.can_save_macro() {
            return;
        }
        let Some(definition) = self.macro_draft.clone() else {
            return;
        };
        match definition.validate() {
            Ok(()) => self.send(Request::SaveMacro { definition }),
            Err(error) => self.notice = Some((error.to_string(), true)),
        }
    }
    pub(super) fn discard_macro(&mut self) {
        if self.pending > 0 || self.macro_recording.is_some() {
            return;
        }
        self.macro_draft = self
            .macro_draft
            .as_ref()
            .and_then(|d| self.editor.snapshot.macros.iter().find(|m| m.id == d.id))
            .cloned();
        self.macro_dirty = false;
    }
    pub(super) fn macro_saved(&mut self, submitted: &MacroDefinition) -> bool {
        let Some(revision) = submitted.revision.checked_add(1) else {
            return false;
        };
        let mut expected = submitted.clone();
        expected.revision = revision;
        let mut matches = self
            .editor
            .snapshot
            .macros
            .iter()
            .filter(|m| m.id == submitted.id);
        if matches.next() != Some(&expected) || matches.next().is_some() {
            return false;
        }
        if let Some(current) = &mut self.macro_draft
            && current.id == submitted.id
            && current.revision == submitted.revision
        {
            if current == submitted || !self.macro_dirty {
                *current = expected;
                self.macro_dirty = false;
            } else {
                current.revision = revision;
            }
        }
        true
    }
}
#[cfg(test)]
mod tests {
    use super::super::*;
    fn app() -> (
        App,
        std::sync::mpsc::Receiver<Request>,
        std::sync::mpsc::Sender<worker::Event>,
        tempfile::TempDir,
    ) {
        let t = tempfile::tempdir().unwrap();
        let (tx, requests) = std::sync::mpsc::channel();
        let (events, rx) = std::sync::mpsc::channel();
        let mut a = App::new(t.path().into(), tx, rx);
        let mut d = MacroDefinition::new("Edited macro");
        d.steps = vec![
            MacroStep::KeyDown(30),
            MacroStep::Delay(50),
            MacroStep::KeyUp(30),
        ];
        d.revision = 1;
        let mut stored = d.clone();
        stored.name = "Stored macro".into();
        a.editor.snapshot.macros = vec![stored];
        a.macro_draft = Some(d);
        a.macro_dirty = true;
        (a, requests, events, t)
    }
    fn ack(
        a: &mut App,
        events: &std::sync::mpsc::Sender<worker::Event>,
        submitted: MacroDefinition,
        saved: Option<MacroDefinition>,
    ) {
        let mut snapshot = a.editor.snapshot.clone();
        snapshot.macros = saved.into_iter().collect();
        events
            .send(worker::Event::Reply {
                request: Some(Request::SaveMacro {
                    definition: submitted,
                }),
                result: Ok(Response::Snapshot(Box::new(snapshot))),
            })
            .unwrap();
        a.receive();
    }
    #[test]
    fn duplicate_macro_ids_cannot_confirm_or_clear_the_draft() {
        for expected_first in [true, false] {
            let (mut a, _, events, _t) = app();
            let submitted = a.macro_draft.clone().unwrap();
            let mut expected = submitted.clone();
            expected.revision += 1;
            let mut conflicting = expected.clone();
            conflicting.name = "Conflicting stored body".into();
            let mut snapshot = a.editor.snapshot.clone();
            snapshot.macros = if expected_first {
                vec![expected, conflicting]
            } else {
                vec![conflicting, expected]
            };
            events
                .send(worker::Event::Reply {
                    request: Some(Request::SaveMacro {
                        definition: submitted.clone(),
                    }),
                    result: Ok(Response::Snapshot(Box::new(snapshot))),
                })
                .unwrap();
            a.receive();
            assert_eq!(a.macro_draft, Some(submitted));
            assert!(a.macro_dirty);
            assert!(a.notice.as_ref().unwrap().1);
        }
    }
    #[test]
    fn missing_macro_confirmation_preserves_the_draft() {
        let (mut a, _, events, _t) = app();
        let submitted = a.macro_draft.clone().unwrap();
        ack(&mut a, &events, submitted.clone(), None);
        assert_eq!(a.macro_draft, Some(submitted));
        assert!(a.macro_dirty);
        assert!(a.notice.as_ref().unwrap().1);
    }
    #[test]
    fn changed_or_wrong_revision_results_cannot_clear_macro_edits() {
        for (revision, name) in [
            (2, "Wrong content"),
            (1, "Edited macro"),
            (3, "Edited macro"),
        ] {
            let (mut a, _, events, _t) = app();
            let submitted = a.macro_draft.clone().unwrap();
            let mut saved = submitted.clone();
            saved.revision = revision;
            saved.name = name.into();
            ack(&mut a, &events, submitted.clone(), Some(saved));
            assert_eq!(a.macro_draft, Some(submitted));
            assert!(a.macro_dirty);
            assert!(a.notice.as_ref().unwrap().1);
        }
    }
    #[test]
    fn confirmed_macro_save_keeps_inflight_edits_with_next_revision() {
        let (mut a, _, events, _t) = app();
        let submitted = a.macro_draft.clone().unwrap();
        a.macro_draft.as_mut().unwrap().name = "Newer unsaved edits".into();
        let mut saved = submitted.clone();
        saved.revision = 2;
        ack(&mut a, &events, submitted, Some(saved));
        let draft = a.macro_draft.unwrap();
        assert_eq!(draft.name, "Newer unsaved edits");
        assert_eq!(draft.revision, 2);
        assert!(a.macro_dirty);
    }
    #[test]
    fn an_unconfirmed_macro_save_cannot_advance_newer_edits_revision() {
        let (mut a, _, events, _t) = app();
        let submitted = a.macro_draft.clone().unwrap();
        a.macro_draft.as_mut().unwrap().name = "Newer unsaved edits".into();
        let before = a.macro_draft.clone();
        let mut saved = submitted.clone();
        saved.revision = 2;
        saved.steps = vec![MacroStep::Delay(100)];
        ack(&mut a, &events, submitted, Some(saved));
        assert_eq!(a.macro_draft, before);
        assert!(a.macro_dirty);
    }
    #[test]
    fn old_macro_acknowledgement_cannot_rewind_newer_saved_editor() {
        let (mut a, _, events, _t) = app();
        let submitted = a.macro_draft.clone().unwrap();
        a.macro_draft.as_mut().unwrap().revision = 5;
        a.macro_draft.as_mut().unwrap().name = "Later saved macro".into();
        a.macro_dirty = false;
        let before = a.macro_draft.clone();
        let mut saved = submitted.clone();
        saved.revision = 2;
        ack(&mut a, &events, submitted, Some(saved));
        assert_eq!(a.macro_draft, before);
        assert!(!a.macro_dirty);
    }
    #[test]
    fn save_macro_queues_once_then_waits_for_confirmation() {
        let (mut a, requests, _events, _t) = app();
        let before = a.macro_draft.clone().unwrap();
        a.save_macro();
        a.save_macro();
        let Request::SaveMacro { definition } = requests.try_recv().unwrap() else {
            panic!("macro save")
        };
        assert_eq!(definition, before);
        assert!(requests.try_recv().is_err());
        assert_eq!(a.pending, 1);
        assert!(a.macro_dirty);
    }
    #[test]
    fn clean_or_pending_or_modal_macro_save_is_a_noop() {
        for state in 0..5 {
            let (mut a, requests, _events, _t) = app();
            match state {
                0 => a.macro_dirty = false,
                1 => a.pending = 1,
                2 => a.json_open = true,
                3 => a.palette_open = true,
                _ => a.close_requested = true,
            }
            a.save_macro();
            assert!(requests.try_recv().is_err(), "guard state {state}");
        }
    }
    #[test]
    fn invalid_or_failed_macro_saves_preserve_work() {
        let (mut a, requests, events, _t) = app();
        a.macro_draft.as_mut().unwrap().name.clear();
        let before = a.macro_draft.clone();
        a.save_macro();
        assert!(requests.try_recv().is_err());
        assert_eq!(a.macro_draft, before);
        assert!(a.macro_dirty && a.notice.as_ref().unwrap().1);
        a.macro_draft.as_mut().unwrap().name = "Valid again".into();
        a.save_macro();
        let request = requests.try_recv().unwrap();
        let before = a.macro_draft.clone();
        events
            .send(worker::Event::Reply {
                request: Some(request),
                result: Err("Revision conflict".into()),
            })
            .unwrap();
        a.receive();
        assert_eq!(a.macro_draft, before);
        assert!(a.macro_dirty && a.pending == 0);
        drop(requests);
        a.save_macro();
        assert_eq!(a.macro_draft, before);
        assert!(a.macro_dirty && a.pending == 0 && a.notice.as_ref().unwrap().1);
    }
    #[test]
    fn confirmed_macro_save_marks_only_the_submitted_content_saved() {
        let (mut a, _, events, _t) = app();
        let submitted = a.macro_draft.clone().unwrap();
        let mut saved = submitted.clone();
        saved.revision = 2;
        ack(&mut a, &events, submitted, Some(saved.clone()));
        assert_eq!(a.macro_draft, Some(saved));
        assert!(!a.macro_dirty);
        assert!(!a.notice.as_ref().unwrap().1);
    }
    #[test]
    fn clean_profile_shortcut_does_not_increment_saved_revision() {
        let (mut a, requests, _events, _t) = app();
        a.editor.draft = Some(Profile::new("Already saved").unwrap());
        a.editor.dirty = false;
        a.save(&eframe::egui::Context::default());
        assert!(requests.try_recv().is_err());
    }
    #[test]
    fn discard_during_macro_save_cannot_restore_an_old_base_for_later_edits() {
        for edit_before_ack in [false, true] {
            let (mut a, requests, events, _t) = app();
            a.save_macro();
            let Request::SaveMacro { definition } = requests.try_recv().unwrap() else {
                panic!("macro save")
            };
            a.discard_macro();
            assert_eq!(a.macro_draft.as_ref(), Some(&definition));
            if edit_before_ack {
                a.macro_draft
                    .as_mut()
                    .unwrap()
                    .steps
                    .push(MacroStep::Delay(100));
                a.macro_dirty = true;
            }
            let mut saved = definition.clone();
            saved.revision = 2;
            ack(&mut a, &events, definition, Some(saved));
            if !edit_before_ack {
                a.macro_draft
                    .as_mut()
                    .unwrap()
                    .steps
                    .push(MacroStep::Delay(100));
                a.macro_dirty = true;
            }
            a.save_macro();
            let Request::SaveMacro { definition } = requests.try_recv().unwrap() else {
                panic!("next save")
            };
            assert_eq!(definition.name, "Edited macro");
            assert_eq!(definition.steps.len(), 4);
            assert_eq!(definition.revision, 2);
        }
    }
    #[test]
    fn wrong_successful_macro_response_cannot_open_an_export_or_claim_saved() {
        let (mut a, requests, events, _t) = app();
        a.save_macro();
        let request = requests.try_recv().unwrap();
        let before = a.macro_draft.clone();
        events
            .send(worker::Event::Reply {
                request: Some(request),
                result: Ok(Response::ProfileExport(
                    "not a macro acknowledgement".into(),
                )),
            })
            .unwrap();
        a.receive();
        assert_eq!(a.macro_draft, before);
        assert!(a.macro_dirty && a.pending == 0);
        assert!(!a.json_open);
        assert!(a.notice.as_ref().unwrap().1);
    }
}
