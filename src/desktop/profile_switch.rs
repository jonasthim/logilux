use super::*;
use uuid::Uuid;

pub(super) struct Transition {
    pub target: Uuid,
    pub submitted: Option<Profile>,
    pub error: Option<String>,
    focus_keep: bool,
}
#[derive(Clone, Copy)]
pub(super) enum Choice {
    Keep,
    Discard,
    Save,
}
impl App {
    pub(super) fn switch_profile(&mut self, target: Uuid) {
        if self.profile_switch.is_some()
            || self.editor.draft.as_ref().is_some_and(|p| p.id == target)
        {
            return;
        }
        if !self.editor.snapshot.profiles.iter().any(|p| p.id == target) {
            self.notice = Some(("That profile is no longer available.".into(), true));
            return;
        }
        if self.editor.dirty || self.camera_live.has_history() || self.camera_live.busy() {
            self.profile_switch = Some(Transition {
                target,
                submitted: None,
                error: None,
                focus_keep: true,
            });
            self.palette_open = false;
        } else {
            self.editor.select_profile(target);
        }
    }
    fn switch_error(&mut self, message: impl Into<String>) {
        if let Some(transition) = &mut self.profile_switch {
            transition.submitted = None;
            transition.error = Some(message.into());
        }
    }
    fn can_save_and_switch(&self) -> bool {
        self.foreground_idle() && !self.camera_live.busy()
    }

    pub(super) fn resolve_profile_switch(&mut self, choice: Choice) {
        let Some(transition) = &self.profile_switch else {
            return;
        };
        if transition.submitted.is_some() {
            return;
        }
        let target = transition.target;
        if matches!(choice, Choice::Keep) {
            self.camera_live.cancel_restore();
            self.profile_switch = None;
            return;
        }
        if !self.editor.snapshot.profiles.iter().any(|p| p.id == target) {
            self.switch_error("The destination profile was removed. Keep editing this profile.");
            return;
        }
        let discard = matches!(choice, Choice::Discard);
        if (discard && !self.foreground_idle()) || (!discard && !self.can_save_and_switch()) {
            return;
        }
        if discard && (self.camera_live.has_history() || self.camera_live.busy()) {
            self.begin_camera_restore(camera_live::AfterRestore::Switch(target));
            return;
        }
        if !discard
            && !self.editor.dirty
            && self
                .editor
                .draft
                .as_ref()
                .is_some_and(|p| self.camera_live.owns_profile(p.id))
        {
            self.switch_error("The profile is saved, but camera preview changes remain. Discard and switch to restore them, or Keep editing to apply saved settings.");
            return;
        }
        if discard || !self.editor.dirty {
            self.editor.select_profile(target);
            self.profile_switch = None;
            return;
        }
        let Some(profile) = self.editor.draft.clone() else {
            self.switch_error("The edited profile is no longer available.");
            return;
        };
        if let Err(error) = profile.validate() {
            self.switch_error(error.to_string());
            return;
        }
        let before = self.pending;
        self.send(Request::SaveProfile {
            expected_revision: profile.revision,
            profile: profile.clone(),
        });
        if self.pending == before {
            self.switch_error("The service worker stopped. Keep editing, then relaunch after preserving your changes.");
        } else if let Some(transition) = &mut self.profile_switch {
            transition.submitted = Some(profile);
            transition.error = None;
        }
    }
    pub(super) fn profile_switch_failed(&mut self, profile: &Profile, error: &str) {
        if self
            .profile_switch
            .as_ref()
            .and_then(|t| t.submitted.as_ref())
            == Some(profile)
        {
            self.switch_error(error);
        }
    }
    pub(super) fn profile_switch_saved(&mut self, profile: &Profile) {
        let Some(transition) = &self.profile_switch else {
            return;
        };
        let participates = match &transition.submitted {
            Some(submitted) => submitted == profile,
            None => {
                !self.editor.dirty
                    && self
                        .editor
                        .draft
                        .as_ref()
                        .is_some_and(|p| p.id == profile.id)
            }
        };
        if !participates {
            return;
        }
        let target = transition.target;
        if self.editor.dirty
            || self
                .editor
                .draft
                .as_ref()
                .is_none_or(|p| p.id != profile.id)
        {
            self.switch_error("The submitted changes were saved. Newer edits are still open; save them or keep editing.");
        } else if self.camera_live.owns_profile(profile.id) {
            self.switch_error("The profile is saved, but camera preview changes remain. Discard and switch to restore them, or Keep editing to apply saved settings.");
        } else if !self.editor.snapshot.profiles.iter().any(|p| p.id == target) {
            self.switch_error("Your changes were saved, but the destination profile was removed. Keep editing this profile.");
        } else {
            self.editor.select_profile(target);
            self.profile_switch = None;
        }
    }
    pub(super) fn profile_switch_dialog(&mut self, ctx: &egui::Context) {
        let Some(transition) = &self.profile_switch else {
            return;
        };
        let saving = transition.submitted.is_some();
        let focus_keep = transition.focus_keep;
        let target = self
            .editor
            .snapshot
            .profiles
            .iter()
            .find(|p| p.id == transition.target)
            .map(|p| p.name.as_str())
            .unwrap_or("Removed profile")
            .to_owned();
        let source = self
            .editor
            .draft
            .as_ref()
            .map(|p| p.name.as_str())
            .unwrap_or("This profile")
            .to_owned();
        let error = transition.error.clone();
        let mut choice = None;
        let mut focus_assigned = false;
        let response = egui::Modal::new(egui::Id::unique("switch_profile_draft")).show(ctx, |ui| {
            ui.set_width((ctx.content_rect().width() - 96.).min(540.));
            ui.heading("Unsaved profile changes");
            ui.label(format!(
                "Save edits to “{source}” before opening “{target}”?"
            ));
            ui.add_space(8.);
            if let Some(error) = error {
                ui.colored_label(DANGER, error);
            }
            if saving {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Saving profile…");
                });
            }
            ui.label(
                RichText::new("Use Make active when you want to activate the profile.")
                    .small()
                    .color(MUTED),
            );
            ui.add_space(12.);
            ui.horizontal_wrapped(|ui| {
                let keep = ui.add_enabled(!saving, widgets::primary("Keep editing"));
                // Opening-click events survive egui layout passes and can surrender
                // focus again. Wait until the button is visible and the click is over.
                if focus_keep
                    && keep.enabled()
                    && keep.visible()
                    && !ctx.input(|i| i.pointer.any_down() || i.pointer.any_click())
                {
                    keep.request_focus();
                    focus_assigned = true;
                }
                if keep.clicked() {
                    choice = Some(Choice::Keep);
                }
                if ui
                    .add_enabled(
                        !saving && self.can_save_and_switch(),
                        egui::Button::new("Save and switch"),
                    )
                    .clicked()
                {
                    choice = Some(Choice::Save);
                }
                if ui
                    .add_enabled(
                        !saving && self.foreground_idle(),
                        egui::Button::new(RichText::new("Discard and switch").color(DANGER)),
                    )
                    .clicked()
                {
                    choice = Some(Choice::Discard);
                }
            });
        });
        if let Some(transition) = &mut self.profile_switch {
            transition.focus_keep = !focus_assigned && focus_keep;
        }
        if focus_keep && !focus_assigned && !saving {
            ctx.request_repaint();
        }
        if !saving && response.should_close() {
            choice = Some(Choice::Keep);
        }
        if let Some(choice) = choice {
            self.resolve_profile_switch(choice);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        desktop::{App, worker},
        model::Profile,
        protocol::{Request, Response},
    };
    use std::sync::mpsc::{self, Receiver, Sender};
    use uuid::Uuid;

    fn fixture() -> (
        App,
        Receiver<Request>,
        Sender<worker::Event>,
        tempfile::TempDir,
        Uuid,
    ) {
        let dir = tempfile::tempdir().unwrap();
        let (tx, requests) = mpsc::channel();
        let (events, rx) = mpsc::channel();
        let mut app = App::new(dir.path().into(), tx, rx);
        let mut original = Profile::new("Desktop").unwrap();
        original.revision = 1;
        let mut target = Profile::new("Gaming").unwrap();
        target.revision = 1;
        let id = target.id;
        app.editor.snapshot.profiles = vec![original.clone(), target];
        app.editor.snapshot.selected = Some(original.id);
        app.editor.draft = Some(original);
        (app, requests, events, dir, id)
    }
    fn edit(app: &mut App) {
        app.editor.draft.as_mut().unwrap().name = "Edited desktop".into();
        app.editor.dirty = true;
    }
    fn saved(app: &mut App, events: &Sender<worker::Event>, submitted: Profile) {
        let mut snapshot = app.editor.snapshot.clone();
        let mut profile = submitted.clone();
        profile.revision += 1;
        let id = profile.id;
        *snapshot.profiles.iter_mut().find(|p| p.id == id).unwrap() = profile;
        events
            .send(worker::Event::Reply {
                request: Some(Request::SaveProfile {
                    expected_revision: submitted.revision,
                    profile: submitted,
                }),
                result: Ok(Response::Snapshot(Box::new(snapshot))),
            })
            .unwrap();
        app.receive();
    }
    fn submitted(requests: &Receiver<Request>) -> Profile {
        match requests.try_recv().unwrap() {
            Request::SaveProfile {
                profile,
                expected_revision,
            } => {
                assert_eq!(profile.revision, expected_revision);
                profile
            }
            other => panic!("unexpected request {other:?}"),
        }
    }
    #[test]
    fn dirty_switch_offers_choice_and_keep_preserves_draft() {
        let (mut app, requests, _, _dir, target) = fixture();
        edit(&mut app);
        let before = app.editor.draft.clone();
        app.switch_profile(target);
        assert_eq!(app.profile_switch.as_ref().unwrap().target, target);
        assert_eq!(app.editor.draft, before);
        app.resolve_profile_switch(Choice::Keep);
        assert!(app.profile_switch.is_none());
        assert!(app.editor.dirty);
        assert_eq!(app.editor.draft, before);
        assert!(requests.try_recv().is_err());
    }
    #[test]
    fn same_profile_and_unknown_target_never_clear_edits() {
        let (mut app, _, _, _dir, _) = fixture();
        edit(&mut app);
        let before = app.editor.draft.clone();
        app.switch_profile(before.as_ref().unwrap().id);
        assert!(app.profile_switch.is_none());
        assert!(app.notice.is_none());
        app.switch_profile(Uuid::new_v4());
        assert!(app.profile_switch.is_none());
        assert_eq!(app.editor.draft, before);
        assert!(app.editor.dirty);
    }
    #[test]
    fn clean_and_discard_switch_only_the_editor() {
        let (mut app, requests, _, _dir, target) = fixture();
        let active = app.editor.snapshot.selected;
        app.switch_profile(target);
        assert_eq!(app.editor.draft.as_ref().unwrap().id, target);
        assert!(app.profile_switch.is_none());
        edit(&mut app);
        app.switch_profile(active.unwrap());
        app.resolve_profile_switch(Choice::Discard);
        assert_eq!(app.editor.draft.as_ref().unwrap().id, active.unwrap());
        assert_eq!(app.editor.snapshot.selected, active);
        assert!(!app.editor.dirty);
        assert!(requests.try_recv().is_err());
    }
    #[test]
    fn save_switch_waits_for_matching_acknowledgement() {
        let (mut app, requests, events, _dir, target) = fixture();
        let active = app.editor.snapshot.selected;
        edit(&mut app);
        app.switch_profile(target);
        app.resolve_profile_switch(Choice::Save);
        let profile = submitted(&requests);
        assert_eq!(app.editor.draft.as_ref().unwrap().id, profile.id);
        app.resolve_profile_switch(Choice::Discard);
        app.resolve_profile_switch(Choice::Keep);
        assert!(app.profile_switch.is_some());
        saved(&mut app, &events, profile);
        assert_eq!(app.editor.draft.as_ref().unwrap().id, target);
        assert!(!app.editor.dirty);
        assert!(app.profile_switch.is_none());
        assert_eq!(app.editor.snapshot.selected, active);
        assert!(requests.try_recv().is_err());
    }
    #[test]
    fn failed_save_keeps_edits_and_allows_retry() {
        let (mut app, requests, events, _dir, target) = fixture();
        edit(&mut app);
        app.switch_profile(target);
        app.resolve_profile_switch(Choice::Save);
        let profile = submitted(&requests);
        events
            .send(worker::Event::Reply {
                request: Some(Request::SaveProfile {
                    expected_revision: profile.revision,
                    profile: profile.clone(),
                }),
                result: Err("Temporary service failure".into()),
            })
            .unwrap();
        app.receive();
        assert!(app.editor.dirty);
        assert_eq!(app.editor.draft.as_ref(), Some(&profile));
        let transition = app.profile_switch.as_ref().unwrap();
        assert!(transition.submitted.is_none());
        assert_eq!(
            transition.error.as_deref(),
            Some("Temporary service failure")
        );
        app.resolve_profile_switch(Choice::Save);
        saved(&mut app, &events, submitted(&requests));
        assert_eq!(app.editor.draft.as_ref().unwrap().id, target);
    }
    #[test]
    fn newer_edits_during_save_are_not_discarded_and_can_be_saved_again() {
        let (mut app, requests, events, _dir, target) = fixture();
        edit(&mut app);
        app.switch_profile(target);
        app.resolve_profile_switch(Choice::Save);
        let profile = submitted(&requests);
        app.editor.draft.as_mut().unwrap().name = "Even newer edits".into();
        saved(&mut app, &events, profile);
        assert!(app.editor.dirty);
        assert_eq!(app.editor.draft.as_ref().unwrap().name, "Even newer edits");
        assert_eq!(app.editor.draft.as_ref().unwrap().revision, 2);
        assert!(app.profile_switch.as_ref().unwrap().submitted.is_none());
        app.resolve_profile_switch(Choice::Save);
        saved(&mut app, &events, submitted(&requests));
        assert_eq!(app.editor.draft.as_ref().unwrap().id, target);
    }
    #[test]
    fn unrelated_save_acknowledgement_cannot_switch() {
        let (mut app, requests, events, _dir, target) = fixture();
        edit(&mut app);
        app.switch_profile(target);
        app.resolve_profile_switch(Choice::Save);
        let profile = submitted(&requests);
        let other = app
            .editor
            .snapshot
            .profiles
            .iter()
            .find(|p| p.id == target)
            .unwrap()
            .clone();
        saved(&mut app, &events, other);
        assert!(app.editor.dirty);
        assert_eq!(app.editor.draft.as_ref().unwrap().id, profile.id);
        assert!(app.profile_switch.as_ref().unwrap().submitted.is_some());
        saved(&mut app, &events, profile);
        assert_eq!(app.editor.draft.as_ref().unwrap().id, target);
    }
    #[test]
    fn deleted_target_during_save_preserves_the_saved_profile() {
        let (mut app, requests, events, _dir, target) = fixture();
        edit(&mut app);
        app.switch_profile(target);
        app.resolve_profile_switch(Choice::Save);
        let profile = submitted(&requests);
        app.editor.snapshot.profiles.retain(|p| p.id != target);
        saved(&mut app, &events, profile.clone());
        assert_eq!(app.editor.draft.as_ref().unwrap().id, profile.id);
        assert!(!app.editor.dirty);
        assert!(app.profile_switch.as_ref().unwrap().error.is_some());
        app.resolve_profile_switch(Choice::Keep);
        assert!(app.profile_switch.is_none());
    }
    #[test]
    fn invalid_draft_or_stopped_worker_preserves_edits() {
        let (mut app, requests, _, _dir, target) = fixture();
        edit(&mut app);
        app.editor.draft.as_mut().unwrap().name.clear();
        app.switch_profile(target);
        app.resolve_profile_switch(Choice::Save);
        assert!(requests.try_recv().is_err());
        assert!(app.profile_switch.as_ref().unwrap().error.is_some());
        app.editor.draft.as_mut().unwrap().name = "Valid again".into();
        drop(requests);
        app.resolve_profile_switch(Choice::Save);
        assert!(app.editor.dirty);
        assert!(app.profile_switch.as_ref().unwrap().submitted.is_none());
        assert!(app.profile_switch.as_ref().unwrap().error.is_some());
    }
    #[test]
    fn pending_request_blocks_competing_save_and_deleted_target_blocks_discard() {
        let (mut app, requests, _, _dir, target) = fixture();
        edit(&mut app);
        app.switch_profile(target);
        app.pending = 1;
        app.resolve_profile_switch(Choice::Save);
        assert!(requests.try_recv().is_err());
        app.editor.snapshot.profiles.retain(|p| p.id != target);
        app.resolve_profile_switch(Choice::Discard);
        assert!(app.editor.dirty);
        assert_eq!(app.editor.draft.as_ref().unwrap().name, "Edited desktop");
    }
    #[test]
    fn ordinary_save_confirmation_completes_the_requested_switch_once() {
        let (mut app, requests, events, _dir, target) = fixture();
        edit(&mut app);
        app.save(&eframe::egui::Context::default());
        let profile = submitted(&requests);
        app.switch_profile(target);
        assert!(app.profile_switch.is_some());
        saved(&mut app, &events, profile);
        assert!(app.profile_switch.is_none());
        assert_eq!(app.editor.draft.as_ref().unwrap().id, target);
        assert!(requests.try_recv().is_err());
    }
    #[test]
    fn ordinary_save_with_newer_edits_keeps_the_switch_choice_open() {
        let (mut app, requests, events, _dir, target) = fixture();
        edit(&mut app);
        app.save(&eframe::egui::Context::default());
        let profile = submitted(&requests);
        app.editor.draft.as_mut().unwrap().name = "Even newer edits".into();
        app.switch_profile(target);
        saved(&mut app, &events, profile);
        assert!(app.profile_switch.is_some());
        assert_eq!(app.editor.draft.as_ref().unwrap().name, "Even newer edits");
        assert_eq!(app.editor.draft.as_ref().unwrap().revision, 2);
        assert!(app.editor.dirty);
        assert!(requests.try_recv().is_err());
    }
    #[test]
    fn ordinary_pending_save_blocks_discarding_the_source_for_a_switch() {
        let (mut app, requests, _events, _dir, target) = fixture();
        edit(&mut app);
        app.save(&eframe::egui::Context::default());
        let profile = submitted(&requests);
        app.switch_profile(target);
        app.resolve_profile_switch(Choice::Discard);
        assert!(app.profile_switch.is_some());
        assert_eq!(app.editor.draft.as_ref(), Some(&profile));
        assert!(app.editor.dirty);
    }
    #[test]
    fn already_clean_switch_source_does_not_need_another_save() {
        let (mut app, requests, _events, _dir, target) = fixture();
        edit(&mut app);
        app.switch_profile(target);
        app.editor.discard();
        app.resolve_profile_switch(Choice::Save);
        assert_eq!(app.editor.draft.as_ref().unwrap().id, target);
        assert!(app.profile_switch.is_none());
        assert!(requests.try_recv().is_err());
    }
    #[test]
    fn unexpected_successful_save_response_unlocks_switch_retry_without_losing_edits() {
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
            let (mut app, requests, events, _dir, target) = fixture();
            edit(&mut app);
            app.switch_profile(target);
            app.resolve_profile_switch(Choice::Save);
            let profile = submitted(&requests);
            events
                .send(worker::Event::Reply {
                    request: Some(Request::SaveProfile {
                        expected_revision: profile.revision,
                        profile: profile.clone(),
                    }),
                    result: Ok(response),
                })
                .unwrap();
            app.receive();
            let transition = app.profile_switch.as_ref().unwrap();
            assert!(transition.submitted.is_none());
            assert!(transition.error.is_some());
            assert_eq!(app.editor.draft, Some(profile));
            assert!(app.editor.dirty && app.notice.as_ref().unwrap().1);
            assert!(requests.try_recv().is_err());
            app.resolve_profile_switch(Choice::Save);
            assert!(matches!(
                requests.try_recv().unwrap(),
                Request::SaveProfile { .. }
            ));
        }
    }
}
