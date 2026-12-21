//! Live camera intents and reversible, readback-checked preview history.
use crate::camera::{
    CameraControl,
    control::{Adjustment, VOLATILE, camera_dependency, show_mode_present},
    control_helper::{ControlCommand, ControlReply},
};
use crate::model::Profile;
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    time::{Duration, Instant},
};
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Context {
    pub profile: Uuid,
    pub device: String,
    pub epoch: u64,
    pub connection: String,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum AfterRestore {
    Discard,
    Switch(Uuid),
    Close,
    Delete(Uuid),
}
struct Queued {
    context: Context,
    id: u32,
    value: i32,
    due: Instant,
}
#[derive(Clone, PartialEq, Eq)]
enum UndoBaseline {
    Value(i32),
    Unavailable,
    VerifyCameraValues(BTreeMap<u32, i32>),
}

fn stable_camera_values(controls: &[CameraControl], mode: u32) -> Option<BTreeMap<u32, i32>> {
    controls
        .iter()
        .filter(|control| control.id != mode && control.writable() && control.flags & VOLATILE == 0)
        .map(|control| control.current.map(|value| (control.id, value)))
        .collect()
}

#[derive(Clone)]
struct Undo {
    context: Context,
    id: u32,
    baseline: UndoBaseline,
    after: i32,
    sequence: u64,
    commit_id: u32,
    commit_value: i32,
    dependent_controls: Vec<u32>,
}
struct Flight {
    context: Context,
    command: ControlCommand,
    before: Vec<CameraControl>,
    restoring: bool,
}
struct Save {
    profile: Profile,
    boundary: u64,
    display_boundary: u64,
}
#[derive(Default)]
pub(super) struct State {
    selected: Option<Context>,
    queue: VecDeque<Queued>,
    flight: Option<Flight>,
    history: Vec<Undo>,
    touched: BTreeMap<(Context, u32), u64>,
    needs_read: BTreeSet<Context>,
    restore: Option<(Option<Uuid>, AfterRestore)>,
    save: Option<Save>,
    apply: Option<(Uuid, String, u64)>,
    sequence: u64,
    edit_sequence: u64,
    pub error: Option<String>,
}
pub(super) struct EditSession {
    key: Uuid,
    last_request: Option<Instant>,
    last_confirmed: Option<Instant>,
    pub pending: bool,
    requested: BTreeSet<String>,
    ready: BTreeSet<String>,
    refreshed: BTreeSet<String>,
}

impl Default for EditSession {
    fn default() -> Self {
        Self {
            key: Uuid::new_v4(),
            last_request: None,
            last_confirmed: None,
            pending: false,
            requested: BTreeSet::new(),
            ready: BTreeSet::new(),
            refreshed: BTreeSet::new(),
        }
    }
}

impl State {
    fn editing_devices(&self) -> impl Iterator<Item = &String> {
        self.history
            .iter()
            .map(|undo| &undo.context.device)
            .chain(self.flight.iter().map(|flight| &flight.context.device))
            .chain(self.queue.iter().map(|step| &step.context.device))
    }

    fn next_device(&self) -> Option<&str> {
        if self.restoring() {
            self.restore_target()
                .map(|undo| undo.context.device.as_str())
        } else {
            self.queue.front().map(|step| step.context.device.as_str())
        }
    }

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
        self.touched.contains_key(&(context.clone(), id))
    }
    pub fn enqueue(&mut self, context: Context, id: u32, value: i32, now: Instant) {
        if self.selected.as_ref() != Some(&context) || !self.editable(&context) {
            return;
        }
        self.queue.retain(|q| q.context != context || q.id != id);
        self.edit_sequence += 1;
        self.touched
            .insert((context.clone(), id), self.edit_sequence);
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
    pub fn owns_profile(&self, profile: Uuid) -> bool {
        self.history.iter().any(|u| u.context.profile == profile)
            || self
                .flight
                .as_ref()
                .is_some_and(|f| f.context.profile == profile)
            || self.queue.iter().any(|q| q.context.profile == profile)
    }
    fn restore_target(&self) -> Option<&Undo> {
        let (profile, _) = self.restore?;
        self.history
            .iter()
            .rev()
            .find(|u| profile.is_none_or(|p| u.context.profile == p))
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
            let undo = self.restore_target()?;
            let UndoBaseline::Value(previous) = undo.baseline else {
                self.error=Some("A dependent camera baseline could not be verified. Keep editing or explicitly leave the camera changes.".into());
                return None;
            };
            (
                undo.context.clone(),
                undo.id,
                previous,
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
            connection: context.connection.clone(),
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
            Adjustment::Verified {
                previous,
                controls,
                before,
            } => {
                if flight.restoring {
                    if let Some(index) = self.history.iter().rposition(|u| {
                        u.context == flight.context
                            && u.id == reply.command.id
                            && u.baseline == UndoBaseline::Value(reply.command.value)
                            && u.after == reply.command.expected_current
                    }) {
                        let step = self.history.remove(index);
                        // A lost acknowledgement permits checking for the exact pre-write
                        // values. It cannot authorize rewriting additional controls.
                        if let Some(check) = self.history.iter().position(|u| {
                            u.sequence == step.sequence
                                && matches!(&u.baseline, UndoBaseline::VerifyCameraValues(expected)
                                    if stable_camera_values(controls, step.id).as_ref() == Some(expected))
                        }) {
                            self.history.remove(check);
                        }
                        // Only an owned mode reversal can explain an automatic dependent
                        // value changing. A mode already restored elsewhere grants no such authority.
                        if *previous == step.after {
                            for id in step.dependent_controls {
                                if let Some(c) =
                                    controls.iter().find(|c| c.id == id && c.writable())
                                    && let Some(value) = c.current
                                    && let Some(undo) = self
                                        .history
                                        .iter_mut()
                                        .rev()
                                        .find(|u| u.context == step.context && u.id == id)
                                    && before.iter().any(|baseline| {
                                        baseline.id == id
                                            && (!baseline.writable()
                                                || baseline.current == Some(undo.after))
                                    })
                                {
                                    undo.after = value;
                                }
                            }
                        }
                    }
                } else if *previous != reply.command.value {
                    self.sequence += 1;
                    let show_mode = show_mode_present(before);
                    let dependencies: Vec<_> = before
                        .iter()
                        .filter(|c| {
                            c.id != reply.command.id
                                && c.writable()
                                && controls.iter().any(|after| {
                                    after.id == c.id
                                        && (!after.writable()
                                            || (camera_dependency(c.id, show_mode)
                                                == Some(reply.command.id)
                                                && (c.flags | after.flags) & VOLATILE == 0
                                                && c.current.zip(after.current).is_some_and(
                                                    |(before, after)| before != after,
                                                )))
                                })
                        })
                        .collect();
                    let dependent_controls = dependencies.iter().map(|c| c.id).collect();
                    for baseline in dependencies {
                        let linked = self
                            .history
                            .iter()
                            .rev()
                            .find(|u| u.context == flight.context && u.id == baseline.id)
                            .is_some_and(|u| Some(u.after) == baseline.current);
                        if !linked {
                            self.history.push(Undo {
                                context: flight.context.clone(),
                                id: baseline.id,
                                baseline: baseline
                                    .current
                                    .map_or(UndoBaseline::Unavailable, UndoBaseline::Value),
                                after: controls
                                    .iter()
                                    .find(|c| c.id == baseline.id)
                                    .and_then(|c| c.current)
                                    .or(baseline.current)
                                    .unwrap_or_default(),
                                sequence: self.sequence,
                                commit_id: reply.command.id,
                                commit_value: reply.command.value,
                                dependent_controls: Vec::new(),
                            });
                        }
                    }
                    self.history.push(Undo {
                        context: flight.context.clone(),
                        id: reply.command.id,
                        baseline: UndoBaseline::Value(*previous),
                        after: reply.command.value,
                        sequence: self.sequence,
                        commit_id: reply.command.id,
                        commit_value: reply.command.value,
                        dependent_controls,
                    });
                }
                Some((flight.context, controls.clone()))
            }
            Adjustment::Rejected { message } | Adjustment::Uncertain { message, .. } => {
                if let Adjustment::Uncertain { before, .. } = &reply.outcome
                    && !flight.restoring
                    && reply.command.expected_current != reply.command.value
                {
                    self.sequence += 1;
                    if before.as_deref().unwrap_or(&flight.before).iter().any(|c| {
                        c.id == reply.command.id
                            && (matches!(c.kind, 2 | 3 | 9) || c.flags & 8 != 0)
                    }) {
                        let baseline = before
                            .as_deref()
                            .and_then(|controls| stable_camera_values(controls, reply.command.id))
                            .map_or(UndoBaseline::Unavailable, UndoBaseline::VerifyCameraValues);
                        self.history.push(Undo {
                            context: flight.context.clone(),
                            id: reply.command.id,
                            baseline,
                            after: reply.command.value,
                            sequence: self.sequence,
                            commit_id: reply.command.id,
                            commit_value: reply.command.value,
                            dependent_controls: Vec::new(),
                        });
                    }
                    self.history.push(Undo {
                        context: flight.context.clone(),
                        id: reply.command.id,
                        baseline: UndoBaseline::Value(reply.command.expected_current),
                        after: reply.command.value,
                        sequence: self.sequence,
                        commit_id: reply.command.id,
                        commit_value: reply.command.value,
                        dependent_controls: Vec::new(),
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
                before: None,
                message: message.into(),
            },
        })
    }
    pub fn begin_restore_for(&mut self, profile: Option<Uuid>, action: AfterRestore) {
        self.queue.clear();
        self.restore = Some((profile, action));
        self.error = None;
    }
    pub fn cancel_restore(&mut self) {
        self.restore = None;
    }
    pub fn abandon_restore(&mut self) {
        if self.flight.is_none()
            && let Some((profile, _)) = self.restore
        {
            self.history
                .retain(|u| profile.is_some_and(|p| u.context.profile != p));
            self.needs_read
                .retain(|c| profile.is_some_and(|p| c.profile != p));
            self.error = None;
        }
    }
    pub fn take_finished(&mut self) -> Option<AfterRestore> {
        let (profile, action) = self.restore?;
        if self.flight.is_none() && self.error.is_none() && self.restore_target().is_none() {
            self.restore = None;
            self.touched
                .retain(|(context, _), _| profile.is_some_and(|p| context.profile != p));
            Some(action)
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
            self.touched.retain(|(context, id), _| {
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
    pub fn save_started(&mut self, profile: &Profile) {
        self.save = Some(Save {
            profile: profile.clone(),
            boundary: self.sequence,
            display_boundary: self.edit_sequence,
        });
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
            .filter(|u| u.context.profile == profile.id && u.sequence <= save.boundary)
            .filter(|u| {
                self.history
                    .iter()
                    .rev()
                    .find(|last| {
                        last.context == u.context
                            && last.commit_id == u.commit_id
                            && last.sequence <= save.boundary
                    })
                    .is_some_and(|last| {
                        profile
                            .devices
                            .get(&u.context.device)
                            .and_then(|d| d.camera.get(&last.commit_id))
                            == Some(&last.commit_value)
                    })
            })
            .map(|u| (u.context.clone(), u.commit_id))
            .collect();
        self.history.retain(|u| {
            u.sequence > save.boundary || !committed.contains(&(u.context.clone(), u.commit_id))
        });
        self.touched.retain(|(context, id), generation| {
            context.profile != profile.id
                || *generation > save.display_boundary
                || !profile
                    .devices
                    .get(&context.device)
                    .is_some_and(|settings| settings.camera.contains_key(id))
        });
    }
}

impl super::App {
    pub(super) fn begin_camera_restore(&mut self, action: AfterRestore) {
        let profile = match action {
            AfterRestore::Close => None,
            AfterRestore::Delete(id) => Some(id),
            _ => {
                let Some(profile) = self.editor.draft.as_ref() else {
                    return;
                };
                Some(profile.id)
            }
        };
        self.camera_live.begin_restore_for(profile, action);
    }
    pub(super) fn camera_context(&self, device: &str) -> Option<Context> {
        Some(Context {
            profile: self.editor.draft.as_ref()?.id,
            device: device.into(),
            epoch: self.readings.connection_epoch(device)?,
            connection: self.readings.camera_connections.get(device)?.clone(),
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
            Some(crate::protocol::Request::CameraPreviewResolutions { device_id, .. }) => {
                self.preview.resolution_read_failed(device_id, message);
            }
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
                || self.readings.camera_connections.get(&flight.context.device)
                    != Some(&flight.context.connection)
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
                        connection: context.connection,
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
    fn camera_profile_configured(&self, device: &str) -> bool {
        self.editor.snapshot.profiles.iter().any(|profile| {
            profile.application.is_some()
                && profile.follow_camera
                && profile
                    .devices
                    .get(device)
                    .is_some_and(|settings| !settings.camera.is_empty())
        })
    }

    pub(super) fn camera_edit_ready(&self, device: &str) -> bool {
        !self.camera_profile_configured(device)
            || (self.camera_editing.refreshed.contains(device)
                && self
                    .camera_editing
                    .last_confirmed
                    .is_some_and(|sent| sent.elapsed() < Duration::from_secs(3)))
    }

    fn drive_camera_editing(&mut self, ctx: &eframe::egui::Context, now: Instant) {
        let focused_camera = ctx
            .input(|input| input.focused)
            .then(|| self.camera_preview_device(ctx))
            .flatten();
        let wanted = self
            .camera_live
            .editing_devices()
            .cloned()
            .chain(focused_camera)
            .filter(|device| self.camera_profile_configured(device))
            .collect::<BTreeSet<_>>();
        let edit = &mut self.camera_editing;
        if !self.connected {
            edit.last_request = None;
            edit.last_confirmed = None;
            edit.pending = false;
            edit.requested.clear();
            edit.ready.clear();
            edit.refreshed.clear();
            return;
        }
        let due = edit
            .last_request
            .is_none_or(|sent| now.saturating_duration_since(sent) >= Duration::from_secs(1));
        if self.pending == 0
            && !edit.pending
            && !self.topology_pending
            && (edit.requested != wanted || (!wanted.is_empty() && due))
        {
            edit.ready.retain(|device| wanted.contains(device));
            edit.refreshed.retain(|device| wanted.contains(device));
            if edit
                .last_confirmed
                .is_none_or(|sent| now.saturating_duration_since(sent) >= Duration::from_secs(3))
            {
                edit.refreshed.clear();
            }
            edit.requested = wanted;
            edit.last_request = Some(now);
            let session = edit.key;
            let devices = edit.requested.iter().cloned().collect();
            edit.pending = self
                .tx
                .send(crate::protocol::Request::CameraEditing { session, devices })
                .is_ok();
            if !edit.pending {
                edit.requested.clear();
                edit.last_request = None;
            }
        }
        if !self.camera_editing.requested.is_empty() {
            ctx.request_repaint_after(Duration::from_millis(150));
        }
    }

    pub(super) fn camera_editing_reply(&mut self, session: Uuid, ready: Vec<String>) {
        let edit = &mut self.camera_editing;
        if session != edit.key {
            return;
        }
        edit.last_confirmed = Some(Instant::now());
        edit.ready = ready
            .into_iter()
            .filter(|device| edit.requested.contains(device))
            .collect();
        edit.refreshed.retain(|device| edit.ready.contains(device));
        if let Some(device_id) = edit
            .ready
            .iter()
            .find(|id| !edit.refreshed.contains(*id))
            .cloned()
        {
            self.send(crate::protocol::Request::CameraControls { device_id });
        }
    }

    pub(super) fn camera_editing_fresh(&mut self, device: &str) {
        if self.camera_editing.ready.contains(device) {
            self.camera_editing.refreshed.insert(device.into());
        }
    }

    pub(super) fn drive_camera_live(&mut self, ctx: &eframe::egui::Context, now: Instant) {
        let selected = self
            .camera_preview_device(ctx)
            .and_then(|device| self.camera_context(&device));
        self.camera_live.select(selected);
        self.drive_camera_editing(ctx, now);
        if self.camera_live.restoring() && self.pending == 0 && !self.connected {
            self.camera_live.error=Some("The device service is unavailable. Reconnect before restoring camera values; your draft is kept.".into());
        }
        if self.pending == 0
            && self.connected
            && !self.topology_pending
            && self
                .camera_live
                .next_device()
                .is_none_or(|device| self.camera_edit_ready(device))
        {
            let readings = &self.readings;
            let devices = &self.editor.snapshot.devices;
            if let Some(command) = self.camera_live.next(now, |context| {
                (readings.connection_epoch(&context.device) == Some(context.epoch)
                    && readings.camera_connections.get(&context.device)
                        == Some(&context.connection)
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
                AfterRestore::Delete(id) => {
                    self.send(crate::protocol::Request::DeleteProfile { id })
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
            let action=self.camera_live.restore.map(|(_,action)|action);
            ui.heading(match action {Some(AfterRestore::Delete(_))=>"Restore camera before deleting profile",Some(AfterRestore::Close)=>"Restore camera before closing",Some(AfterRestore::Switch(_))=>"Restore camera before switching profiles",_=>"Restore camera before discarding"});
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
                    if ui.add_enabled(self.pending==0,egui::Button::new(match action {Some(AfterRestore::Delete(_))=>"Leave camera changes and delete profile",Some(AfterRestore::Close)=>"Leave camera changes and close",Some(AfterRestore::Switch(_))=>"Leave camera changes and switch",_=>"Leave camera changes and discard"})).clicked() { self.camera_live.abandon_restore(); }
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
            connection: "fixture-connection-1".into(),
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
                before: s
                    .flight
                    .as_ref()
                    .unwrap()
                    .before
                    .iter()
                    .cloned()
                    .map(|mut c| {
                        if c.id == command.id {
                            c.current = Some(previous);
                        }
                        c
                    })
                    .collect(),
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
        s.begin_restore_for(None, AfterRestore::Close);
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
        s.begin_restore_for(Some(c.profile), AfterRestore::Discard);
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
                before: None,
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
        s.begin_restore_for(Some(c.profile), AfterRestore::Discard);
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
        s.begin_restore_for(Some(c.profile), AfterRestore::Switch(Uuid::new_v4()));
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
        s.begin_restore_for(Some(c.profile), AfterRestore::Discard);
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
        s.begin_restore_for(Some(c.profile), AfterRestore::Discard);
        let undo = ready(&mut s, &c, 10, now);
        assert_eq!(undo.expected_current, 20);
        verified(&mut s, &undo, 10, controls(10));
        assert_eq!(s.take_finished(), Some(AfterRestore::Discard));
    }
    #[test]
    fn command_carries_the_exact_observed_hardware_connection() {
        let mut c = context();
        c.connection = "observed-enumeration-42".into();
        let mut s = State::default();
        let now = Instant::now();
        s.select(Some(c.clone()));
        s.enqueue(c.clone(), 1, 20, now);
        assert_eq!(
            ready(&mut s, &c, 10, now).connection,
            "observed-enumeration-42"
        );
    }
    #[test]
    fn new_connection_same_device_and_epoch_does_not_inherit_pending_intent() {
        let c = context();
        let mut s = State::default();
        let now = Instant::now();
        s.select(Some(c.clone()));
        s.enqueue(c.clone(), 1, 20, now);
        let mut next = c.clone();
        next.connection = "new-enumeration".into();
        s.select(Some(next));
        assert!(
            s.next(now + Duration::from_secs(1), |_| Some(controls(10)))
                .is_none()
        );
        assert!(!s.busy());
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
        s.save_started(&p);
        s.enqueue(c.clone(), 1, 30, now);
        let b = ready(&mut s, &c, 20, now);
        verified(&mut s, &b, 20, controls(30));
        s.save_confirmed(&p);
        s.begin_restore_for(Some(c.profile), AfterRestore::Discard);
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
        s.save_started(&p);
        s.save_confirmed(&p);
        assert!(s.has_history());
    }
    fn dependency_scene() -> (
        Context,
        State,
        Instant,
        Vec<CameraControl>,
        Vec<CameraControl>,
    ) {
        let c = context();
        let mut state = State::default();
        state.select(Some(c.clone()));
        let mut before = controls(10);
        let mut mode = before[0].clone();
        mode.id = 2;
        mode.kind = 2;
        mode.maximum = 1;
        mode.default = 0;
        mode.current = Some(0);
        before.push(mode);
        let mut automatic = before.clone();
        automatic[0].current = Some(25);
        automatic[0].flags = 0x10;
        automatic[1].current = Some(1);
        (c, state, Instant::now(), before, automatic)
    }
    #[test]
    fn review_regression_mode_dependency_uses_native_baseline_instead_of_cached_value() {
        let (c, mut s, now, before, automatic) = dependency_scene();
        s.enqueue(c.clone(), 2, 1, now);
        let command = s
            .next(now + Duration::from_secs(1), |_| Some(before.clone()))
            .unwrap();
        let mut native_before = before.clone();
        native_before[0].current = Some(12);
        s.complete(&ControlReply {
            command: command.clone(),
            outcome: Adjustment::Verified {
                previous: 0,
                before: native_before,
                controls: automatic.clone(),
            },
        });
        s.begin_restore_for(Some(c.profile), AfterRestore::Discard);
        let undo = s
            .next(now + Duration::from_secs(1), |_| Some(automatic.clone()))
            .unwrap();
        let mut manual = before.clone();
        manual[0].current = Some(25);
        verified(&mut s, &undo, 1, manual.clone());
        let undo_manual = s
            .next(now + Duration::from_secs(1), |_| Some(manual.clone()))
            .unwrap();
        assert_eq!(undo_manual.value, 12);
    }
    #[test]
    fn review_regression_saving_mode_commits_its_generated_dependent_undo() {
        let (c, mut s, now, before, automatic) = dependency_scene();
        s.enqueue(c.clone(), 2, 1, now);
        let command = s
            .next(now + Duration::from_secs(1), |_| Some(before.clone()))
            .unwrap();
        verified(&mut s, &command, 0, automatic);
        let mut p = Profile::new("Mode").unwrap();
        p.id = c.profile;
        p.devices.entry(c.device).or_default().camera.insert(2, 1);
        s.save_started(&p);
        s.save_confirmed(&p);
        assert!(!s.has_history());
    }
    #[test]
    fn review_regression_uncertain_mode_cannot_claim_all_dependent_values_restored() {
        let (c, mut s, now, before, automatic) = dependency_scene();
        s.enqueue(c.clone(), 2, 1, now);
        let command = s
            .next(now + Duration::from_secs(1), |_| Some(before.clone()))
            .unwrap();
        s.failed(&command, "reply lost");
        s.fresh_read(&c, &automatic);
        s.begin_restore_for(Some(c.profile), AfterRestore::Discard);
        let undo = s
            .next(now + Duration::from_secs(1), |_| Some(automatic.clone()))
            .unwrap();
        let mut manual = before;
        manual[0].current = Some(25);
        verified(&mut s, &undo, 1, manual.clone());
        assert_eq!(s.take_finished(), None);
        assert!(
            s.next(now + Duration::from_secs(1), |_| Some(manual.clone()))
                .is_none()
        );
        assert!(s.error.is_some());
    }
    #[test]
    fn uncertain_mode_discard_requires_the_native_values_after_mode_restoration() {
        for restored in [true, false] {
            let (c, mut s, now, cached, automatic) = dependency_scene();
            s.enqueue(c.clone(), 2, 1, now);
            let command = s
                .next(now + Duration::from_secs(1), |_| Some(cached.clone()))
                .unwrap();
            let mut native_before = cached;
            native_before[0].current = Some(12);
            s.complete(&ControlReply {
                command,
                outcome: Adjustment::Uncertain {
                    before: Some(native_before.clone()),
                    message: "mode write could not be verified".into(),
                },
            });
            s.fresh_read(&c, &automatic);
            s.begin_restore_for(Some(c.profile), AfterRestore::Discard);
            let undo = s
                .next(now + Duration::from_secs(1), |_| Some(automatic.clone()))
                .unwrap();
            assert_eq!((undo.id, undo.value, undo.expected_current), (2, 0, 1));
            let mut after = native_before;
            if !restored {
                after[0].current = Some(25);
            }
            verified(&mut s, &undo, 1, after.clone());
            assert_eq!(s.take_finished(), restored.then_some(AfterRestore::Discard));
            assert!(s.next(now, |_| Some(after.clone())).is_none());
            assert_eq!(s.error.is_none(), restored);
            assert_eq!(s.has_history(), !restored);
        }
    }

    #[test]
    fn review_regression_discard_only_consumes_the_selected_profiles_history() {
        let a = context();
        let mut b = a.clone();
        b.profile = Uuid::new_v4();
        let mut s = State::default();
        let now = Instant::now();
        s.select(Some(a.clone()));
        s.enqueue(a.clone(), 1, 20, now);
        let first = ready(&mut s, &a, 10, now);
        verified(&mut s, &first, 10, controls(20));
        s.select(Some(b.clone()));
        s.enqueue(b.clone(), 1, 30, now);
        let second = ready(&mut s, &b, 20, now);
        verified(&mut s, &second, 20, controls(30));
        s.begin_restore_for(Some(b.profile), AfterRestore::Discard);
        let undo = ready(&mut s, &b, 30, now);
        assert_eq!(undo.value, 20);
        verified(&mut s, &undo, 30, controls(20));
        assert_eq!(s.take_finished(), Some(AfterRestore::Discard));
        assert!(s.has_history());
        s.select(Some(a.clone()));
        s.begin_restore_for(Some(a.profile), AfterRestore::Discard);
        assert_eq!(ready(&mut s, &a, 20, now).value, 10);
    }
    #[test]
    fn mode_toggle_alone_restores_the_original_manual_baseline() {
        let c = context();
        let mut s = State::default();
        let now = Instant::now();
        s.select(Some(c.clone()));
        let mut before = controls(10);
        let mut mode = before[0].clone();
        mode.id = 2;
        mode.kind = 2;
        mode.maximum = 1;
        mode.current = Some(0);
        before.push(mode);
        s.enqueue(c.clone(), 2, 1, now);
        let command = s
            .next(now + Duration::from_secs(1), |_| Some(before.clone()))
            .unwrap();
        let mut automatic = before.clone();
        automatic[0].current = Some(25);
        automatic[0].flags = 0x10;
        automatic[1].current = Some(1);
        verified(&mut s, &command, 0, automatic.clone());
        s.begin_restore_for(Some(c.profile), AfterRestore::Discard);
        let undo_mode = s
            .next(now + Duration::from_secs(1), |_| Some(automatic.clone()))
            .unwrap();
        let mut manual = before.clone();
        manual[0].current = Some(25);
        verified(&mut s, &undo_mode, 1, manual.clone());
        assert_eq!(
            s.take_finished(),
            None,
            "mode rollback left its automatic exposure behind"
        );
        let undo_manual = s
            .next(now + Duration::from_secs(1), |_| Some(manual.clone()))
            .unwrap();
        assert_eq!(
            (
                undo_manual.id,
                undo_manual.value,
                undo_manual.expected_current
            ),
            (1, 10, 25)
        );
        verified(&mut s, &undo_manual, 25, before);
        assert_eq!(s.take_finished(), Some(AfterRestore::Discard));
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
        s.begin_restore_for(Some(c.profile), AfterRestore::Discard);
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

    #[test]
    fn show_mode_restores_the_original_field_of_view_and_zoom() {
        use crate::camera::SHOW_MODE;
        let zoom = 0x009a090d;
        let field_of_view = 0x1000_0001;
        let c = context();
        let mut s = State::default();
        let now = Instant::now() + Duration::from_secs(1);
        s.select(Some(c.clone()));
        let mut before = controls(80);
        before[0].id = zoom;
        let mut field = controls(78).remove(0);
        field.id = field_of_view;
        before.push(field);
        let mut mode = controls(0).remove(0);
        mode.id = SHOW_MODE;
        mode.kind = 2;
        mode.maximum = 1;
        before.push(mode);
        s.enqueue(c.clone(), SHOW_MODE, 1, now - Duration::from_secs(1));
        let enable = s.next(now, |_| Some(before.clone())).unwrap();
        let mut enabled = before.clone();
        enabled[0].current = Some(40);
        enabled[1].current = Some(65);
        enabled[2].current = Some(1);
        verified(&mut s, &enable, 0, enabled.clone());
        s.begin_restore_for(Some(c.profile), AfterRestore::Discard);
        let disable = s.next(now, |_| Some(enabled.clone())).unwrap();
        assert_eq!((disable.id, disable.value), (SHOW_MODE, 0));
        enabled[2].current = Some(0);
        verified(&mut s, &disable, 1, enabled.clone());
        let restore_field = s.next(now, |_| Some(enabled.clone())).unwrap();
        assert_eq!(
            (
                restore_field.id,
                restore_field.value,
                restore_field.expected_current
            ),
            (field_of_view, 78, 65)
        );
        enabled[1].current = Some(78);
        verified(&mut s, &restore_field, 65, enabled.clone());
        let restore_zoom = s.next(now, |_| Some(enabled.clone())).unwrap();
        assert_eq!(
            (
                restore_zoom.id,
                restore_zoom.value,
                restore_zoom.expected_current
            ),
            (zoom, 80, 40)
        );
        enabled[0].current = Some(80);
        verified(&mut s, &restore_zoom, 40, enabled.clone());
        assert!(s.next(now, |_| Some(enabled.clone())).is_none());
        assert!(!s.has_history());
        assert!(s.error.is_none());
    }

    #[test]
    fn stabilization_restore_preserves_a_zoom_changed_by_another_app() {
        use crate::camera::IMAGE_STABILIZATION;
        let zoom_id = 0x009a090d;
        let c = context();
        let mut s = State::default();
        let now = Instant::now() + Duration::from_secs(1);
        s.select(Some(c.clone()));
        let mut before = controls(350);
        before[0].id = zoom_id;
        let mut stabilization = controls(0).remove(0);
        stabilization.id = IMAGE_STABILIZATION;
        stabilization.kind = 2;
        stabilization.maximum = 1;
        before.push(stabilization);
        s.enqueue(
            c.clone(),
            IMAGE_STABILIZATION,
            1,
            now - Duration::from_secs(1),
        );
        let enable = s.next(now, |_| Some(before.clone())).unwrap();
        let mut enabled = before.clone();
        enabled[0].current = Some(180);
        enabled[1].current = Some(1);
        verified(&mut s, &enable, 0, enabled.clone());

        enabled[0].current = Some(150);
        s.begin_restore_for(Some(c.profile), AfterRestore::Discard);
        let disable = s.next(now, |_| Some(enabled.clone())).unwrap();
        assert_eq!((disable.id, disable.value), (IMAGE_STABILIZATION, 0));
        enabled[1].current = Some(0);
        verified(&mut s, &disable, 1, enabled.clone());
        let restore_zoom = s.next(now, |_| Some(enabled.clone())).unwrap();
        assert_eq!(
            (
                restore_zoom.id,
                restore_zoom.value,
                restore_zoom.expected_current
            ),
            (zoom_id, 350, 180)
        );
        s.complete(&ControlReply {
            command: restore_zoom,
            outcome: Adjustment::Rejected {
                message: "Camera value changed since preview".into(),
            },
        });
        assert!(s.next(now, |_| Some(enabled.clone())).is_none());
        assert!(s.error.is_some());
        assert!(s.has_history());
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
                connection: "fixture-connection-1".into(),
                device_id: "camera".into(),
                controls: super::tests::controls(10),
            },
            std::time::SystemTime::now(),
        );
        (app, requests, events, root)
    }
    #[test]
    fn camera_footer_save_waits_for_a_held_drag_even_after_readback_settles() {
        let (mut app, rx, events, _root) = fixture();
        let ctx = eframe::egui::Context::default();
        let now = Instant::now();
        edit(&mut app, now);
        app.drive_camera_live(&ctx, now + Duration::from_secs(1));
        reply(&mut app, &events, command(&rx), 10);
        assert!(!app.camera_live.busy());
        assert_eq!(app.pending, 0);
        ctx.set_dragged_id(eframe::egui::Id::unique("held-camera-slider"));
        app.save(&ctx);
        assert!(
            rx.try_recv().is_err(),
            "a stationary held drag committed an intermediate camera value"
        );
        ctx.stop_dragging();
        app.save(&ctx);
        let profile = saved(&mut app, &rx, &events);
        assert_eq!(profile.devices["camera"].camera[&1], 20);
        assert!(
            rx.try_recv().is_err(),
            "save must remain a single operation"
        );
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
                        before: super::tests::controls(previous),
                        previous,
                        controls: super::tests::controls(value),
                    },
                })),
            })
            .unwrap();
        app.receive();
    }
    fn saved(
        app: &mut App,
        rx: &mpsc::Receiver<Request>,
        events: &mpsc::Sender<worker::Event>,
    ) -> Profile {
        let Request::SaveProfile {
            profile,
            expected_revision,
        } = rx.try_recv().unwrap()
        else {
            panic!("save")
        };
        let mut snapshot = app.editor.snapshot.clone();
        let mut saved = profile.clone();
        saved.revision += 1;
        snapshot.profiles.retain(|p| p.id != saved.id);
        snapshot.profiles.push(saved);
        events
            .send(worker::Event::Reply {
                request: Some(Request::SaveProfile {
                    profile: profile.clone(),
                    expected_revision,
                }),
                result: Ok(Response::Snapshot(Box::new(snapshot))),
            })
            .unwrap();
        app.receive();
        profile
    }
    fn preview_then_stage(
        app: &mut App,
        rx: &mpsc::Receiver<Request>,
        events: &mpsc::Sender<worker::Event>,
        now: Instant,
    ) {
        edit(app, now);
        app.drive_camera_live(
            &eframe::egui::Context::default(),
            now + Duration::from_secs(1),
        );
        reply(app, events, command(rx), 10);
        app.editor
            .draft
            .as_mut()
            .unwrap()
            .devices
            .get_mut("camera")
            .unwrap()
            .camera
            .insert(1, 30);
        app.editor.dirty = true;
    }
    #[test]
    fn save_and_switch_keeps_source_editor_until_unmatched_preview_is_resolved() {
        let (mut app, rx, events, _root) = fixture();
        let now = Instant::now();
        let other = Profile::new("Other").unwrap();
        let target = other.id;
        app.editor.snapshot.profiles.push(other);
        preview_then_stage(&mut app, &rx, &events, now);
        let source = app.editor.draft.as_ref().unwrap().id;
        app.queue_camera_change("camera", 1, 30, now);
        app.page = Page::Profiles;
        app.drive_camera_live(&eframe::egui::Context::default(), now);
        app.switch_profile(target);
        app.resolve_profile_switch(profile_switch::Choice::Save);
        saved(&mut app, &rx, &events);
        assert_eq!(app.editor.draft.as_ref().unwrap().id, source);
        assert!(app.camera_live.has_history());
        assert!(app.profile_switch.as_ref().unwrap().error.is_some());
    }
    #[test]
    fn delete_profile_waits_for_its_camera_restoration() {
        let (mut app, rx, events, _root) = fixture();
        let now = Instant::now();
        preview_then_stage(&mut app, &rx, &events, now);
        let id = app.editor.draft.as_ref().unwrap().id;
        app.send(Request::DeleteProfile { id });
        assert!(rx.try_recv().is_err());
        assert!(app.camera_live.restoring());
        let ctx = eframe::egui::Context::default();
        app.drive_camera_live(&ctx, now + Duration::from_secs(2));
        let undo = command(&rx);
        assert_eq!(undo.value, 10);
        reply(&mut app, &events, undo, 20);
        app.drive_camera_live(&ctx, now + Duration::from_secs(3));
        assert!(matches!(rx.try_recv().unwrap(),Request::DeleteProfile{id:deleted} if deleted==id));
    }
    #[test]
    fn edited_copy_keeps_the_source_preview_restorable() {
        for value in [20, 30] {
            let (mut app, rx, events, _root) = fixture();
            let now = Instant::now();
            preview_then_stage(&mut app, &rx, &events, now);
            let source = app.editor.draft.as_mut().unwrap();
            let source_id = source.id;
            source
                .devices
                .get_mut("camera")
                .unwrap()
                .camera
                .insert(1, value);

            app.save_edited_copy();
            let copy = saved(&mut app, &rx, &events);
            assert_ne!(copy.id, source_id);
            assert_eq!(copy.devices["camera"].camera[&1], value);
            assert_eq!(app.editor.draft.as_ref().unwrap().id, source_id);
            assert!(app.editor.dirty);

            app.discard_profile();
            let ctx = eframe::egui::Context::default();
            app.drive_camera_live(&ctx, now + Duration::from_secs(2));
            let undo = command(&rx);
            assert_eq!(undo.value, 10);
            reply(&mut app, &events, undo, 20);
            app.drive_camera_live(&ctx, now + Duration::from_secs(3));
            assert!(!app.camera_live.has_history());
            assert!(!app.editor.dirty);
        }
    }
    #[test]
    fn external_profile_removal_keeps_the_editor_that_owns_camera_preview() {
        let (mut app, rx, events, _root) = fixture();
        let now = Instant::now();
        preview_then_stage(&mut app, &rx, &events, now);
        let id = app.editor.draft.as_ref().unwrap().id;
        app.editor.dirty = false;
        let mut snapshot = app.editor.snapshot.clone();
        let other = Profile::new("Other").unwrap();
        snapshot.profiles = vec![other.clone()];
        snapshot.selected = Some(other.id);
        events
            .send(worker::Event::Reply {
                request: Some(Request::Snapshot),
                result: Ok(Response::Snapshot(Box::new(snapshot))),
            })
            .unwrap();
        app.receive();
        assert_eq!(app.editor.draft.as_ref().unwrap().id, id);
    }
    #[test]
    fn saving_noop_preview_retires_old_display_override_after_refresh() {
        let (mut app, rx, events, _root) = fixture();
        let ctx = eframe::egui::Context::default();
        let now = Instant::now();
        app.editor
            .draft
            .as_mut()
            .unwrap()
            .devices
            .entry("camera".into())
            .or_default()
            .camera
            .insert(1, 10);
        app.editor.dirty = true;
        app.queue_camera_change("camera", 1, 10, now);
        app.drive_camera_live(&ctx, now + Duration::from_secs(1));
        reply(&mut app, &events, command(&rx), 10);
        app.save(&eframe::egui::Context::default());
        let Request::SaveProfile {
            profile,
            expected_revision,
        } = rx.try_recv().unwrap()
        else {
            panic!("save")
        };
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
        app.readings.observe(
            &Response::CameraControls {
                connection: "fixture-connection-1".into(),
                device_id: "camera".into(),
                controls: super::tests::controls(25),
            },
            std::time::SystemTime::now(),
        );
        let context = app.camera_context("camera").unwrap();
        let settings = &app.editor.draft.as_ref().unwrap().devices["camera"];
        let control = &app.readings.cameras["camera"][0];
        assert_eq!(
            super::super::camera::display_value(
                control,
                settings,
                app.camera_live.touched(&context, 1)
            ),
            Some(25)
        );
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
    fn verified_write_keeps_its_observed_connection_in_the_hardware_cache() {
        let (mut app, rx, events, _root) = fixture();
        app.readings.observe(
            &Response::CameraControls {
                device_id: "camera".into(),
                connection: "observed-enumeration-42".into(),
                controls: super::tests::controls(10),
            },
            std::time::SystemTime::now(),
        );
        let epoch = app.readings.connection_epoch("camera");
        let now = Instant::now();
        edit(&mut app, now);
        app.drive_camera_live(
            &eframe::egui::Context::default(),
            now + Duration::from_secs(1),
        );
        reply(&mut app, &events, command(&rx), 10);
        assert_eq!(
            app.readings.camera_connections["camera"],
            "observed-enumeration-42"
        );
        assert_eq!(app.readings.connection_epoch("camera"), epoch);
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
        app.begin_camera_restore(AfterRestore::Close);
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
            camera_connection: Some("observed-enumeration-42".into()),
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
            app.save(&eframe::egui::Context::default());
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
        app.save(&eframe::egui::Context::default());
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
