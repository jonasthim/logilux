//! Live camera intents and reversible, readback-checked preview history.
use crate::camera::{
    CameraControl,
    control::Adjustment,
    control_helper::{ControlCommand, ControlReply},
};
use crate::model::Profile;
use std::{
    collections::{BTreeSet, VecDeque},
    time::{Duration, Instant},
};
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Context {
    pub profile: Uuid,
    pub device: String,
    pub epoch: u64,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum AfterRestore {
    Discard,
    Switch(Uuid),
    Close,
}
struct Queued {
    context: Context,
    id: u32,
    value: i32,
    due: Instant,
}
#[derive(Clone)]
struct Undo {
    context: Context,
    id: u32,
    previous: i32,
    after: i32,
    sequence: u64,
    reenabled: Vec<u32>,
}
struct Flight {
    context: Context,
    command: ControlCommand,
    before: Vec<CameraControl>,
    restoring: bool,
}
struct Save {
    profile: Profile,
    source: Uuid,
    boundary: u64,
}
#[derive(Default)]
pub(super) struct State {
    selected: Option<Context>,
    queue: VecDeque<Queued>,
    flight: Option<Flight>,
    history: Vec<Undo>,
    touched: BTreeSet<(Context, u32)>,
    needs_read: BTreeSet<Context>,
    restore: Option<AfterRestore>,
    save: Option<Save>,
    apply: Option<(Uuid, String, u64)>,
    sequence: u64,
    pub error: Option<String>,
}
impl State {
    pub fn select(&mut self, context: Option<Context>) {
        if self.selected != context {
            self.queue.clear();
            self.selected = context;
        }
    }
    pub fn editable(&self, context: &Context) -> bool {
        self.restore.is_none() && !self.needs_read.contains(context)
    }
    pub fn touched(&self, context: &Context, id: u32) -> bool {
        self.touched.contains(&(context.clone(), id))
    }
    pub fn enqueue(&mut self, context: Context, id: u32, value: i32, now: Instant) {
        if self.selected.as_ref() != Some(&context) || !self.editable(&context) {
            return;
        }
        self.queue.retain(|q| q.context != context || q.id != id);
        self.touched.insert((context.clone(), id));
        self.queue.push_back(Queued {
            context,
            id,
            value,
            due: now + Duration::from_millis(75),
        });
        self.error = None;
    }
    pub fn busy(&self) -> bool {
        self.flight.is_some() || !self.queue.is_empty() || self.restore.is_some()
    }
    pub fn has_history(&self) -> bool {
        !self.history.is_empty()
    }
    pub fn restoring(&self) -> bool {
        self.restore.is_some()
    }
    pub fn fresh_read(&mut self, context: &Context, controls: &[CameraControl]) {
        if controls.iter().any(|c| c.current.is_some()) {
            self.needs_read.remove(context);
        }
    }
    pub fn next(
        &mut self,
        now: Instant,
        mut metadata: impl FnMut(&Context) -> Option<Vec<CameraControl>>,
    ) -> Option<ControlCommand> {
        if self.flight.is_some() {
            return None;
        }
        let (context, id, value, expected, restoring) = if self.restore.is_some() {
            if self.error.is_some() {
                return None;
            }
            let undo = self.history.last()?;
            (
                undo.context.clone(),
                undo.id,
                undo.previous,
                Some(undo.after),
                true,
            )
        } else {
            let q = self.queue.front()?;
            if now < q.due {
                return None;
            }
            let q = self.queue.pop_front()?;
            if self.selected.as_ref() != Some(&q.context) {
                self.queue.clear();
                return None;
            }
            (q.context, q.id, q.value, None, false)
        };
        if self.needs_read.contains(&context) {
            self.queue.clear();
            self.error =
                Some("Read camera controls again before changing or restoring values.".into());
            return None;
        }
        let Some(before) = metadata(&context) else {
            self.queue.clear();
            self.error=Some("The camera connection changed. Its previous values could not be restored; your draft is kept.".into());
            return None;
        };
        let Some(control) = before.iter().find(|c| c.id == id) else {
            self.queue.clear();
            self.error =
                Some("The camera no longer reports this control. Your draft is kept.".into());
            return None;
        };
        let Some(current) = control.current else {
            self.queue.clear();
            self.needs_read.insert(context);
            self.error =
                Some("The camera value is unreadable. Refresh controls before continuing.".into());
            return None;
        };
        if !restoring && let Err(error) = control.validate_value(value) {
            self.queue.clear();
            self.error = Some(error.to_string());
            return None;
        }
        let command = ControlCommand {
            device_id: context.device.clone(),
            intent: Uuid::new_v4(),
            id,
            value,
            expected_current: expected.unwrap_or(current),
        };
        self.flight = Some(Flight {
            context,
            command: command.clone(),
            before,
            restoring,
        });
        Some(command)
    }
    pub fn complete(&mut self, reply: &ControlReply) -> Option<(Context, Vec<CameraControl>)> {
        if self
            .flight
            .as_ref()
            .is_none_or(|f| f.command != reply.command)
        {
            return None;
        }
        if let Err(error) = reply.validate_for(&reply.command) {
            return self.failed(&reply.command, &error.to_string());
        }
        let flight = self.flight.take().expect("matched live camera command");
        match &reply.outcome {
            Adjustment::Verified { previous, controls } => {
                if flight.restoring {
                    if let Some(step) = self.history.pop() {
                        // Only an owned mode reversal can explain an automatic dependent
                        // value changing. A mode already restored elsewhere grants no such authority.
                        if *previous == step.after {
                            for id in step.reenabled {
                                if let Some(c) =
                                    controls.iter().find(|c| c.id == id && c.writable())
                                    && let Some(value) = c.current
                                    && let Some(undo) = self
                                        .history
                                        .iter_mut()
                                        .rev()
                                        .find(|u| u.context == step.context && u.id == id)
                                {
                                    undo.after = value;
                                }
                            }
                        }
                    }
                } else if *previous != reply.command.value {
                    self.sequence += 1;
                    let reenabled = flight
                        .before
                        .iter()
                        .filter(|c| {
                            c.id != reply.command.id
                                && c.writable()
                                && controls
                                    .iter()
                                    .any(|after| after.id == c.id && !after.writable())
                        })
                        .map(|c| c.id)
                        .collect();
                    self.history.push(Undo {
                        context: flight.context.clone(),
                        id: reply.command.id,
                        previous: *previous,
                        after: reply.command.value,
                        sequence: self.sequence,
                        reenabled,
                    });
                }
                Some((flight.context, controls.clone()))
            }
            Adjustment::Rejected { message } | Adjustment::Uncertain { message } => {
                if matches!(reply.outcome, Adjustment::Uncertain { .. })
                    && !flight.restoring
                    && reply.command.expected_current != reply.command.value
                {
                    self.sequence += 1;
                    self.history.push(Undo {
                        context: flight.context.clone(),
                        id: reply.command.id,
                        previous: reply.command.expected_current,
                        after: reply.command.value,
                        sequence: self.sequence,
                        reenabled: Vec::new(),
                    });
                }
                self.queue.clear();
                self.needs_read.insert(flight.context);
                self.error = Some(format!(
                    "Camera change could not be confirmed: {message}. Refresh controls before continuing. Your draft is kept."
                ));
                None
            }
        }
    }
    pub fn failed(
        &mut self,
        command: &ControlCommand,
        message: &str,
    ) -> Option<(Context, Vec<CameraControl>)> {
        self.complete(&ControlReply {
            command: command.clone(),
            outcome: Adjustment::Uncertain {
                message: message.into(),
            },
        })
    }
    pub fn begin_restore(&mut self, action: AfterRestore) {
        self.queue.clear();
        self.restore = Some(action);
        self.error = None;
    }
    pub fn cancel_restore(&mut self) {
        self.restore = None;
    }
    pub fn abandon_restore(&mut self) {
        if self.flight.is_none() {
            self.history.clear();
            self.needs_read.clear();
            self.error = None;
        }
    }
    pub fn take_finished(&mut self) -> Option<AfterRestore> {
        if self.flight.is_none() && self.history.is_empty() {
            let action = self.restore.take();
            if action.is_some() {
                self.touched.clear();
                self.error = None;
            }
            action
        } else {
            None
        }
    }
    pub fn apply_started(&mut self, profile: Uuid, device: &str) {
        self.apply = Some((profile, device.into(), self.sequence));
    }
    pub fn apply_completed(&mut self, profile: Uuid, device: &str, success: bool) {
        if self
            .apply
            .as_ref()
            .is_none_or(|(p, d, _)| *p != profile || d != device)
        {
            return;
        }
        let (_, _, boundary) = self.apply.take().expect("matching camera Apply");
        if success {
            self.history.retain(|u| {
                u.context.profile != profile || u.context.device != device || u.sequence > boundary
            });
            self.touched.retain(|(context, id)| {
                context.profile != profile
                    || context.device != device
                    || self
                        .history
                        .iter()
                        .any(|u| u.context == *context && u.id == *id)
                    || self
                        .queue
                        .iter()
                        .any(|q| q.context == *context && q.id == *id)
            });
        }
    }
    pub fn save_started(&mut self, profile: &Profile, source: Option<Uuid>) {
        if let Some(source) = source {
            self.save = Some(Save {
                profile: profile.clone(),
                source,
                boundary: self.sequence,
            });
        }
    }
    pub fn save_failed(&mut self, profile: &Profile) {
        if self.save.as_ref().is_some_and(|s| &s.profile == profile) {
            self.save = None;
        }
    }
    pub fn save_confirmed(&mut self, profile: &Profile) {
        if self.save.as_ref().is_none_or(|s| &s.profile != profile) {
            return;
        }
        let save = self.save.take().expect("matching camera save");
        let committed: BTreeSet<_> = self
            .history
            .iter()
            .filter(|u| u.context.profile == save.source && u.sequence <= save.boundary)
            .filter(|u| {
                self.history
                    .iter()
                    .rev()
                    .find(|last| {
                        last.context == u.context
                            && last.id == u.id
                            && last.sequence <= save.boundary
                    })
                    .is_some_and(|last| {
                        profile
                            .devices
                            .get(&u.context.device)
                            .and_then(|d| d.camera.get(&u.id))
                            == Some(&last.after)
                    })
            })
            .map(|u| (u.context.clone(), u.id))
            .collect();
        self.history.retain(|u| {
            u.sequence > save.boundary || !committed.contains(&(u.context.clone(), u.id))
        });
        self.touched.retain(|key| {
            !committed.contains(key)
                || self
                    .history
                    .iter()
                    .any(|u| (&u.context, u.id) == (&key.0, key.1))
                || self
                    .queue
                    .iter()
                    .any(|q| (&q.context, q.id) == (&key.0, key.1))
        });
    }
}

impl super::App {
    pub(super) fn camera_context(&self, device: &str) -> Option<Context> {
        Some(Context {
            profile: self.editor.draft.as_ref()?.id,
            device: device.into(),
            epoch: self.readings.connection_epoch(device)?,
        })
    }
    pub(super) fn queue_camera_change(&mut self, device: &str, id: u32, value: i32, now: Instant) {
        if let Some(context) = self.camera_context(device) {
            self.camera_live.select(Some(context.clone()));
            self.camera_live.enqueue(context, id, value, now);
        }
    }
    pub(super) fn camera_request_failed(
        &mut self,
        request: Option<&crate::protocol::Request>,
        message: &str,
    ) {
        match request {
            Some(crate::protocol::Request::SetCameraControl(command)) => {
                self.camera_live.failed(command, message);
            }
            Some(crate::protocol::Request::SaveProfile { profile, .. }) => {
                self.camera_live.save_failed(profile)
            }
            Some(crate::protocol::Request::ApplyDevice {
                profile_id,
                device_id,
                ..
            }) => {
                self.camera_live
                    .apply_completed(*profile_id, device_id, false);
                self.readings.failed(device_id, message);
            }
            _ => {}
        }
    }
    pub(super) fn camera_control_reply(&mut self, reply: &ControlReply) {
        if self.camera_live.flight.as_ref().is_some_and(|flight| {
            self.readings.connection_epoch(&flight.context.device) != Some(flight.context.epoch)
        }) {
            let message = "The camera connection changed before the change was confirmed. Your draft and restoration history are kept.";
            self.camera_live.failed(&reply.command, message);
            self.readings.failed(&reply.command.device_id, message);
            self.notice = Some((message.into(), true));
            return;
        }
        if let Some((context, controls)) = self.camera_live.complete(reply) {
            if self.readings.connection_epoch(&context.device) == Some(context.epoch) {
                self.readings.observe(
                    &crate::protocol::Response::CameraControls {
                        device_id: context.device,
                        controls,
                    },
                    std::time::SystemTime::now(),
                );
            }
        } else if let Some(message) = &self.camera_live.error {
            self.readings.failed(&reply.command.device_id, message);
            self.notice = Some((message.clone(), true));
        }
    }
    pub(super) fn drive_camera_live(&mut self, ctx: &eframe::egui::Context, now: Instant) {
        let selected = self
            .camera_preview_device(ctx)
            .and_then(|device| self.camera_context(&device));
        self.camera_live.select(selected);
        if self.camera_live.restoring() && self.pending == 0 && !self.connected {
            self.camera_live.error=Some("The device service is unavailable. Reconnect before restoring camera values; your draft is kept.".into());
        }
        if self.pending == 0 && self.connected && !self.topology_pending {
            let readings = &self.readings;
            let devices = &self.editor.snapshot.devices;
            if let Some(command) = self.camera_live.next(now, |context| {
                (readings.connection_epoch(&context.device) == Some(context.epoch)
                    && devices
                        .iter()
                        .filter(|d| d.id == context.device && d.kind == "CAMERA")
                        .count()
                        == 1)
                    .then(|| readings.cameras.get(&context.device).cloned())
                    .flatten()
            }) {
                self.send(crate::protocol::Request::SetCameraControl(command));
            }
        }
        if let Some(action) = self.camera_live.take_finished() {
            match action {
                AfterRestore::Discard => self.editor.discard(),
                AfterRestore::Switch(target) => {
                    if self.editor.snapshot.profiles.iter().any(|p| p.id == target) {
                        self.editor.select_profile(target);
                        self.profile_switch = None;
                    } else {
                        self.notice=Some(("Camera restored, but the destination profile was removed. Your draft is kept.".into(),true));
                    }
                }
                AfterRestore::Close => {
                    self.editor.dirty = false;
                    self.macro_dirty = false;
                    self.close_requested = false;
                    ctx.send_viewport_cmd(eframe::egui::ViewportCommand::Close);
                }
            }
        }
        if self.camera_live.busy() {
            ctx.request_repaint_after(Duration::from_millis(25));
        }
    }
    pub(super) fn camera_restore_dialog(&mut self, ctx: &eframe::egui::Context) {
        use super::{egui, widgets};
        egui::Modal::new(egui::Id::unique("restore_camera_changes")).show(ctx,|ui| {
            ui.set_width((ctx.content_rect().width()-96.).min(540.));
            ui.heading("Restore camera before discarding");
            ui.label("Previous camera values are restored in reverse order. Profile edits stay open until restoration completes.");
            if matches!(self.preview.client.phase(),crate::camera::preview_client::Phase::Starting|crate::camera::preview_client::Phase::Live) && ui.button("Stop preview").clicked() { self.preview.stop(); }
            if let Some(error)=self.camera_live.error.clone() {
                ui.colored_label(super::DANGER,error);
                ui.label("Leaving changes keeps any current or unconfirmed camera values.");
                ui.horizontal_wrapped(|ui| {
                    if ui.add_enabled(self.pending==0,egui::Button::new("Refresh and retry")).clicked()
                        && let Some(step)=self.camera_live.history.last() {
                            let id=step.context.device.clone();
                            self.send(crate::protocol::Request::CameraControls{device_id:id});
                            // Read completes before next dispatch; stale epochs remain fenced.
                            self.camera_live.error=None;
                    }
                    if ui.add_enabled(self.pending==0,egui::Button::new("Leave camera changes and discard")).clicked() { self.camera_live.abandon_restore(); }
                });
            } else { ui.horizontal(|ui| {ui.spinner();ui.label("Restoring camera…");}); }
            if ui.add(widgets::primary("Keep editing")).clicked() {
                self.camera_live.cancel_restore(); self.close_requested=false; self.profile_switch=None;
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn context() -> Context {
        Context {
            profile: Uuid::new_v4(),
            device: "camera".into(),
            epoch: 1,
        }
    }
    pub(super) fn controls(value: i32) -> Vec<CameraControl> {
        vec![CameraControl {
            id: 1,
            name: "Brightness".into(),
            kind: 1,
            minimum: 0,
            maximum: 1000,
            step: 1,
            default: 10,
            current: Some(value),
            flags: 0,
            menu: Default::default(),
        }]
    }
    fn ready(s: &mut State, c: &Context, value: i32, now: Instant) -> ControlCommand {
        s.next(now + Duration::from_secs(1), |ctx| {
            (ctx == c).then(|| controls(value))
        })
        .unwrap()
    }
    fn verified(
        s: &mut State,
        command: &ControlCommand,
        previous: i32,
        metadata: Vec<CameraControl>,
    ) {
        s.complete(&ControlReply {
            command: command.clone(),
            outcome: Adjustment::Verified {
                previous,
                controls: metadata,
            },
        });
    }
    #[test]
    fn debounce_coalesces_hundred_gestures_and_keeps_one_flight() {
        let c = context();
        let mut s = State::default();
        let now = Instant::now();
        s.select(Some(c.clone()));
        for value in 1..=100 {
            s.enqueue(c.clone(), 1, value, now);
        }
        assert!(
            s.next(now + Duration::from_millis(74), |_| Some(controls(0)))
                .is_none()
        );
        let a = ready(&mut s, &c, 0, now);
        assert_eq!(a.value, 100);
        assert_eq!(a.expected_current, 0);
        s.enqueue(c.clone(), 1, 200, now);
        assert!(
            s.next(now + Duration::from_secs(2), |_| Some(controls(0)))
                .is_none()
        );
        verified(&mut s, &a, 0, controls(100));
        let b = ready(&mut s, &c, 100, now);
        assert_eq!(b.value, 200);
        assert_ne!(a.intent, b.intent);
    }
    #[test]
    fn discard_waits_for_inflight_then_restores_in_reverse() {
        let c = context();
        let mut s = State::default();
        let now = Instant::now();
        s.select(Some(c.clone()));
        s.enqueue(c.clone(), 1, 20, now);
        let a = ready(&mut s, &c, 10, now);
        s.begin_restore(AfterRestore::Close);
        assert_eq!(s.take_finished(), None);
        verified(&mut s, &a, 10, controls(20));
        let undo = ready(&mut s, &c, 20, now);
        assert_eq!((undo.value, undo.expected_current), (10, 20));
        assert_eq!(s.take_finished(), None);
        verified(&mut s, &undo, 20, controls(10));
        assert_eq!(s.take_finished(), Some(AfterRestore::Close));
    }
    #[test]
    fn navigation_cancels_unsent_but_retains_inflight_history() {
        let c = context();
        let mut s = State::default();
        let now = Instant::now();
        s.select(Some(c.clone()));
        s.enqueue(c.clone(), 1, 20, now);
        let a = ready(&mut s, &c, 10, now);
        s.enqueue(c.clone(), 1, 30, now);
        s.select(None);
        verified(&mut s, &a, 10, controls(20));
        assert!(!s.busy());
        assert!(s.has_history());
        assert!(
            s.next(now + Duration::from_secs(1), |_| Some(controls(20)))
                .is_none()
        );
        s.begin_restore(AfterRestore::Discard);
        assert_eq!(ready(&mut s, &c, 20, now).value, 10);
    }
    #[test]
    fn uncertain_requires_fresh_read_and_never_retries_edit() {
        let c = context();
        let mut s = State::default();
        let now = Instant::now();
        s.select(Some(c.clone()));
        s.enqueue(c.clone(), 1, 20, now);
        let a = ready(&mut s, &c, 10, now);
        s.complete(&ControlReply {
            command: a,
            outcome: Adjustment::Uncertain {
                message: "timeout".into(),
            },
        });
        s.enqueue(c.clone(), 1, 30, now);
        assert!(!s.busy());
        assert!(s.has_history());
        assert!(!s.editable(&c));
        s.fresh_read(&c, &[]);
        assert!(!s.editable(&c));
        s.fresh_read(&c, &controls(20));
        assert!(s.editable(&c));
        assert!(
            s.next(now + Duration::from_secs(1), |_| Some(controls(20)))
                .is_none()
        );
        s.begin_restore(AfterRestore::Discard);
        let undo = ready(&mut s, &c, 20, now);
        assert_eq!(undo.value, 10);
    }
    #[test]
    fn disconnected_history_is_not_written_or_discarded() {
        let c = context();
        let mut s = State::default();
        let now = Instant::now();
        s.select(Some(c.clone()));
        s.enqueue(c.clone(), 1, 20, now);
        let a = ready(&mut s, &c, 10, now);
        verified(&mut s, &a, 10, controls(20));
        s.begin_restore(AfterRestore::Switch(Uuid::new_v4()));
        assert!(s.next(now + Duration::from_secs(1), |_| None).is_none());
        assert!(s.error.is_some());
        assert!(s.has_history());
        assert_eq!(s.take_finished(), None);
    }
    #[test]
    fn failed_restore_preserves_history_and_requires_deliberate_retry() {
        let c = context();
        let mut s = State::default();
        let now = Instant::now();
        s.select(Some(c.clone()));
        s.enqueue(c.clone(), 1, 20, now);
        let a = ready(&mut s, &c, 10, now);
        verified(&mut s, &a, 10, controls(20));
        s.begin_restore(AfterRestore::Discard);
        let undo = ready(&mut s, &c, 20, now);
        s.complete(&ControlReply {
            command: undo,
            outcome: Adjustment::Rejected {
                message: "changed elsewhere".into(),
            },
        });
        assert!(s.has_history());
        assert_eq!(s.take_finished(), None);
        assert!(
            s.next(now + Duration::from_secs(1), |_| Some(controls(35)))
                .is_none()
        );
        s.cancel_restore();
        assert!(!s.restoring());
        assert!(s.has_history());
    }
    #[test]
    fn already_restored_reply_finishes_without_losing_baseline() {
        let c = context();
        let mut s = State::default();
        let now = Instant::now();
        s.select(Some(c.clone()));
        s.enqueue(c.clone(), 1, 20, now);
        let a = ready(&mut s, &c, 10, now);
        verified(&mut s, &a, 10, controls(20));
        s.begin_restore(AfterRestore::Discard);
        let undo = ready(&mut s, &c, 10, now);
        assert_eq!(undo.expected_current, 20);
        verified(&mut s, &undo, 10, controls(10));
        assert_eq!(s.take_finished(), Some(AfterRestore::Discard));
    }
    #[test]
    fn profile_or_connection_change_retires_queued_writes() {
        let c = context();
        let mut s = State::default();
        let now = Instant::now();
        s.select(Some(c.clone()));
        s.enqueue(c.clone(), 1, 20, now);
        let mut next = c.clone();
        next.profile = Uuid::new_v4();
        s.select(Some(next.clone()));
        assert!(
            s.next(now + Duration::from_secs(1), |_| Some(controls(10)))
                .is_none()
        );
        s.enqueue(next.clone(), 1, 30, now);
        next.epoch += 1;
        s.select(Some(next));
        assert!(
            s.next(now + Duration::from_secs(1), |_| Some(controls(10)))
                .is_none()
        );
        assert!(!s.has_history());
    }
    #[test]
    fn wrong_intent_cannot_release_an_owned_flight() {
        let c = context();
        let mut s = State::default();
        let now = Instant::now();
        s.select(Some(c.clone()));
        s.enqueue(c.clone(), 1, 20, now);
        let a = ready(&mut s, &c, 10, now);
        let mut wrong = a.clone();
        wrong.intent = Uuid::new_v4();
        verified(&mut s, &wrong, 10, controls(20));
        assert!(s.busy());
        assert!(!s.has_history());
        verified(&mut s, &a, 10, controls(20));
        assert!(!s.busy());
        assert!(s.has_history());
    }
    #[test]
    fn save_ack_commits_only_history_before_its_boundary() {
        let mut p = Profile::new("Desktop").unwrap();
        let mut c = context();
        c.profile = p.id;
        let mut s = State::default();
        let now = Instant::now();
        s.select(Some(c.clone()));
        s.enqueue(c.clone(), 1, 20, now);
        let a = ready(&mut s, &c, 10, now);
        verified(&mut s, &a, 10, controls(20));
        p.devices
            .entry(c.device.clone())
            .or_default()
            .camera
            .insert(1, 20);
        s.save_started(&p, Some(p.id));
        s.enqueue(c.clone(), 1, 30, now);
        let b = ready(&mut s, &c, 20, now);
        verified(&mut s, &b, 20, controls(30));
        s.save_confirmed(&p);
        s.begin_restore(AfterRestore::Discard);
        let undo = ready(&mut s, &c, 30, now);
        assert_eq!(undo.value, 20);
        verified(&mut s, &undo, 30, controls(20));
        assert_eq!(s.take_finished(), Some(AfterRestore::Discard));
    }
    #[test]
    fn failed_or_unrelated_save_retains_preview_history() {
        let c = context();
        let mut s = State::default();
        let now = Instant::now();
        s.select(Some(c.clone()));
        s.enqueue(c.clone(), 1, 20, now);
        let a = ready(&mut s, &c, 10, now);
        verified(&mut s, &a, 10, controls(20));
        let p = Profile::new("other").unwrap();
        s.save_started(&p, Some(c.profile));
        s.save_confirmed(&p);
        assert!(s.has_history());
    }
    #[test]
    fn automatic_mode_restoration_rebases_only_reenabled_manual_controls() {
        let c = context();
        let mut s = State::default();
        let now = Instant::now();
        s.select(Some(c.clone()));
        let mut before = controls(10);
        let mut mode = before[0].clone();
        mode.id = 2;
        mode.name = "Auto".into();
        mode.kind = 2;
        mode.maximum = 1;
        mode.current = Some(0);
        before.push(mode);
        s.enqueue(c.clone(), 1, 20, now);
        let a = s
            .next(now + Duration::from_secs(1), |_| Some(before.clone()))
            .unwrap();
        let mut manual = before.clone();
        manual[0].current = Some(20);
        verified(&mut s, &a, 10, manual.clone());
        s.enqueue(c.clone(), 2, 1, now);
        let b = s
            .next(now + Duration::from_secs(1), |_| Some(manual.clone()))
            .unwrap();
        let mut automatic = manual.clone();
        automatic[0].current = Some(25);
        automatic[0].flags = 0x10;
        automatic[1].current = Some(1);
        verified(&mut s, &b, 0, automatic.clone());
        s.begin_restore(AfterRestore::Discard);
        let undo_mode = s
            .next(now + Duration::from_secs(1), |_| Some(automatic.clone()))
            .unwrap();
        assert_eq!((undo_mode.id, undo_mode.value), (2, 0));
        let mut restored = manual.clone();
        restored[0].current = Some(25);
        verified(&mut s, &undo_mode, 1, restored.clone());
        let undo_manual = s
            .next(now + Duration::from_secs(1), |_| Some(restored.clone()))
            .unwrap();
        assert_eq!(
            (
                undo_manual.id,
                undo_manual.value,
                undo_manual.expected_current
            ),
            (1, 10, 25)
        );
    }
}

#[cfg(test)]
mod integration_tests {
    use super::*;
    use crate::{
        desktop::{App, DeviceTab, Page, profile_switch, worker},
        protocol::{Request, Response},
    };
    use std::sync::mpsc;
    fn fixture() -> (
        App,
        mpsc::Receiver<Request>,
        mpsc::Sender<worker::Event>,
        tempfile::TempDir,
    ) {
        let root = tempfile::tempdir().unwrap();
        let (tx, requests) = mpsc::channel();
        let (events, rx) = mpsc::channel();
        let mut app = App::new(root.path().into(), tx, rx);
        app.connected = true;
        app.page = Page::Device;
        app.tab = DeviceTab::Image;
        let p = Profile::new("Desktop").unwrap();
        app.editor.snapshot.profiles = vec![p.clone()];
        app.editor.draft = Some(p);
        app.editor.selected_device = Some("camera".into());
        app.editor.snapshot.devices = vec![crate::devices::Device {
            id: "camera".into(),
            model_id: "generated".into(),
            name: "Generated camera".into(),
            kind: "CAMERA".into(),
            usb_id: "046d:086b".into(),
            hid_path: None,
            capabilities: vec![],
            status: "Synthetic".into(),
            battery: None,
            hidpp: None,
        }];
        app.readings.observe(
            &Response::Snapshot(Box::new(app.editor.snapshot.clone())),
            std::time::SystemTime::now(),
        );
        app.readings.observe(
            &Response::CameraControls {
                device_id: "camera".into(),
                controls: super::tests::controls(10),
            },
            std::time::SystemTime::now(),
        );
        (app, requests, events, root)
    }
    fn edit(app: &mut App, now: Instant) {
        app.editor
            .draft
            .as_mut()
            .unwrap()
            .devices
            .entry("camera".into())
            .or_default()
            .camera
            .insert(1, 20);
        app.editor.dirty = true;
        app.queue_camera_change("camera", 1, 20, now);
    }
    fn command(rx: &mpsc::Receiver<Request>) -> ControlCommand {
        let Request::SetCameraControl(c) = rx.try_recv().unwrap() else {
            panic!("expected one live control command")
        };
        c
    }
    fn reply(
        app: &mut App,
        events: &mpsc::Sender<worker::Event>,
        command: ControlCommand,
        previous: i32,
    ) {
        let value = command.value;
        events
            .send(worker::Event::Reply {
                request: Some(Request::SetCameraControl(command.clone())),
                result: Ok(Response::CameraControl(ControlReply {
                    command,
                    outcome: Adjustment::Verified {
                        previous,
                        controls: super::tests::controls(value),
                    },
                })),
            })
            .unwrap();
        app.receive();
    }
    #[test]
    fn discard_clears_draft_overlay_even_when_camera_write_is_a_noop() {
        let (mut app, rx, events, _root) = fixture();
        let ctx = eframe::egui::Context::default();
        let now = Instant::now();
        let original = app.editor.snapshot.profiles.first_mut().unwrap();
        original
            .devices
            .entry("camera".into())
            .or_default()
            .camera
            .insert(1, 90);
        app.editor.draft = Some(original.clone());
        app.editor
            .draft
            .as_mut()
            .unwrap()
            .devices
            .get_mut("camera")
            .unwrap()
            .camera
            .insert(1, 10);
        app.editor.dirty = true;
        app.queue_camera_change("camera", 1, 10, now);
        app.drive_camera_live(&ctx, now + Duration::from_secs(1));
        reply(&mut app, &events, command(&rx), 10);
        assert!(!app.camera_live.has_history());
        app.discard_profile();
        assert!(!app.editor.dirty);
        assert!(
            !app.camera_live
                .touched(&app.camera_context("camera").unwrap(), 1)
        );
    }
    #[test]
    fn discard_does_not_clear_draft_before_hardware_restoration_ack() {
        let (mut app, rx, events, _root) = fixture();
        let ctx = eframe::egui::Context::default();
        let now = Instant::now();
        edit(&mut app, now);
        app.drive_camera_live(&ctx, now + Duration::from_secs(1));
        let forward = command(&rx);
        reply(&mut app, &events, forward, 10);
        app.discard_profile();
        assert!(app.editor.dirty);
        app.drive_camera_live(&ctx, now + Duration::from_secs(2));
        let undo = command(&rx);
        assert_eq!(undo.value, 10);
        assert!(app.editor.dirty);
        reply(&mut app, &events, undo, 20);
        app.drive_camera_live(&ctx, now + Duration::from_secs(3));
        assert!(!app.editor.dirty);
        assert!(!app.camera_live.has_history());
    }
    #[test]
    fn profile_switch_waits_for_camera_restoration() {
        let (mut app, rx, events, _root) = fixture();
        let other = Profile::new("Other").unwrap();
        let target = other.id;
        app.editor.snapshot.profiles.push(other);
        let ctx = eframe::egui::Context::default();
        let now = Instant::now();
        edit(&mut app, now);
        app.drive_camera_live(&ctx, now + Duration::from_secs(1));
        reply(&mut app, &events, command(&rx), 10);
        let source = app.editor.draft.as_ref().unwrap().id;
        app.switch_profile(target);
        app.resolve_profile_switch(profile_switch::Choice::Discard);
        assert_eq!(app.editor.draft.as_ref().unwrap().id, source);
        app.drive_camera_live(&ctx, now + Duration::from_secs(2));
        reply(&mut app, &events, command(&rx), 20);
        app.drive_camera_live(&ctx, now + Duration::from_secs(3));
        assert_eq!(app.editor.draft.as_ref().unwrap().id, target);
    }
    #[test]
    fn close_waits_for_restoration_and_late_reply_cannot_prove_reconnected_camera() {
        let (mut app, rx, events, _root) = fixture();
        let ctx = eframe::egui::Context::default();
        let now = Instant::now();
        edit(&mut app, now);
        app.drive_camera_live(&ctx, now + Duration::from_secs(1));
        let forward = command(&rx);
        app.camera_live.begin_restore(AfterRestore::Close);
        assert!(app.editor.dirty);
        reply(&mut app, &events, forward, 10);
        app.drive_camera_live(&ctx, now + Duration::from_secs(2));
        let undo = command(&rx);
        assert!(app.editor.dirty);
        app.readings.topology_changed(&[], &[], true);
        reply(&mut app, &events, undo, 20);
        assert!(!app.readings.cameras.contains_key("camera"));
        app.drive_camera_live(&ctx, now + Duration::from_secs(3));
        assert!(app.editor.dirty);
        assert!(app.camera_live.has_history());
    }
    #[test]
    fn explicit_apply_commits_old_preview_then_reads_before_newer_queued_edit() {
        let (mut app, rx, events, _root) = fixture();
        let ctx = eframe::egui::Context::default();
        let now = Instant::now();
        edit(&mut app, now);
        app.drive_camera_live(&ctx, now + Duration::from_secs(1));
        reply(&mut app, &events, command(&rx), 10);
        let profile = app.editor.draft.as_mut().unwrap();
        profile
            .devices
            .get_mut("camera")
            .unwrap()
            .camera
            .insert(1, 30);
        let saved = profile.clone();
        app.editor.snapshot.profiles = vec![saved.clone()];
        app.editor.dirty = false;
        let request = Request::ApplyDevice {
            profile_id: saved.id,
            device_id: "camera".into(),
            expected_revision: saved.revision,
        };
        app.send(request.clone());
        assert!(matches!(
            rx.try_recv().unwrap(),
            Request::ApplyDevice { .. }
        ));
        app.editor
            .draft
            .as_mut()
            .unwrap()
            .devices
            .get_mut("camera")
            .unwrap()
            .camera
            .insert(1, 40);
        app.editor.dirty = true;
        app.queue_camera_change("camera", 1, 40, now);
        events
            .send(worker::Event::Reply {
                request: Some(request),
                result: Ok(Response::Applied(crate::protocol::AppliedDevice {
                    profile_id: saved.id,
                    revision: saved.revision,
                    report: crate::devices::ApplyReport {
                        device_id: "camera".into(),
                        applied: vec!["readback verified".into()],
                        ..Default::default()
                    },
                })),
            })
            .unwrap();
        app.receive();
        assert!(!app.camera_live.has_history());
        assert!(app.camera_live.busy());
        assert!(app.editor.dirty);
        assert!(
            matches!(rx.try_recv().unwrap(),Request::CameraControls{device_id} if device_id=="camera")
        );
        assert!(!app.readings.cameras.contains_key("camera"));
    }
    #[test]
    fn save_keeps_apply_pending_only_for_camera_values_not_observed_live() {
        for previewed in [false, true] {
            let (mut app, rx, events, _root) = fixture();
            let ctx = eframe::egui::Context::default();
            let now = Instant::now();
            if previewed {
                edit(&mut app, now);
                app.drive_camera_live(&ctx, now + Duration::from_secs(1));
                reply(&mut app, &events, command(&rx), 10);
            } else {
                app.editor
                    .draft
                    .as_mut()
                    .unwrap()
                    .devices
                    .entry("camera".into())
                    .or_default()
                    .camera
                    .insert(1, 20);
                app.editor.dirty = true;
            }
            app.save();
            let Request::SaveProfile {
                profile,
                expected_revision,
            } = rx.try_recv().unwrap()
            else {
                panic!("save")
            };
            let id = profile.id;
            let mut snapshot = app.editor.snapshot.clone();
            let mut saved = profile.clone();
            saved.revision += 1;
            snapshot.profiles = vec![saved];
            events
                .send(worker::Event::Reply {
                    request: Some(Request::SaveProfile {
                        profile,
                        expected_revision,
                    }),
                    result: Ok(Response::Snapshot(Box::new(snapshot))),
                })
                .unwrap();
            app.receive();
            assert_eq!(
                app.pending_apply.contains(&(id, "camera".into())),
                !previewed
            );
            assert!(!app.camera_live.has_history());
        }
    }
    #[test]
    fn newer_draft_survives_old_readback_and_save_cannot_overtake_queue() {
        let (mut app, rx, events, _root) = fixture();
        let ctx = eframe::egui::Context::default();
        let now = Instant::now();
        edit(&mut app, now);
        app.save();
        assert!(rx.try_recv().is_err());
        app.drive_camera_live(&ctx, now + Duration::from_secs(1));
        let first = command(&rx);
        app.editor
            .draft
            .as_mut()
            .unwrap()
            .devices
            .get_mut("camera")
            .unwrap()
            .camera
            .insert(1, 30);
        app.queue_camera_change("camera", 1, 30, now);
        reply(&mut app, &events, first, 10);
        assert_eq!(
            app.editor.draft.as_ref().unwrap().devices["camera"].camera[&1],
            30
        );
        app.drive_camera_live(&ctx, now + Duration::from_secs(2));
        assert_eq!(command(&rx).value, 30);
    }
}
