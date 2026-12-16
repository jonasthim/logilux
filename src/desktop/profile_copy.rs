use super::*;

pub(super) struct PendingCopy {
    source: Profile,
    submitted: Profile,
}
impl App {
    pub(super) fn can_save_edited_copy(&self) -> bool {
        self.editor.dirty
            && self.foreground_idle()
            && !self.camera_live.busy()
            && self.copy_save.is_none()
            && self.profile_switch.is_none()
    }

    pub(super) fn save_edited_copy(&mut self) {
        if !self.can_save_edited_copy() {
            return;
        }
        let Some(source) = self.editor.draft.clone() else {
            return;
        };
        let name = format!(
            "{} copy",
            source.name.chars().take(75).collect::<String>().trim_end()
        );
        let submitted = match crate::recovery::edited_copy(&source, &name) {
            Ok(copy) => copy,
            Err(error) => {
                self.notice = Some((error.to_string(), true));
                return;
            }
        };
        let before = self.pending;
        self.send(Request::SaveProfile {
            expected_revision: 0,
            profile: submitted.clone(),
        });
        if self.pending > before {
            self.copy_save = Some(PendingCopy { source, submitted });
        }
    }
    pub(super) fn copy_failed(&mut self, profile: &Profile) {
        if self
            .copy_save
            .as_ref()
            .is_some_and(|p| &p.submitted == profile)
        {
            self.copy_save = None;
        }
    }
    pub(super) fn copy_saved(&mut self, profile: &Profile) -> bool {
        if !self
            .copy_save
            .as_ref()
            .is_some_and(|p| &p.submitted == profile)
        {
            return false;
        }
        let pending = self.copy_save.take().expect("matching pending copy");
        let confirmed =
            crate::view_model::confirmed_profile_save(&pending.submitted, &self.editor.snapshot);
        if !confirmed {
            self.notice = Some((
                "The saved copy could not be confirmed. Your original edits remain open.".into(),
                true,
            ));
        } else if self.camera_live.owns_profile(pending.source.id) {
            self.notice=Some(("Copy saved. Camera preview changes remain with this editor; restore or apply them before switching.".into(),true));
        } else if self.editor.draft.as_ref() == Some(&pending.source) {
            self.editor.select_profile(profile.id);
            self.notice = Some((
                "Edited copy saved. Use Make active to activate it.".into(),
                false,
            ));
        } else {
            self.notice = Some((
                "Copy saved; your current editor and newer edits were kept.".into(),
                false,
            ));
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
        let mut p = Profile::new("Original").unwrap();
        p.revision = 1;
        a.editor.snapshot.profiles = vec![p.clone()];
        a.editor.snapshot.selected = Some(p.id);
        p.name = "Edited".into();
        a.editor.draft = Some(p);
        a.editor.dirty = true;
        (a, requests, events, t)
    }
    fn request(rx: &std::sync::mpsc::Receiver<Request>) -> Profile {
        let Request::SaveProfile {
            profile,
            expected_revision,
        } = rx.try_recv().unwrap()
        else {
            panic!("save")
        };
        assert_eq!(expected_revision, 0);
        assert_eq!(profile.revision, 0);
        profile
    }
    fn ack(
        a: &mut App,
        events: &std::sync::mpsc::Sender<worker::Event>,
        p: Profile,
        snapshot: Snapshot,
    ) {
        events
            .send(worker::Event::Reply {
                request: Some(Request::SaveProfile {
                    expected_revision: p.revision,
                    profile: p,
                }),
                result: Ok(Response::Snapshot(Box::new(snapshot))),
            })
            .unwrap();
        a.receive();
    }
    fn snapshot(a: &App, p: &Profile) -> Snapshot {
        let mut s = a.editor.snapshot.clone();
        let mut saved = p.clone();
        saved.revision = 1;
        s.profiles.push(saved);
        s
    }
    #[test]
    fn saves_edited_copy_then_selects_only_after_confirmed_snapshot() {
        let (mut a, rx, events, _t) = app();
        let original = a.editor.snapshot.profiles[0].clone();
        a.save_edited_copy();
        let p = request(&rx);
        assert_eq!(p.name, "Edited copy");
        assert_ne!(p.id, original.id);
        assert_eq!(a.editor.draft.as_ref().unwrap().id, original.id);
        assert!(a.editor.dirty);
        let s = snapshot(&a, &p);
        ack(&mut a, &events, p.clone(), s);
        assert_eq!(a.editor.draft.as_ref().unwrap().id, p.id);
        assert!(!a.editor.dirty);
        assert_eq!(a.editor.snapshot.profiles[0], original);
        assert_eq!(a.editor.snapshot.selected, Some(original.id));
        assert!(a.copy_save.is_none());
        assert!(rx.try_recv().is_err());
    }
    #[test]
    fn failed_copy_and_stopped_worker_preserve_draft() {
        let (mut a, rx, events, _t) = app();
        let before = a.editor.draft.clone();
        a.save_edited_copy();
        let p = request(&rx);
        events
            .send(worker::Event::Reply {
                request: Some(Request::SaveProfile {
                    expected_revision: p.revision,
                    profile: p,
                }),
                result: Err("Unavailable".into()),
            })
            .unwrap();
        a.receive();
        assert_eq!(a.editor.draft, before);
        assert!(a.editor.dirty);
        assert!(a.copy_save.is_none());
        drop(rx);
        a.save_edited_copy();
        assert!(a.copy_save.is_none());
        assert_eq!(a.editor.draft, before);
    }
    #[test]
    fn newer_edits_or_other_selection_are_never_replaced_by_copy_ack() {
        for change_selection in [false, true] {
            let (mut a, rx, events, _t) = app();
            a.save_edited_copy();
            let p = request(&rx);
            if change_selection {
                a.editor.draft = Some(Profile::new("Other").unwrap());
            } else {
                a.editor.draft.as_mut().unwrap().name = "Newer".into();
            }
            let before = a.editor.draft.clone();
            let s = snapshot(&a, &p);
            ack(&mut a, &events, p, s);
            assert_eq!(a.editor.draft, before);
            assert!(a.editor.dirty);
            assert!(a.copy_save.is_none());
        }
    }
    #[test]
    fn missing_or_changed_saved_copy_cannot_discard_source_edits() {
        for changed in [false, true] {
            let (mut a, rx, events, _t) = app();
            let before = a.editor.draft.clone();
            a.save_edited_copy();
            let p = request(&rx);
            let mut s = a.editor.snapshot.clone();
            if changed {
                let mut saved = p.clone();
                saved.revision = 1;
                saved.name = "Changed elsewhere".into();
                s.profiles.push(saved);
            }
            ack(&mut a, &events, p, s);
            assert_eq!(a.editor.draft, before);
            assert!(a.editor.dirty);
            assert!(a.notice.as_ref().unwrap().1);
        }
    }
    #[test]
    fn unrelated_ack_does_not_finish_copy_and_duplicate_click_is_ignored() {
        let (mut a, rx, events, _t) = app();
        a.save_edited_copy();
        let p = request(&rx);
        a.pending = 0;
        a.save_edited_copy();
        assert!(rx.try_recv().is_err());
        let other = Profile::new("Other").unwrap();
        let s = a.editor.snapshot.clone();
        ack(&mut a, &events, other, s);
        assert!(a.copy_save.is_some());
        assert!(a.editor.dirty);
        let s = snapshot(&a, &p);
        ack(&mut a, &events, p, s);
        assert!(a.copy_save.is_none());
    }
    #[test]
    fn invalid_source_or_pending_operation_never_sends_copy() {
        let (mut a, rx, _, _t) = app();
        a.pending = 1;
        a.save_edited_copy();
        assert!(rx.try_recv().is_err());
        a.pending = 0;
        a.editor.draft.as_mut().unwrap().name.clear();
        a.save_edited_copy();
        assert!(rx.try_recv().is_err());
        assert!(a.editor.dirty);
    }
    #[test]
    fn ordinary_save_cannot_queue_an_overwrite_while_copy_is_pending() {
        let (mut a, rx, _, _t) = app();
        a.save_edited_copy();
        let _copy = request(&rx);
        a.save(&eframe::egui::Context::default());
        assert!(rx.try_recv().is_err());
    }
    #[test]
    fn unconfirmed_profile_save_preserves_edits_without_saved_indicators() {
        let (mut a, requests, events, _t) = app();
        let mut settings = DeviceSettings::default();
        settings.headset.sidetone = 15;
        settings.voice.bypass = true;
        a.editor
            .draft
            .as_mut()
            .unwrap()
            .devices
            .insert("headset".into(), settings);
        let before = a.editor.draft.clone();
        a.editor.snapshot.voice.phase = "Processing".into();
        a.save(&eframe::egui::Context::default());
        let Request::SaveProfile { profile, .. } = requests.try_recv().unwrap() else {
            panic!("save")
        };
        let mut result = a.editor.snapshot.clone();
        let mut altered = profile.clone();
        altered.name = "Unrelated saved content".into();
        altered.revision += 1;
        result.profiles = vec![altered];
        ack(&mut a, &events, profile, result);
        assert_eq!(a.editor.draft, before);
        assert!(a.editor.dirty);
        assert!(a.pending_apply.is_empty());
        assert!(!a.microphone_changes_pending());
        assert!(a.notice.as_ref().unwrap().1);
        assert!(requests.try_recv().is_err());
    }
    #[test]
    fn discard_during_profile_save_cannot_restore_an_old_base_for_later_edits() {
        for edit_before_ack in [false, true] {
            let (mut a, requests, events, _t) = app();
            a.save(&eframe::egui::Context::default());
            let Request::SaveProfile { profile, .. } = requests.try_recv().unwrap() else {
                panic!("profile save")
            };
            a.discard_profile();
            assert_eq!(a.editor.draft.as_ref(), Some(&profile));
            if edit_before_ack {
                a.editor.draft.as_mut().unwrap().application = Some("/synthetic/game".into());
                a.editor.dirty = true;
            }
            let mut result = a.editor.snapshot.clone();
            let mut saved = profile.clone();
            saved.revision = 2;
            result.profiles = vec![saved];
            ack(&mut a, &events, profile, result);
            if !edit_before_ack {
                a.editor.draft.as_mut().unwrap().application = Some("/synthetic/game".into());
                a.editor.dirty = true;
            }
            a.save(&eframe::egui::Context::default());
            let Request::SaveProfile { profile, .. } = requests.try_recv().unwrap() else {
                panic!("next save")
            };
            assert_eq!(profile.name, "Edited");
            assert_eq!(profile.application.as_deref(), Some("/synthetic/game"));
            assert_eq!(profile.revision, 2);
        }
    }
    #[test]
    fn wrong_successful_copy_response_releases_retry_without_losing_source() {
        for response in [
            Response::Message("Saved".into()),
            Response::Applied(crate::protocol::AppliedDevice {
                profile_id: uuid::Uuid::nil(),
                revision: 1,
                report: crate::devices::ApplyReport {
                    device_id: "unrelated".into(),
                    ..Default::default()
                },
            }),
        ] {
            let (mut a, requests, events, _t) = app();
            let before = a.editor.draft.clone();
            a.save_edited_copy();
            let submitted = request(&requests);
            events
                .send(worker::Event::Reply {
                    request: Some(Request::SaveProfile {
                        expected_revision: 0,
                        profile: submitted,
                    }),
                    result: Ok(response),
                })
                .unwrap();
            a.receive();
            assert_eq!(a.editor.draft, before);
            assert!(a.editor.dirty && a.copy_save.is_none() && a.pending == 0);
            assert!(a.notice.as_ref().unwrap().1);
            assert!(requests.try_recv().is_err());
        }
    }
}
