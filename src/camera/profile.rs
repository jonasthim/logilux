//! Foreground camera settings use the existing bounded control worker.
use super::{
    CameraControl,
    control::{VOLATILE, camera_dependency},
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
}

enum Task {
    Read(Uuid, Values),
    Apply(Uuid, Plan),
    Recover(Plan, String),
    Restore,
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
                Ok(result) => self.complete(flight, result),
                Err(TryRecvError::Empty) => {
                    self.flight = Some(flight);
                    return;
                }
                Err(TryRecvError::Disconnected) => {
                    self.fail(flight, "Camera worker disconnected".into())
                }
            }
        }
        if helper.active_count() != 0 {
            return;
        }
        if let Some((device, plan, issue)) = self.recovering.take() {
            self.read(helper, device, Task::Recover(plan, issue));
            return;
        }
        let settled = self.ready_at.is_none_or(|ready| now >= ready);
        let release = self
            .held
            .iter()
            .find(|(device, (profile_id, held))| {
                self.editing(device)
                    || held.connection_changed
                    || (settled && !self.still_requested(*profile_id, device, &held.applied))
            })
            .map(|(device, _)| device.clone());
        if let Some(device) = release {
            let (_, held) = self.held.remove(&device).expect("matched owned camera");
            if self.editing(&device) {
                self.attempted.remove(&device);
            }
            self.apply(
                helper,
                device,
                held.restore,
                held.connection,
                held.expected,
                Task::Restore,
            );
            return;
        }
        if !settled {
            return;
        }
        if let Some((device, profile, plan)) = self.prepared.take()
            && self.still_requested(profile, &device, &plan.desired)
        {
            let expected = plan.expected();
            self.apply(
                helper,
                device,
                plan.desired.clone(),
                plan.connection.clone(),
                expected,
                Task::Apply(profile, plan),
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
            self.read(helper, device, task);
        }
    }

    fn read(&mut self, helper: &mut ControlHelpers, device: String, task: Task) {
        let operation = ControlOperation::Read(ReadCommand {
            device_id: device.clone(),
            intent: Uuid::new_v4(),
        });
        self.begin(helper, device, task, operation);
    }

    fn apply(
        &mut self,
        helper: &mut ControlHelpers,
        device: String,
        values: Values,
        connection: String,
        expected: Values,
        task: Task,
    ) {
        let operation = ControlOperation::Apply(ApplyCommand {
            device_id: device.clone(),
            intent: Uuid::new_v4(),
            saved_controls: values.into_iter().collect(),
            guard: Some(ApplyGuard {
                connection,
                expected: expected.into_iter().collect(),
            }),
        });
        self.begin(helper, device, task, operation);
    }

    fn begin(
        &mut self,
        helper: &mut ControlHelpers,
        device: String,
        task: Task,
        operation: ControlOperation,
    ) {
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
                self.notices.insert(device, error.to_string());
            }
        }
    }

    fn complete(&mut self, flight: Flight, result: ControlResult) {
        let Flight {
            device,
            task,
            reply,
            connection_changed,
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
                    outcome: ApplyOutcome::Verified { report, .. },
                    ..
                }),
            ) => {
                if !report.errors.is_empty() {
                    self.notices.insert(device, report.errors.join("\n"));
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
                        self.notices.insert(device, message);
                        return;
                    }
                    _ => "Unexpected camera profile response".into(),
                };
                self.fail(
                    Flight {
                        device,
                        task,
                        reply,
                        connection_changed,
                    },
                    message,
                );
            }
        }
    }

    fn fail(&mut self, flight: Flight, issue: String) {
        if let Task::Apply(_, plan) = flight.task {
            self.recovering = Some((flight.device, plan, issue));
        } else {
            self.notices.insert(flight.device, issue);
        }
    }
}

fn stable(control: &CameraControl) -> bool {
    control.writable() && control.flags & VOLATILE == 0
}

impl Plan {
    fn affected(&self, id: u32) -> bool {
        self.desired.contains_key(&id)
            || camera_dependency(id).is_some_and(|mode| self.desired.contains_key(&mode))
    }

    fn check(&self) -> Result<(), String> {
        for (id, value) in &self.desired {
            let Some(control) = self.before.iter().find(|c| c.id == *id) else {
                return Err("Saved camera control is unavailable".into());
            };
            if control.current == Some(*value) {
                continue;
            }
            if stable(control) && control.current.is_some() {
                continue;
            }
            if control.flags & 0x17 == 0x10
                && camera_dependency(*id).is_some_and(|mode| {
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
                ((self.affected(control.id)
                    || self
                        .desired
                        .keys()
                        .any(|id| camera_dependency(*id) == Some(control.id)))
                    && stable(control))
                .then_some((control.id, control.current?))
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
            let mode_changed = camera_dependency(control.id).is_some_and(|mode| {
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
        (!restore.is_empty()).then(|| Held {
            connection: self.connection.clone(),
            restore,
            expected,
            applied: self.desired.clone(),
            connection_changed: false,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const MODE: u32 = 0x009a0901;
    const EXPOSURE: u32 = 0x009a0902;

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
}
