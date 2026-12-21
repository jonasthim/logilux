//! Foreground camera settings use the existing bounded control worker.
use super::{
    CameraControl, SHOW_MODE,
    control::{
        VOLATILE, camera_dependency, readable_mode, show_mode_present, writable_mode_dependents,
    },
    control_helper::{
        ApplyCommand, ApplyGuard, ApplyOutcome, ApplyReply, ControlHelpers, ControlOperation,
        ControlResult, ReadCommand, ReadOutcome, ReadReply,
    },
};
use crate::{devices::video::UsbInstance, model::Profile};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::mpsc::{Receiver, TryRecvError},
    time::{Duration, Instant},
};
use uuid::Uuid;

type Values = BTreeMap<u32, i32>;
const SETTLE: Duration = Duration::from_millis(350);
const LEASE: Duration = Duration::from_secs(5);
const RESTORE_RETRY: Duration = Duration::from_millis(500);

#[derive(PartialEq)]
struct Target {
    profile_id: Uuid,
    devices: BTreeMap<String, Values>,
}

struct Lease {
    devices: Vec<String>,
    expires: Instant,
}

struct Plan {
    connection: String,
    desired: Values,
    before: Vec<CameraControl>,
}

struct Held {
    connection: String,
    restore: Values,
    expected: Values,
    applied: Values,
    connection_changed: bool,
    release: Option<Release>,
    skipped_outside_edit: bool,
}

struct RestoreAttempt {
    values: Values,
    expected: Values,
}

enum Release {
    ReadAt(Instant),
    Apply(RestoreAttempt),
}

enum Restoration {
    Complete,
    Ready(RestoreAttempt),
    Pending,
}

impl Held {
    fn restore_state(&mut self, controls: &[CameraControl], written: &[u32]) -> Restoration {
        let controls: BTreeMap<_, _> = controls
            .iter()
            .map(|control| (control.id, control))
            .collect();
        // A mode and the values it can overwrite must be released together.
        // A missing mode must not reassign the historical framing group.
        let show_mode =
            self.restore.contains_key(&SHOW_MODE) || self.expected.contains_key(&SHOW_MODE);
        let dependency = |id| camera_dependency(id, show_mode);
        let group = |id| dependency(id).unwrap_or(id);
        let changed_groups: BTreeSet<_> = self
            .expected
            .iter()
            .filter_map(|(&id, &expected)| {
                let control = controls.get(&id)?;
                let baseline = self.restore.get(&id).copied();
                if baseline.is_some() && !stable(control) {
                    return None;
                }
                let value = readable_mode(control)?;
                (value != expected && baseline != Some(value)).then(|| group(id))
            })
            .collect();
        if !changed_groups.is_empty() {
            self.skipped_outside_edit = true;
            self.restore
                .retain(|&id, _| !changed_groups.contains(&group(id)));
            self.expected
                .retain(|&id, _| !changed_groups.contains(&group(id)));
        }
        let mut guard = Values::new();
        let mut remaining = BTreeSet::new();
        let mut pending = BTreeSet::new();
        for (&id, &baseline) in &self.restore {
            let group_id = group(id);
            let Some(control) = controls.get(&id) else {
                remaining.insert(group_id);
                pending.insert(group_id);
                continue;
            };
            if stable(control)
                && let Some(value) = control.current
            {
                if value == baseline {
                    guard.insert(id, value);
                    continue;
                }
                remaining.insert(group_id);
                match self.expected.get(&id) {
                    Some(_) => {
                        guard.insert(id, value);
                    }
                    None => {
                        // A verified mode write can expose a manual value that
                        // was unreadable before that write. Pin it before retry.
                        let restored_mode = dependency(id).is_some_and(|mode| {
                            written.contains(&mode)
                                && controls.get(&mode).is_some_and(|control| {
                                    stable(control)
                                        && control.current.as_ref() == self.restore.get(&mode)
                                })
                        });
                        if restored_mode {
                            self.expected.insert(id, value);
                            guard.insert(id, value);
                        } else {
                            pending.insert(group_id);
                        }
                    }
                }
            } else {
                remaining.insert(group_id);
                let can_restore_mode = control.flags & 0x17 == 0x10
                    && !self.expected.contains_key(&id)
                    && dependency(id).is_some_and(|mode| {
                        self.restore.get(&mode).is_some_and(|baseline| {
                            controls.get(&mode).is_some_and(|control| {
                                stable(control)
                                    && control.current.as_ref() == self.expected.get(&mode)
                                    && control.current != Some(*baseline)
                            })
                        })
                    });
                if !can_restore_mode {
                    pending.insert(group_id);
                }
            }
        }
        // Retire controls once their whole group reaches its baseline. If an
        // external client later edits them, a retry must leave them alone.
        self.restore.retain(|&id, _| remaining.contains(&group(id)));
        self.expected
            .retain(|&id, _| remaining.contains(&group(id)));
        if self.restore.is_empty() {
            return Restoration::Complete;
        }
        for &id in self.expected.keys() {
            if self.restore.contains_key(&id) {
                continue;
            }
            match controls.get(&id).and_then(|control| readable_mode(control)) {
                Some(value) => {
                    guard.insert(id, value);
                }
                None => {
                    pending.insert(group(id));
                }
            }
        }
        let ready = |id| remaining.contains(&group(id)) && !pending.contains(&group(id));
        let values: Values = self
            .restore
            .iter()
            .filter_map(|(&id, &value)| ready(id).then_some((id, value)))
            .collect();
        if values.is_empty() {
            Restoration::Pending
        } else {
            guard.retain(|&id, _| ready(id));
            Restoration::Ready(RestoreAttempt {
                values,
                expected: guard,
            })
        }
    }
}

enum Task {
    Read(Uuid, Values),
    Apply(Uuid, Plan),
    Recover(Plan, String),
    Restore,
    VerifyRestore,
}

struct Flight {
    device: String,
    task: Task,
    reply: Receiver<ControlResult>,
    connection_changed: bool,
}

#[derive(Default)]
pub(crate) struct Controller {
    target: Option<Target>,
    ready_at: Option<Instant>,
    leases: BTreeMap<Uuid, Lease>,
    attempted: BTreeSet<String>,
    observed: Option<BTreeMap<String, UsbInstance>>,
    prepared: Option<(String, Uuid, Plan)>,
    recovering: Option<(String, Plan, String)>,
    held: BTreeMap<String, (Uuid, Held)>,
    flight: Option<Flight>,
    notices: BTreeMap<String, String>,
}

impl Controller {
    pub fn has_work(&self) -> bool {
        self.flight.is_some() || !self.held.is_empty() || self.recovering.is_some()
    }

    #[cfg(test)]
    pub fn operation_pending(&self) -> bool {
        self.flight.is_some() || self.prepared.is_some() || self.recovering.is_some()
    }

    pub fn busy(&self, device: &str) -> bool {
        self.held.contains_key(device)
            || self
                .flight
                .as_ref()
                .is_some_and(|flight| flight.device == device)
            || self
                .recovering
                .as_ref()
                .is_some_and(|(id, _, _)| id == device)
    }

    pub fn diagnostics(&self) -> impl Iterator<Item = &String> {
        self.notices.values()
    }

    pub fn update(&mut self, foreground: Option<&Profile>, now: Instant) {
        self.leases.retain(|_, lease| lease.expires > now);
        let target = foreground
            .filter(|profile| profile.follow_camera)
            .map(|profile| Target {
                profile_id: profile.id,
                devices: profile
                    .devices
                    .iter()
                    .filter(|(_, settings)| !settings.camera.is_empty())
                    .map(|(id, settings)| (id.clone(), settings.camera.clone()))
                    .collect(),
            })
            .filter(|target| !target.devices.is_empty());

        if self.target != target {
            self.target = target;
            self.ready_at = Some(now + SETTLE);
            self.attempted.clear();
            self.prepared = None;
            self.notices.clear();
        }
    }

    pub fn observe(&mut self, cameras: BTreeMap<String, UsbInstance>) {
        let previous = self.observed.take().unwrap_or_default();
        let changed = previous
            .keys()
            .chain(cameras.keys())
            .filter(|id| previous.get(*id) != cameras.get(*id))
            .collect::<BTreeSet<_>>();
        for device in changed {
            self.attempted.remove(device);
            self.notices.remove(device);
            if self
                .prepared
                .as_ref()
                .is_some_and(|(id, _, _)| id == device)
            {
                self.prepared = None;
            }
            // The old record leaves through a guarded restore. This hint by
            // itself never proves that a control write can target a device.
            if let Some((_, held)) = self.held.get_mut(device) {
                held.connection_changed = true;
                held.release = None;
            }
            if let Some(flight) = self
                .flight
                .as_mut()
                .filter(|flight| &flight.device == device)
            {
                flight.connection_changed = true;
            }
        }
        self.observed = Some(cameras);
    }

    pub fn edit(&mut self, session: Uuid, devices: Vec<String>, now: Instant) -> Vec<String> {
        self.leases.retain(|_, lease| lease.expires > now);
        let ready = devices
            .iter()
            .filter(|id| !self.busy(id))
            .cloned()
            .collect();
        if devices.is_empty() {
            self.leases.remove(&session);
        } else {
            for device in &devices {
                self.attempted.remove(device);
            }
            self.leases.insert(
                session,
                Lease {
                    devices,
                    expires: now + LEASE,
                },
            );
        }
        ready
    }

    pub fn stop(&mut self, now: Instant) {
        self.update(None, now);
        self.ready_at = None;
    }

    fn editing(&self, device: &str) -> bool {
        self.leases
            .values()
            .any(|lease| lease.devices.iter().any(|id| id == device))
    }

    fn still_requested(&self, profile: Uuid, device: &str, values: &Values) -> bool {
        !self.editing(device)
            && self.target.as_ref().is_some_and(|target| {
                target.profile_id == profile && target.devices.get(device) == Some(values)
            })
    }

    pub fn tick(&mut self, helper: &mut ControlHelpers, now: Instant) {
        if let Some(flight) = self.flight.take() {
            match flight.reply.try_recv() {
                Ok(result) => self.complete(flight, result, now),
                Err(TryRecvError::Empty) => {
                    self.flight = Some(flight);
                    return;
                }
                Err(TryRecvError::Disconnected) => self.fail(
                    flight.device,
                    flight.task,
                    "Camera worker disconnected".into(),
                    now,
                ),
            }
        }
        if helper.active_count() != 0 {
            return;
        }
        if let Some((device, plan, issue)) = self.recovering.take() {
            self.read(helper, device, Task::Recover(plan, issue), now);
            return;
        }
        let settled = self.ready_at.is_none_or(|ready| now >= ready);
        let release = self
            .held
            .iter()
            .find(|(device, (profile_id, held))| {
                if let Some(release) = &held.release {
                    return match release {
                        Release::ReadAt(ready) => now >= *ready,
                        Release::Apply(_) => true,
                    };
                }
                self.editing(device)
                    || held.connection_changed
                    || (settled && !self.still_requested(*profile_id, device, &held.applied))
            })
            .map(|(device, _)| device.clone());
        if let Some(device) = release {
            if self.editing(&device) {
                self.attempted.remove(&device);
            }
            let (_, held) = self.held.get_mut(&device).expect("matched owned camera");
            let attempt = match held.release.take() {
                Some(Release::ReadAt(_)) => {
                    self.read(helper, device, Task::VerifyRestore, now);
                    return;
                }
                Some(Release::Apply(attempt)) => attempt,
                None if held.connection_changed => {
                    self.read(helper, device, Task::VerifyRestore, now);
                    return;
                }
                None => RestoreAttempt {
                    values: held.restore.clone(),
                    expected: held.expected.clone(),
                },
            };
            let command = apply_command(
                device,
                attempt.values,
                held.connection.clone(),
                attempt.expected,
                false,
            );
            self.begin(helper, Task::Restore, ControlOperation::Apply(command), now);
            return;
        }
        if !settled {
            return;
        }
        if let Some((device, profile, plan)) = self.prepared.take()
            && self.still_requested(profile, &device, &plan.desired)
        {
            let expected = plan.expected();
            let command = apply_command(
                device,
                plan.desired.clone(),
                plan.connection.clone(),
                expected,
                true,
            );
            self.begin(
                helper,
                Task::Apply(profile, plan),
                ControlOperation::Apply(command),
                now,
            );
            return;
        }
        let Some(target) = &self.target else { return };
        let next = target.devices.iter().find(|(device, _)| {
            self.observed
                .as_ref()
                .is_none_or(|current| current.contains_key(*device))
                && !self.attempted.contains(*device)
                && !self.editing(device)
                && !self.held.contains_key(*device)
        });
        if let Some((device, values)) = next {
            let (device, task) = (
                device.clone(),
                Task::Read(target.profile_id, values.clone()),
            );
            self.attempted.insert(device.clone());
            self.read(helper, device, task, now);
        }
    }

    fn read(&mut self, helper: &mut ControlHelpers, device: String, task: Task, now: Instant) {
        let operation = ControlOperation::Read(ReadCommand {
            device_id: device,
            intent: Uuid::new_v4(),
        });
        self.begin(helper, task, operation, now);
    }

    fn begin(
        &mut self,
        helper: &mut ControlHelpers,
        task: Task,
        operation: ControlOperation,
        now: Instant,
    ) {
        let device = match &operation {
            ControlOperation::Apply(command) => command.device_id.clone(),
            ControlOperation::Read(command) => command.device_id.clone(),
            ControlOperation::Adjust(_)
            | ControlOperation::Firmware(_)
            | ControlOperation::PreviewResolutions(_) => {
                unreachable!("profile controls are read or applied")
            }
        };
        match helper.begin(&operation) {
            Ok(reply) => {
                self.flight = Some(Flight {
                    device,
                    task,
                    reply,
                    connection_changed: false,
                })
            }
            Err(error) => {
                if matches!(task, Task::Restore | Task::VerifyRestore) {
                    self.retry_restore(&device, error.to_string(), now);
                } else {
                    self.notices.insert(device, error.to_string());
                }
            }
        }
    }

    fn complete(&mut self, flight: Flight, result: ControlResult, now: Instant) {
        let Flight {
            device,
            task,
            connection_changed,
            ..
        } = flight;
        match (task, result) {
            (
                Task::Read(profile, desired),
                ControlResult::Read(ReadReply {
                    outcome:
                        ReadOutcome::Verified {
                            connection,
                            controls,
                        },
                    ..
                }),
            ) => {
                if !connection_changed
                    && self.attempted.contains(&device)
                    && self.still_requested(profile, &device, &desired)
                {
                    let plan = Plan {
                        connection,
                        desired,
                        before: controls,
                    };
                    match plan.check() {
                        Ok(()) => self.prepared = Some((device, profile, plan)),
                        Err(issue) => {
                            self.notices.insert(device, issue);
                        }
                    }
                }
            }
            (
                Task::Apply(profile, plan),
                ControlResult::Apply(ApplyReply {
                    outcome:
                        ApplyOutcome::Verified {
                            report,
                            controls,
                            written,
                        },
                    ..
                }),
            ) => {
                if let Some(mut held) = plan.held(&controls, Some(&written)) {
                    held.connection_changed = connection_changed;
                    self.held.insert(device.clone(), (profile, held));
                }
                if report.errors.is_empty() {
                    self.notices.remove(&device);
                } else {
                    self.notices.insert(device, report.errors.join("\n"));
                }
            }
            (
                Task::Recover(plan, issue),
                ControlResult::Read(ReadReply {
                    outcome:
                        ReadOutcome::Verified {
                            connection,
                            controls,
                        },
                    ..
                }),
            ) => {
                if connection == plan.connection
                    && let Some(held) = plan.held(&controls, None)
                {
                    self.held.insert(device.clone(), (Uuid::nil(), held));
                }
                self.notices.insert(device, issue);
            }
            (
                Task::Restore,
                ControlResult::Apply(ApplyReply {
                    outcome:
                        ApplyOutcome::Verified {
                            report,
                            controls,
                            written,
                        },
                    ..
                }),
            ) => {
                if connection_changed {
                    self.retry_restore(
                        &device,
                        "Camera connection changed during restoration".into(),
                        now,
                    );
                } else {
                    self.assess_restore(
                        &device,
                        &controls,
                        &written,
                        Some(report.errors.join("\n")),
                        now,
                    );
                }
            }
            (
                Task::VerifyRestore,
                ControlResult::Read(ReadReply {
                    outcome:
                        ReadOutcome::Verified {
                            connection,
                            controls,
                        },
                    ..
                }),
            ) => {
                if connection_changed {
                    self.retry_restore(
                        &device,
                        "Camera connection changed during verification".into(),
                        now,
                    );
                } else if self
                    .held
                    .get(&device)
                    .is_some_and(|(_, held)| held.connection != connection)
                {
                    self.held.remove(&device);
                    self.notices.insert(
                        device,
                        "Camera connection changed before the profile could be restored".into(),
                    );
                } else {
                    self.assess_restore(&device, &controls, &[], None, now);
                }
            }
            (
                Task::VerifyRestore,
                ControlResult::Read(ReadReply {
                    outcome: ReadOutcome::Disconnected,
                    ..
                }),
            ) => {
                if connection_changed
                    || self
                        .observed
                        .as_ref()
                        .is_some_and(|cameras| cameras.contains_key(&device))
                {
                    self.retry_restore(
                        &device,
                        "Waiting to confirm the camera disconnected".into(),
                        now,
                    );
                } else {
                    self.held.remove(&device);
                    self.notices
                        .insert(device, "Selected camera is no longer connected".into());
                }
            }
            (task, result) => {
                let message = match result {
                    ControlResult::Read(ReadReply {
                        outcome:
                            ReadOutcome::Rejected { message } | ReadOutcome::Uncertain { message },
                        ..
                    })
                    | ControlResult::Apply(ApplyReply {
                        outcome: ApplyOutcome::Uncertain { message },
                        ..
                    }) => message,
                    ControlResult::Apply(ApplyReply {
                        outcome: ApplyOutcome::Rejected { message },
                        ..
                    }) => {
                        if !matches!(task, Task::Restore | Task::VerifyRestore) {
                            self.notices.insert(device, message);
                            return;
                        }
                        message
                    }
                    ControlResult::Read(ReadReply {
                        outcome: ReadOutcome::Disconnected,
                        ..
                    }) => "Selected camera is no longer connected".into(),
                    _ => "Unexpected camera profile response".into(),
                };
                self.fail(device, task, message, now);
            }
        }
    }

    fn fail(&mut self, device: String, task: Task, issue: String, now: Instant) {
        match task {
            Task::Apply(_, plan) => self.recovering = Some((device, plan, issue)),
            Task::Restore | Task::VerifyRestore => self.retry_restore(&device, issue, now),
            _ => {
                self.notices.insert(device, issue);
            }
        }
    }

    fn retry_restore(&mut self, device: &str, issue: String, now: Instant) {
        if let Some((_, held)) = self.held.get_mut(device) {
            held.release = Some(Release::ReadAt(now + RESTORE_RETRY));
            self.notices.insert(device.into(), issue);
        }
    }

    fn assess_restore(
        &mut self,
        device: &str,
        controls: &[CameraControl],
        written: &[u32],
        errors: Option<String>,
        now: Instant,
    ) {
        let Some((_, held)) = self.held.get_mut(device) else {
            return;
        };
        match held.restore_state(controls, written) {
            Restoration::Complete => {
                let skipped_outside_edit = held.skipped_outside_edit;
                self.held.remove(device);
                if skipped_outside_edit {
                    self.notices.insert(
                        device.into(),
                        "Kept camera settings that changed outside this profile".into(),
                    );
                } else {
                    self.notices.remove(device);
                }
            }
            // Read after any failed write. A fresh read can begin the next guarded attempt.
            Restoration::Ready(attempt) if errors.is_none() => {
                held.release = Some(Release::Apply(attempt));
            }
            Restoration::Ready(_) | Restoration::Pending => {
                let issue = errors
                    .filter(|errors| !errors.is_empty())
                    .unwrap_or_else(|| "Waiting to confirm the previous camera values".into());
                self.retry_restore(device, issue, now);
            }
        }
    }
}

fn apply_command(
    device_id: String,
    values: Values,
    connection: String,
    expected: Values,
    require_mode_baseline: bool,
) -> ApplyCommand {
    ApplyCommand {
        device_id,
        intent: Uuid::new_v4(),
        saved_controls: values.into_iter().collect(),
        guard: ApplyGuard {
            connection,
            expected: Some(expected.into_iter().collect()),
            require_mode_baseline,
        },
    }
}

fn stable(control: &CameraControl) -> bool {
    control.writable() && control.flags & VOLATILE == 0
}

impl Plan {
    fn dependency(&self, id: u32) -> Option<u32> {
        camera_dependency(id, show_mode_present(&self.before))
    }

    fn affected(&self, id: u32) -> bool {
        self.desired.contains_key(&id)
            || self
                .dependency(id)
                .is_some_and(|mode| self.desired.contains_key(&mode))
    }

    fn check(&self) -> Result<(), String> {
        for (id, value) in &self.desired {
            let Some(control) = self.before.iter().find(|c| c.id == *id) else {
                return Err("Saved camera control is unavailable".into());
            };
            if control.current == Some(*value) {
                continue;
            }
            if let Some(dependent) = writable_mode_dependents(&self.before, *id)
                .find(|dependent| dependent.current.is_none() || dependent.flags & VOLATILE != 0)
            {
                return Err(format!("{} has no reversible baseline", dependent.name));
            }
            if stable(control) && control.current.is_some() {
                continue;
            }
            if control.flags & 0x17 == 0x10
                && self.dependency(*id).is_some_and(|mode| {
                    self.desired.get(&mode).is_some_and(|value| {
                        self.before.iter().any(|c| {
                            c.id == mode
                                && stable(c)
                                && c.current.is_some_and(|current| current != *value)
                        })
                    })
                })
            {
                continue;
            }
            return Err(format!("{} has no reversible baseline", control.name));
        }
        Ok(())
    }

    fn expected(&self) -> Values {
        self.before
            .iter()
            .filter_map(|control| {
                let is_mode = self
                    .desired
                    .keys()
                    .any(|&id| self.dependency(id) == Some(control.id));
                if is_mode || (self.affected(control.id) && stable(control)) {
                    readable_mode(control).map(|value| (control.id, value))
                } else {
                    None
                }
            })
            .collect()
    }

    fn held(&self, after: &[CameraControl], written: Option<&[u32]>) -> Option<Held> {
        let mut restore = BTreeMap::new();
        let mut expected = BTreeMap::new();
        for control in &self.before {
            let Some(value) = control
                .current
                .filter(|_| stable(control) && self.affected(control.id))
            else {
                continue;
            };
            let Some(current) = after.iter().find(|candidate| candidate.id == control.id) else {
                continue;
            };
            let mode_changed = self.dependency(control.id).is_some_and(|mode| {
                if written.is_some_and(|written| !written.contains(&mode)) {
                    return false;
                }
                self.desired.get(&mode).is_some_and(|desired| {
                    after
                        .iter()
                        .any(|c| c.id == mode && c.current == Some(*desired))
                        && self
                            .before
                            .iter()
                            .any(|c| c.id == mode && c.current != Some(*desired))
                })
            });
            if !mode_changed
                && (written.is_some_and(|written| !written.contains(&control.id))
                    || !self
                        .desired
                        .get(&control.id)
                        .is_some_and(|desired| Some(*desired) == current.current))
            {
                continue;
            }
            if current.current != Some(value) || mode_changed {
                restore.insert(control.id, value);
                if stable(current)
                    && let Some(value) = current.current
                {
                    expected.insert(control.id, value);
                }
            }
        }
        for mode in restore.keys().filter_map(|&id| self.dependency(id)) {
            if !restore.contains_key(&mode)
                && let Some(value) = self
                    .before
                    .iter()
                    .find(|c| c.id == mode)
                    .and_then(readable_mode)
            {
                expected.insert(mode, value);
            }
        }
        (!restore.is_empty()).then(|| Held {
            connection: self.connection.clone(),
            restore,
            expected,
            applied: self.desired.clone(),
            connection_changed: false,
            release: None,
            skipped_outside_edit: false,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const MODE: u32 = 0x009a0901;
    const EXPOSURE: u32 = 0x009a0902;
    const BRIGHTNESS: u32 = 0x00980900;

    fn control(id: u32, current: i32, flags: u32) -> CameraControl {
        CameraControl {
            id,
            name: format!("{id:x}"),
            kind: 1,
            minimum: 0,
            maximum: 100,
            step: 1,
            default: 10,
            current: Some(current),
            flags,
            menu: BTreeMap::new(),
        }
    }

    #[test]
    fn first_observation_rearms_a_previously_unavailable_camera() {
        let usb = tempfile::tempdir().unwrap();
        std::fs::write(usb.path().join("busnum"), "5").unwrap();
        std::fs::write(usb.path().join("devnum"), "12").unwrap();
        let instance = UsbInstance::read(usb.path()).unwrap();
        let mut controller = Controller::default();
        controller.attempted.insert("camera".into());
        controller.observe([("camera".into(), instance)].into());
        assert!(!controller.attempted.contains("camera"));
        controller.attempted.insert("camera".into());
        controller.observe([("camera".into(), instance)].into());
        assert!(controller.attempted.contains("camera"));
    }

    #[test]
    fn restoring_automatic_mode_leaves_its_fluctuating_exposure_to_the_camera() {
        let plan = Plan {
            connection: "camera-1".into(),
            desired: Values::from([(MODE, 1), (EXPOSURE, 80)]),
            before: vec![control(MODE, 3, 0), control(EXPOSURE, 25, 0x10 | VOLATILE)],
        };
        plan.check().unwrap();
        assert_eq!(plan.expected(), [(MODE, 3)].into());
        let held = plan
            .held(
                &[control(MODE, 1, 0), control(EXPOSURE, 80, 0)],
                Some(&[MODE, EXPOSURE]),
            )
            .unwrap();
        assert_eq!(held.restore, [(MODE, 3)].into());
        assert_eq!(held.expected, [(MODE, 1)].into());
    }

    #[test]
    fn show_mode_holds_and_releases_the_observed_framing_as_a_group() {
        use crate::camera::logitech::FIELD_OF_VIEW;
        let zoom = 0x009a090d;
        let plan = Plan {
            connection: "camera-1".into(),
            desired: Values::from([(SHOW_MODE, 1)]),
            before: vec![
                control(SHOW_MODE, 0, 0),
                control(FIELD_OF_VIEW, 78, 0),
                control(zoom, 80, 0),
            ],
        };
        plan.check().unwrap();
        assert_eq!(
            plan.expected(),
            [(SHOW_MODE, 0), (FIELD_OF_VIEW, 78), (zoom, 80)].into()
        );
        let after = vec![
            control(SHOW_MODE, 1, 0),
            control(FIELD_OF_VIEW, 65, 0),
            control(zoom, 40, 0),
        ];
        let mut held = plan.held(&after, Some(&[SHOW_MODE])).unwrap();
        assert_eq!(held.restore, plan.expected());
        let Restoration::Ready(restoration) = held.restore_state(&after, &[]) else {
            panic!("Expected a guarded framing restoration");
        };
        assert_eq!(restoration.values, plan.expected());
        let mut external = after;
        external[2].current = Some(41);
        assert!(matches!(
            held.restore_state(&external, &[]),
            Restoration::Complete
        ));
        assert!(held.skipped_outside_edit);
    }

    #[test]
    fn foreground_modes_require_the_original_manual_value_when_it_can_change() {
        let mut exposure = control(EXPOSURE, 45, 0);
        exposure.current = None;
        let mut plan = Plan {
            connection: "camera-1".into(),
            desired: Values::from([(MODE, 3)]),
            before: vec![control(MODE, 1, 0), exposure],
        };
        assert!(plan.check().unwrap_err().contains("reversible baseline"));
        plan.before[1].current = Some(45);
        plan.before[1].flags = VOLATILE;
        assert!(plan.check().unwrap_err().contains("reversible baseline"));
        plan.before[1].flags = 0;
        plan.check().unwrap();
        assert_eq!(plan.expected(), [(MODE, 1), (EXPOSURE, 45)].into());
    }

    #[test]
    fn read_only_mode_remains_a_guard_for_its_manual_setting() {
        let plan = Plan {
            connection: "camera-1".into(),
            desired: Values::from([(EXPOSURE, 50)]),
            before: vec![control(MODE, 1, 0x04), control(EXPOSURE, 45, 0)],
        };
        plan.check().unwrap();
        assert_eq!(plan.expected(), [(MODE, 1), (EXPOSURE, 45)].into());
        let after = [control(MODE, 1, 0x04), control(EXPOSURE, 50, 0)];
        let mut held = plan.held(&after, Some(&[EXPOSURE])).unwrap();
        assert_eq!(held.expected, [(MODE, 1), (EXPOSURE, 50)].into());
        assert!(matches!(
            held.restore_state(&after, &[]),
            Restoration::Ready(_)
        ));
    }

    #[test]
    fn restores_prior_manual_exposure_after_using_automatic_mode() {
        let plan = Plan {
            connection: "camera-1".into(),
            desired: Values::from([(MODE, 3)]),
            before: vec![control(MODE, 1, 0), control(EXPOSURE, 45, 0)],
        };
        assert_eq!(plan.expected(), [(MODE, 1), (EXPOSURE, 45)].into());
        let held = plan
            .held(
                &[control(MODE, 3, 0), control(EXPOSURE, 27, 0x10 | VOLATILE)],
                Some(&[MODE]),
            )
            .unwrap();
        assert_eq!(held.restore, [(MODE, 1), (EXPOSURE, 45)].into());
        assert_eq!(held.expected, [(MODE, 3)].into());
    }

    #[test]
    fn a_matching_value_written_by_another_client_is_never_claimed() {
        let plan = Plan {
            connection: "camera-1".into(),
            desired: Values::from([(EXPOSURE, 55)]),
            before: vec![control(MODE, 1, 0), control(EXPOSURE, 45, 0)],
        };
        assert_eq!(plan.expected(), [(MODE, 1), (EXPOSURE, 45)].into());
        assert!(
            plan.held(&[control(MODE, 1, 0), control(EXPOSURE, 55, 0)], Some(&[]))
                .is_none()
        );
    }

    #[test]
    fn partial_restore_uses_the_current_guard_and_rejects_an_outside_edit() {
        let plan = Plan {
            connection: "camera-1".into(),
            desired: [(BRIGHTNESS, 60), (EXPOSURE, 80)].into(),
            before: vec![
                control(MODE, 1, 0),
                control(BRIGHTNESS, 10, 0),
                control(EXPOSURE, 24, 0),
            ],
        };
        let mut held = plan
            .held(
                &[
                    control(MODE, 1, 0),
                    control(BRIGHTNESS, 60, 0),
                    control(EXPOSURE, 80, 0),
                ],
                Some(&[BRIGHTNESS, EXPOSURE]),
            )
            .unwrap();
        let Restoration::Ready(attempt) = held.restore_state(
            &[
                control(MODE, 1, 0),
                control(BRIGHTNESS, 10, 0),
                control(EXPOSURE, 80, 0),
            ],
            &[],
        ) else {
            panic!("expected a guarded retry after partial restoration");
        };
        assert_eq!(attempt.expected, [(MODE, 1), (EXPOSURE, 80)].into());
        assert_eq!(attempt.values, [(EXPOSURE, 24)].into());
        assert!(matches!(
            held.restore_state(
                &[
                    control(MODE, 3, 0),
                    control(BRIGHTNESS, 10, 0),
                    control(EXPOSURE, 80, 0)
                ],
                &[],
            ),
            Restoration::Complete
        ));
        assert!(held.skipped_outside_edit);
        assert!(held.restore.is_empty());
        assert!(matches!(
            held.restore_state(
                &[
                    control(MODE, 1, 0),
                    control(BRIGHTNESS, 10, 0),
                    control(EXPOSURE, 24, 0)
                ],
                &[],
            ),
            Restoration::Complete
        ));
    }

    #[test]
    fn a_changed_mode_protects_its_manual_value_and_restores_independent_controls() {
        let plan = Plan {
            connection: "camera-1".into(),
            desired: [(MODE, 2), (EXPOSURE, 80), (BRIGHTNESS, 60)].into(),
            before: vec![
                control(MODE, 1, 0),
                control(EXPOSURE, 24, 0),
                control(BRIGHTNESS, 10, 0),
            ],
        };
        for (mode, exposure) in [(2, 90), (3, 80)] {
            let mut held = plan
                .held(
                    &[
                        control(MODE, 2, 0),
                        control(EXPOSURE, 80, 0),
                        control(BRIGHTNESS, 60, 0),
                    ],
                    Some(&[MODE, EXPOSURE, BRIGHTNESS]),
                )
                .unwrap();
            let readings = [
                control(MODE, mode, 0),
                control(EXPOSURE, exposure, 0),
                control(BRIGHTNESS, 60, 0),
            ];
            let Restoration::Ready(attempt) = held.restore_state(&readings, &[]) else {
                panic!("expected a guarded restore of brightness only");
            };
            assert_eq!(attempt.expected, [(BRIGHTNESS, 60)].into());
            assert_eq!(attempt.values, [(BRIGHTNESS, 10)].into());
            assert!(held.skipped_outside_edit);
        }
    }

    #[test]
    fn an_unreadable_setting_does_not_delay_or_reclaim_an_independent_restore() {
        let plan = Plan {
            connection: "camera-1".into(),
            desired: [(MODE, 2), (EXPOSURE, 80), (BRIGHTNESS, 60)].into(),
            before: vec![
                control(MODE, 1, 0),
                control(EXPOSURE, 24, 0),
                control(BRIGHTNESS, 10, 0),
            ],
        };
        let applied = [
            control(MODE, 2, 0),
            control(EXPOSURE, 80, 0),
            control(BRIGHTNESS, 60, 0),
        ];
        let mut held = plan
            .held(&applied, Some(&[MODE, EXPOSURE, BRIGHTNESS]))
            .unwrap();
        let mut unreadable = control(EXPOSURE, 80, 0);
        unreadable.current = None;
        let during_failure = [applied[0].clone(), unreadable, applied[2].clone()];
        let Restoration::Ready(attempt) = held.restore_state(&during_failure, &[]) else {
            panic!("brightness should be restorable while exposure is unreadable");
        };
        assert_eq!(attempt.values, [(BRIGHTNESS, 10)].into());
        assert_eq!(attempt.expected, [(BRIGHTNESS, 60)].into());

        let mut after_brightness = during_failure;
        after_brightness[2].current = Some(10);
        assert!(matches!(
            held.restore_state(&after_brightness, &[BRIGHTNESS]),
            Restoration::Pending
        ));
        assert_eq!(held.restore, [(MODE, 1), (EXPOSURE, 24)].into());

        // Exposure recovers after another program sets brightness to the
        // same value that the profile previously used.
        let Restoration::Ready(attempt) = held.restore_state(&applied, &[]) else {
            panic!("a recovered exposure reading should allow the next restore");
        };
        assert_eq!(attempt.values, [(MODE, 1), (EXPOSURE, 24)].into());
        assert_eq!(attempt.expected, [(MODE, 2), (EXPOSURE, 80)].into());
    }

    #[test]
    fn a_verified_mode_restore_can_pin_a_newly_readable_value() {
        let plan = Plan {
            connection: "camera-1".into(),
            desired: [(MODE, 3)].into(),
            before: vec![control(MODE, 1, 0), control(EXPOSURE, 45, 0)],
        };
        let mut held = plan
            .held(
                &[control(MODE, 3, 0), control(EXPOSURE, 27, 0x10 | VOLATILE)],
                Some(&[MODE]),
            )
            .unwrap();
        let controls = [control(MODE, 1, 0), control(EXPOSURE, 27, 0)];
        assert!(matches!(
            held.restore_state(&controls, &[]),
            Restoration::Pending
        ));
        assert!(matches!(
            held.restore_state(&controls, &[MODE]),
            Restoration::Ready(_)
        ));
        let Restoration::Ready(attempt) = held.restore_state(&controls, &[]) else {
            panic!("the verified mode change should arm the next read's guard");
        };
        assert_eq!(attempt.expected, [(MODE, 1), (EXPOSURE, 27)].into());
        assert_eq!(attempt.values, [(MODE, 1), (EXPOSURE, 45)].into());
    }

    #[test]
    fn a_missing_helper_device_does_not_release_a_camera_still_seen_on_usb() {
        let usb = tempfile::tempdir().unwrap();
        std::fs::write(usb.path().join("busnum"), "5").unwrap();
        std::fs::write(usb.path().join("devnum"), "12").unwrap();
        let instance = UsbInstance::read(usb.path()).unwrap();
        let plan = Plan {
            connection: "camera-1".into(),
            desired: [(BRIGHTNESS, 60)].into(),
            before: vec![control(BRIGHTNESS, 10, 0)],
        };
        let held = plan
            .held(&[control(BRIGHTNESS, 60, 0)], Some(&[BRIGHTNESS]))
            .unwrap();
        let mut controller = Controller::default();
        controller.observe([("camera".into(), instance)].into());
        controller
            .held
            .insert("camera".into(), (Uuid::new_v4(), held));
        let verify_missing = |controller: &mut Controller| {
            controller.complete(
                Flight {
                    device: "camera".into(),
                    task: Task::VerifyRestore,
                    reply: std::sync::mpsc::channel().1,
                    connection_changed: false,
                },
                ControlResult::Read(ReadReply {
                    command: ReadCommand {
                        device_id: "camera".into(),
                        intent: Uuid::new_v4(),
                    },
                    outcome: ReadOutcome::Disconnected,
                }),
                Instant::now(),
            );
        };
        verify_missing(&mut controller);
        assert!(controller.busy("camera"));
        controller.observe(BTreeMap::new());
        verify_missing(&mut controller);
        assert!(!controller.busy("camera"));
    }
}
