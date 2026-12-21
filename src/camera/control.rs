//! A single hardware adjustment distinguishes rejection from an uncertain write.
use super::control_helper::{ApplyGuard, ApplyOutcome};
use super::{
    CameraControl, Control, IMAGE_STABILIZATION, SET_CONTROL, SHOW_MODE, control_registered,
    controls_on_file, ioctl,
    logitech::{
        FIELD_OF_VIEW, LogitechControl, VideoPipeControl, describe_backlight_hdr,
        uses_backlight_hdr,
    },
};
use crate::devices::{ApplyReport, Device};
use crate::error::{Error, Result};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs::File};

pub trait ControlIo {
    fn controls(&mut self) -> Result<Vec<CameraControl>>;
    fn set(&mut self, id: u32, value: i32) -> Result<()>;
    fn current(&mut self, id: u32) -> Result<i32>;
    fn connection(&mut self) -> Result<String> {
        Err(crate::error::Error::Unavailable(
            "Camera connection proof is unavailable".into(),
        ))
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum Adjustment {
    Verified {
        previous: i32,
        before: Vec<CameraControl>,
        controls: Vec<CameraControl>,
    },
    Rejected {
        message: String,
    },
    Uncertain {
        message: String,
        before: Option<Vec<CameraControl>>,
    },
}

pub fn adjust(io: &mut impl ControlIo, id: u32, value: i32) -> Adjustment {
    adjust_checked(io, id, value, None)
}
fn adjust_checked(
    io: &mut impl ControlIo,
    id: u32,
    value: i32,
    expected: Option<i32>,
) -> Adjustment {
    let controls = match io.controls() {
        Ok(controls) => controls,
        Err(error) => {
            return Adjustment::Rejected {
                message: error.to_string(),
            };
        }
    };
    let Some(control) = controls.iter().find(|c| c.id == id) else {
        return Adjustment::Rejected {
            message: "Camera no longer exposes this control".into(),
        };
    };
    let Some(previous) = control.current else {
        return Adjustment::Rejected {
            message: "Camera cannot provide the current value for reversible preview".into(),
        };
    };
    if previous == value {
        return Adjustment::Verified {
            previous,
            before: controls.clone(),
            controls,
        };
    }
    if expected.is_some_and(|expected| previous != expected) {
        return Adjustment::Rejected {
            message: "Camera value changed since preview; refresh controls before trying again"
                .into(),
        };
    }
    if let Err(error) = control.validate_value(value) {
        return Adjustment::Rejected {
            message: error.to_string(),
        };
    }
    if let Some(dependent) = unreadable_mode_dependency(&controls, id) {
        return Adjustment::Rejected {
            message: format!(
                "Refresh controls so {} can be restored before changing {}",
                dependent.name, control.name
            ),
        };
    }
    let before = controls;
    if let Err(error) = io.set(id, value) {
        return Adjustment::Uncertain {
            before: Some(before),
            message: error.to_string(),
        };
    }
    match io.current(id) {
        Ok(current) if current == value => {}
        Ok(_) => {
            return Adjustment::Uncertain {
                before: Some(before),
                message: "Camera readback did not match the requested value".into(),
            };
        }
        Err(error) => {
            return Adjustment::Uncertain {
                before: Some(before),
                message: error.to_string(),
            };
        }
    }
    let controls = match io.controls() {
        Ok(controls) => controls,
        Err(error) => {
            return Adjustment::Uncertain {
                before: Some(before),
                message: error.to_string(),
            };
        }
    };
    if !controls
        .iter()
        .any(|c| c.id == id && c.current == Some(value))
    {
        return Adjustment::Uncertain {
            before: Some(before),
            message: "Camera control changed or became unreadable after adjustment".into(),
        };
    }
    Adjustment::Verified {
        previous,
        before,
        controls,
    }
}

pub fn adjust_if_current(
    io: &mut impl ControlIo,
    id: u32,
    value: i32,
    expected: i32,
) -> Adjustment {
    adjust_checked(io, id, value, Some(expected))
}

pub fn adjust_connected(
    io: &mut impl ControlIo,
    observed: &str,
    current_connection: &str,
    id: u32,
    value: i32,
    expected: i32,
) -> Adjustment {
    if observed.is_empty() || observed != current_connection {
        return Adjustment::Rejected{message:"Camera connection changed since controls were read; refresh before previewing values".into()};
    }
    adjust_if_current(io, id, value, expected)
}
pub fn adjust_bound(
    io: &mut impl ControlIo,
    observed: &str,
    id: u32,
    value: i32,
    expected: i32,
) -> Adjustment {
    let current = match io.connection() {
        Ok(current) => current,
        Err(error) => {
            return Adjustment::Rejected {
                message: error.to_string(),
            };
        }
    };
    let outcome = adjust_connected(io, observed, &current, id, value, expected);
    if let Adjustment::Verified { before, .. } = &outcome
        && !matches!(io.connection(),Ok(after) if after==observed)
    {
        return Adjustment::Uncertain {
            message: "Camera connection changed before the adjustment could be confirmed".into(),
            before: Some(before.clone()),
        };
    }
    outcome
}
/// Driver IO belongs only in the owned deadline-bounded helper.
pub fn adjust_device(
    device: &Device,
    connection: &str,
    id: u32,
    value: i32,
    expected: i32,
) -> Adjustment {
    match NativeControlIo::open(device, true) {
        Ok(mut io) => adjust_bound(&mut io, connection, id, value, expected),
        Err(error) => Adjustment::Rejected {
            message: error.to_string(),
        },
    }
}

pub(super) fn apply_saved(
    device: &Device,
    desired: &BTreeMap<u32, i32>,
    guard: Option<&ApplyGuard>,
) -> ApplyOutcome {
    let mut io = match NativeControlIo::open(device, true) {
        Ok(source) => source,
        Err(error) => {
            return ApplyOutcome::Rejected {
                message: error.to_string(),
            };
        }
    };
    apply_saved_to(&mut io, &device.id, desired, guard)
}

fn apply_saved_to(
    io: &mut impl ControlIo,
    device_id: &str,
    desired: &BTreeMap<u32, i32>,
    guard: Option<&ApplyGuard>,
) -> ApplyOutcome {
    if let Some(guard) = guard
        && let Err(error) = check_guard(io, desired, guard)
    {
        return ApplyOutcome::Rejected {
            message: error.to_string(),
        };
    }
    let return_readings = guard.is_some_and(|guard| guard.expected.is_some());
    match apply_controls(io, device_id, desired, guard) {
        Ok(batch) => ApplyOutcome::Verified {
            report: batch.report,
            controls: if return_readings {
                batch.controls
            } else {
                Vec::new()
            },
            written: if return_readings {
                batch.written
            } else {
                Vec::new()
            },
        },
        Err(error) => ApplyOutcome::Uncertain {
            message: error.to_string(),
        },
    }
}

fn check_guard(
    io: &mut impl ControlIo,
    desired: &BTreeMap<u32, i32>,
    guard: &ApplyGuard,
) -> Result<()> {
    if io.connection()? != guard.connection {
        return Err(Error::Unavailable(
            "Camera connection changed before the profile could be applied".into(),
        ));
    }
    let Some(expected) = &guard.expected else {
        return Ok(());
    };
    let controls = io.controls()?;
    let show_mode = show_mode_present(&controls)
        || desired.contains_key(&SHOW_MODE)
        || expected.iter().any(|&(id, _)| id == SHOW_MODE);
    for (id, value) in expected {
        // The per-mode guard can reject a changed manual baseline while
        // still applying independent settings in a foreground profile.
        if guard.require_mode_baseline
            && (camera_dependency(*id, show_mode).is_some_and(|mode| desired.contains_key(&mode))
                || desired
                    .keys()
                    .any(|&dependent| camera_dependency(dependent, show_mode) == Some(*id)))
        {
            continue;
        }
        if !controls
            .iter()
            .any(|control| control.id == *id && control.current == Some(*value))
        {
            return Err(Error::Unavailable(
                "Camera values changed since the foreground profile was prepared".into(),
            ));
        }
    }
    Ok(())
}

pub(crate) fn show_mode_present(controls: &[CameraControl]) -> bool {
    controls.iter().any(|control| control.id == SHOW_MODE)
}

pub(crate) fn camera_dependency(id: u32, show_mode: bool) -> Option<u32> {
    match id {
        0x0098091a => Some(0x0098090c), // White balance temperature.
        0x009a0902 => Some(0x009a0901), // Exposure time.
        0x009a090a => Some(0x009a090c), // Focus distance.
        // Show Mode can change framing. The existing StreamCam stabilization
        // path remains the zoom dependency when Show Mode is unavailable.
        FIELD_OF_VIEW | 0x009a0908 | 0x009a0909 | 0x009a090d if show_mode => Some(SHOW_MODE),
        0x009a090d => Some(IMAGE_STABILIZATION),
        _ => None,
    }
}

pub(super) fn writable_mode_dependents(
    controls: &[CameraControl],
    mode: u32,
) -> impl Iterator<Item = &CameraControl> {
    let show_mode = mode == SHOW_MODE || show_mode_present(controls);
    controls.iter().filter(move |control| {
        control.writable() && camera_dependency(control.id, show_mode) == Some(mode)
    })
}

pub(crate) fn unreadable_mode_dependency(
    controls: &[CameraControl],
    mode: u32,
) -> Option<&CameraControl> {
    writable_mode_dependents(controls, mode).find(|control| {
        control.current.is_none() || (mode == SHOW_MODE && control.flags & VOLATILE != 0)
    })
}

pub(crate) const VOLATILE: u32 = 0x0080;

pub(super) fn readable_mode(control: &CameraControl) -> Option<i32> {
    control.current.filter(|_| control.flags & VOLATILE == 0)
}

const MODE_CONTROLS: [u32; 6] = [
    0x0098090c,
    0x009a0901,
    0x009a090c,
    FIELD_OF_VIEW,
    IMAGE_STABILIZATION,
    SHOW_MODE,
];

fn has_current_mode_baseline(
    controls: &[CameraControl],
    mode: u32,
    expected: &[(u32, i32)],
    require_complete: bool,
) -> bool {
    let mut dependents = writable_mode_dependents(controls, mode);
    // Applying a profile requires a baseline for every writable dependent.
    // Restoring a mode can make a previously inactive control writable.
    if require_complete
        && !dependents.all(|control| {
            control.flags & VOLATILE == 0
                && control
                    .current
                    .is_some_and(|value| expected.contains(&(control.id, value)))
        })
    {
        return false;
    }
    // Also protect a previously writable setting that stopped reporting.
    let show_mode = mode == SHOW_MODE
        || show_mode_present(controls)
        || expected.iter().any(|&(id, _)| id == SHOW_MODE);
    expected
        .iter()
        .filter(|(id, _)| camera_dependency(*id, show_mode) == Some(mode))
        .all(|&(id, value)| {
            controls.iter().any(|control| {
                control.id == id
                    && (!require_complete || control.writable())
                    && readable_mode(control) == Some(value)
            })
        })
}

#[derive(Debug)]
struct BatchResult {
    report: ApplyReport,
    controls: Vec<CameraControl>,
    written: Vec<u32>,
}

fn apply_controls(
    io: &mut impl ControlIo,
    device_id: &str,
    desired: &BTreeMap<u32, i32>,
    guard: Option<&ApplyGuard>,
) -> Result<BatchResult> {
    let mut report = ApplyReport {
        device_id: device_id.into(),
        ..Default::default()
    };
    if desired.is_empty() {
        report
            .unavailable
            .push("No camera controls have been changed in this profile.".into());
        return Ok(BatchResult {
            report,
            controls: vec![],
            written: vec![],
        });
    }

    let connection = io.connection()?;
    let mut requests: Vec<_> = desired.iter().collect();
    requests.sort_by_key(|(id, _)| (**id != SHOW_MODE, !MODE_CONTROLS.contains(id), **id));
    let changed =
        || Error::Unavailable("Camera connection changed while applying saved settings".into());
    if guard.is_some_and(|guard| guard.connection != connection) {
        return Err(changed());
    }
    let require_mode_baseline = guard.is_some_and(|guard| guard.require_mode_baseline);
    let expected_values = guard.and_then(|guard| guard.expected.as_deref());
    let mut verify = Vec::new();
    let mut written = Vec::new();
    let mut confirmed_modes = Vec::new();
    for (&id, &value) in requests {
        let live = io.controls()?;
        if io.connection()? != connection {
            return Err(changed());
        }
        let Some(control) = live.iter().find(|control| control.id == id) else {
            report
                .errors
                .push(format!("Control {id:08x} is no longer available"));
            continue;
        };
        let expected = expected_values.and_then(|values| {
            values
                .iter()
                .find_map(|&(target, expected)| (target == id).then_some(expected))
        });
        let show_mode = show_mode_present(&live)
            || desired.contains_key(&SHOW_MODE)
            || expected_values.is_some_and(|values| values.iter().any(|&(id, _)| id == SHOW_MODE));
        let mode = camera_dependency(id, show_mode);
        let mode_applied = mode.is_some_and(|mode| confirmed_modes.contains(&mode));
        if let Some(values) = expected_values
            && let Some(mode) = mode
        {
            let mode_control = live.iter().find(|entry| entry.id == mode);
            let live_mode = mode_control.and_then(readable_mode);
            let observed_mode = values
                .iter()
                .find_map(|&(target, value)| (target == mode).then_some(value));
            let requested_mode_unavailable = desired
                .get(&mode)
                .is_some_and(|&expected| live_mode != Some(expected));
            let mode_changed = !mode_applied
                && observed_mode.map_or(mode_control.is_some(), |value| live_mode != Some(value));
            if requested_mode_unavailable || mode_changed {
                report.errors.push(format!(
                    "{} could not be changed because its camera mode changed or is unavailable",
                    control.name
                ));
                continue;
            }
            if require_mode_baseline && !mode_applied && expected.is_none() {
                report.errors.push(format!(
                    "{} could not be changed because there is no reversible manual baseline",
                    control.name
                ));
                continue;
            }
        }
        if !mode_applied && expected.is_some_and(|expected| control.current != Some(expected)) {
            report.errors.push(format!(
                "{} changed during the camera application",
                control.name
            ));
            continue;
        }
        let matching = control.current == Some(value);
        if !matching {
            if let Some(values) = expected_values
                && MODE_CONTROLS.contains(&id)
                && !has_current_mode_baseline(&live, id, values, require_mode_baseline)
            {
                report.errors.push(format!(
                    "{} could not be changed because the manual camera value changed or became unavailable",
                    control.name
                ));
                continue;
            }
            if expected_values.is_some() && control.flags & VOLATILE != 0 {
                report
                    .errors
                    .push(format!("{} is changing automatically", control.name));
                continue;
            }
            if let Err(error) = control
                .validate_value(value)
                .and_then(|_| io.set(id, value))
            {
                report.errors.push(format!("{}: {error}", control.name));
                continue;
            }
            // A successful driver write may still need a later restoration if
            // immediate readback fails. The final controls are the ownership proof.
            written.push(id);
            match io.current(id) {
                Ok(current) if current == value => {
                    if MODE_CONTROLS.contains(&id) {
                        confirmed_modes.push(id);
                    }
                }
                Ok(_) => {
                    report.errors.push(format!(
                        "{} readback did not match the saved setting",
                        control.name
                    ));
                    continue;
                }
                Err(error) => {
                    report.errors.push(format!("{}: {error}", control.name));
                    continue;
                }
            }
        }
        verify.push((id, value, control.name.clone(), matching));
    }
    let final_controls = io.controls()?;
    if io.connection()? != connection {
        return Err(changed());
    }
    for (id, value, name, matching) in verify {
        if final_controls
            .iter()
            .any(|control| control.id == id && control.current == Some(value))
        {
            let result = if matching {
                "already matches the saved setting"
            } else {
                "(readback verified)"
            };
            report.applied.push(format!("{name} {result}"));
        } else {
            report
                .errors
                .push(format!("{name} readback did not match the saved setting"));
        }
    }
    Ok(BatchResult {
        report,
        controls: final_controls,
        written,
    })
}

// Every operation uses the same validated file object. No control operation
// resolves or reopens its former path after the camera identity was checked.
pub(super) struct NativeControlIo {
    file: File,
    path: std::path::PathBuf,
    extensions: Vec<LogitechControl>,
    backlight_hdr: bool,
}

impl NativeControlIo {
    pub(super) fn open(device: &Device, write: bool) -> Result<Self> {
        let (path, file) = super::open_capture_node(device, write, None)?;
        let mut io = Self {
            file,
            path,
            extensions: Vec::new(),
            backlight_hdr: uses_backlight_hdr(&device.usb_id),
        };
        let kinds = VideoPipeControl::for_usb_id(&device.usb_id);
        if !kinds.is_empty() {
            let connection = io.connection()?;
            for &kind in kinds {
                if kind == VideoPipeControl::Stabilization
                    && control_registered(&io.file, kind.id())?
                {
                    continue;
                }
                if let Some(control) = kind.find(&io.file, &io.path) {
                    io.extensions.push(control);
                }
            }
            if io.connection()? != connection {
                return Err(Error::Unavailable(
                    "Camera connection changed while discovering controls".into(),
                ));
            }
        }
        Ok(io)
    }

    fn extension_for(&self, id: u32) -> Result<Option<LogitechControl>> {
        let control = self
            .extensions
            .iter()
            .copied()
            .find(|control| control.kind.id() == id);
        if VideoPipeControl::is_extension_only_id(id) && control.is_none() {
            return Err(Error::Unavailable(
                "Camera no longer exposes the requested Logitech control".into(),
            ));
        }
        Ok(control)
    }
}
impl ControlIo for NativeControlIo {
    fn connection(&mut self) -> Result<String> {
        super::connection_in(&self.file, &self.path, std::path::Path::new("/sys"))
    }
    fn controls(&mut self) -> Result<Vec<CameraControl>> {
        let mut controls = controls_on_file(&self.file)?;
        let available = 512usize.saturating_sub(controls.len());
        controls.extend(
            self.extensions
                .iter()
                .filter_map(|control| control.control(&self.file).ok())
                .take(available),
        );
        if self.backlight_hdr {
            describe_backlight_hdr(&mut controls);
        }
        Ok(controls)
    }
    fn set(&mut self, id: u32, value: i32) -> Result<()> {
        if let Some(control) = self.extension_for(id)? {
            control.set(&self.file, value)?;
            if id == SHOW_MODE {
                // The camera's autonomous framing can settle about a second
                // after Show Mode changes. The owned helper remains bounded.
                std::thread::sleep(std::time::Duration::from_millis(1100));
            }
        } else {
            ioctl(&self.file, SET_CONTROL, &mut Control { id, value })?;
        }
        Ok(())
    }
    fn current(&mut self, id: u32) -> Result<i32> {
        if let Some(control) = self.extension_for(id)? {
            Ok(control.current(&self.file)?)
        } else {
            super::current(&self.file, id)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AUTO_EXPOSURE: u32 = MODE_CONTROLS[1];
    const EXPOSURE: u32 = 0x009a0902;
    const BRIGHTNESS: u32 = 0x00980900;

    struct BatchCamera {
        values: BTreeMap<u32, i32>,
        changes: Vec<u32>,
        connection_checks: usize,
        replace_at: usize,
        drift: bool,
        immediate_failure: Option<u32>,
        unreadable: Option<u32>,
        mode_after_readback: Option<i32>,
        manual_became_writable: bool,
    }

    impl BatchCamera {
        fn new() -> Self {
            Self {
                values: BTreeMap::from([(AUTO_EXPOSURE, 3), (EXPOSURE, 20), (BRIGHTNESS, 10)]),
                changes: Vec::new(),
                connection_checks: 0,
                replace_at: 0,
                drift: false,
                immediate_failure: None,
                unreadable: None,
                mode_after_readback: None,
                manual_became_writable: false,
            }
        }
    }

    impl ControlIo for BatchCamera {
        fn controls(&mut self) -> Result<Vec<CameraControl>> {
            Ok(self
                .values
                .iter()
                .map(|(&id, &value)| CameraControl {
                    id,
                    name: format!("Control {id:08x}"),
                    kind: 1,
                    minimum: 0,
                    maximum: 100,
                    step: 1,
                    default: 10,
                    current: (self.unreadable != Some(id)).then_some(value),
                    flags: if id == EXPOSURE
                        && !self.manual_became_writable
                        && self
                            .values
                            .get(&AUTO_EXPOSURE)
                            .is_some_and(|mode| !matches!(mode, 1 | 2))
                    {
                        0x10
                    } else {
                        0
                    },
                    menu: BTreeMap::new(),
                })
                .collect())
        }

        fn connection(&mut self) -> Result<String> {
            self.connection_checks += 1;
            let number = if self.replace_at != 0 && self.connection_checks >= self.replace_at {
                2
            } else {
                1
            };
            Ok(format!("connection-{number}"))
        }

        fn set(&mut self, id: u32, value: i32) -> Result<()> {
            self.changes.push(id);
            self.values.insert(id, value);
            if id == EXPOSURE && self.drift {
                self.values.insert(BRIGHTNESS, 45);
            }
            if id == SHOW_MODE && value == 1 {
                self.values.insert(FIELD_OF_VIEW, 65);
                self.values.insert(0x009a090d, 40);
            }
            Ok(())
        }

        fn current(&mut self, id: u32) -> Result<i32> {
            if self.immediate_failure == Some(id) {
                return Err(Error::Timeout);
            }
            let value = self.values[&id];
            if id == AUTO_EXPOSURE
                && let Some(next) = self.mode_after_readback.take()
            {
                self.values.insert(id, next);
            }
            Ok(value)
        }
    }

    #[test]
    fn show_mode_precedes_and_guards_dependent_framing_writes() {
        let zoom = 0x009a090d;
        let mut driver = BatchCamera::new();
        driver
            .values
            .extend([(SHOW_MODE, 0), (FIELD_OF_VIEW, 78), (zoom, 80)]);
        let desired = BTreeMap::from([(SHOW_MODE, 1), (FIELD_OF_VIEW, 90), (zoom, 95)]);
        let guard = ApplyGuard {
            connection: "connection-1".into(),
            expected: Some(vec![(SHOW_MODE, 0), (FIELD_OF_VIEW, 78), (zoom, 80)]),
            require_mode_baseline: true,
        };
        let outcome = apply_saved_to(&mut driver, "camera", &desired, Some(&guard));
        let ApplyOutcome::Verified {
            report, written, ..
        } = outcome
        else {
            panic!("Unexpected apply outcome: {outcome:?}");
        };
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        assert_eq!(written, [SHOW_MODE, FIELD_OF_VIEW, zoom]);
        assert_eq!(driver.values[&FIELD_OF_VIEW], 90);
        assert_eq!(driver.values[&zoom], 95);
        assert_eq!(camera_dependency(zoom, false), Some(IMAGE_STABILIZATION));
        assert_eq!(camera_dependency(zoom, true), Some(SHOW_MODE));

        let mut stale = BatchCamera::new();
        stale
            .values
            .extend([(SHOW_MODE, 0), (FIELD_OF_VIEW, 78), (zoom, 81)]);
        let outcome = apply_saved_to(&mut stale, "camera", &desired, Some(&guard));
        let ApplyOutcome::Verified {
            report, written, ..
        } = outcome
        else {
            panic!("Unexpected stale outcome: {outcome:?}");
        };
        assert!(!report.errors.is_empty());
        assert!(written.is_empty());
        assert_eq!(stale.values[&zoom], 81);
    }

    fn saved() -> BTreeMap<u32, i32> {
        BTreeMap::from([(AUTO_EXPOSURE, 1), (EXPOSURE, 30), (BRIGHTNESS, 75)])
    }

    #[test]
    fn reversible_mode_adjustment_requires_a_readable_writable_dependent() {
        let mut driver = BatchCamera::new();
        driver.values.insert(AUTO_EXPOSURE, 1);
        driver.unreadable = Some(EXPOSURE);
        let result = adjust(&mut driver, AUTO_EXPOSURE, 3);
        assert!(
            matches!(result, Adjustment::Rejected { message } if message.contains("can be restored"))
        );
        assert!(driver.changes.is_empty());
        assert!(matches!(
            adjust(&mut driver, BRIGHTNESS, 75),
            Adjustment::Verified { .. }
        ));
        driver.values.insert(AUTO_EXPOSURE, 3);
        assert!(matches!(
            adjust(&mut driver, AUTO_EXPOSURE, 1),
            Adjustment::Verified { .. }
        ));
        assert_eq!(driver.changes, [BRIGHTNESS, AUTO_EXPOSURE]);
    }

    #[test]
    fn foreground_modes_recheck_manual_values_immediately_before_the_write() {
        for (manual, unreadable, recorded, can_apply) in [
            (21, None, Some(20), false),
            (20, Some(EXPOSURE), Some(20), false),
            (20, None, None, false),
            (20, None, Some(20), true),
        ] {
            let mut driver = BatchCamera::new();
            driver.values.insert(AUTO_EXPOSURE, 1);
            driver.values.insert(EXPOSURE, manual);
            driver.unreadable = unreadable;
            let mut expected = vec![(AUTO_EXPOSURE, 1), (BRIGHTNESS, 10)];
            expected.extend(recorded.map(|value| (EXPOSURE, value)));
            let guard = ApplyGuard {
                connection: "connection-1".into(),
                expected: Some(expected),
                require_mode_baseline: true,
            };
            let batch = apply_controls(
                &mut driver,
                "synthetic-camera",
                &[(AUTO_EXPOSURE, 3), (BRIGHTNESS, 75)].into(),
                Some(&guard),
            )
            .unwrap();
            if can_apply {
                assert_eq!(batch.written, [AUTO_EXPOSURE, BRIGHTNESS]);
                assert_eq!(driver.values[&AUTO_EXPOSURE], 3);
                assert!(batch.report.errors.is_empty());
            } else {
                assert_eq!(batch.written, [BRIGHTNESS]);
                assert_eq!(driver.values[&AUTO_EXPOSURE], 1);
                assert!(batch.report.errors[0].contains("manual camera value"));
            }
        }
    }

    #[test]
    fn restoring_the_original_automatic_mode_needs_no_former_manual_baseline() {
        let mut driver = BatchCamera::new();
        driver.values.insert(AUTO_EXPOSURE, 1);
        let guard = ApplyGuard {
            connection: "connection-1".into(),
            expected: Some(vec![(AUTO_EXPOSURE, 1)]),
            require_mode_baseline: false,
        };
        let batch = apply_controls(
            &mut driver,
            "synthetic-camera",
            &[(AUTO_EXPOSURE, 3)].into(),
            Some(&guard),
        )
        .unwrap();
        assert_eq!(batch.written, [AUTO_EXPOSURE]);
        assert!(batch.report.errors.is_empty());
    }

    #[test]
    fn saved_modes_enable_controls_only_on_the_reviewed_connection() {
        for connection in ["connection-1", "previous-connection"] {
            let mut driver = BatchCamera::new();
            let guard = ApplyGuard {
                connection: connection.into(),
                expected: None,
                require_mode_baseline: false,
            };
            let outcome = apply_saved_to(&mut driver, "synthetic-camera", &saved(), Some(&guard));
            if connection == "connection-1" {
                let ApplyOutcome::Verified { report, .. } = outcome else {
                    panic!("expected verified camera writes");
                };
                assert_eq!(driver.changes, [AUTO_EXPOSURE, BRIGHTNESS, EXPOSURE]);
                assert_eq!(driver.values, saved());
                assert_eq!(report.applied.len(), 3);
                assert!(report.errors.is_empty());
            } else {
                let ApplyOutcome::Rejected { message } = outcome else {
                    panic!("expected stale connection rejection");
                };
                assert!(message.contains("Camera connection changed"));
                assert!(driver.changes.is_empty());
            }
        }
    }

    #[test]
    fn restoring_a_mode_rechecks_its_recorded_manual_value_before_writing() {
        let desired = [(AUTO_EXPOSURE, 3), (BRIGHTNESS, 75)].into();
        for (manual, recorded, can_restore_mode) in [
            (21, Some(20), false),
            (20, Some(20), true),
            (20, None, true),
        ] {
            let mut driver = BatchCamera::new();
            driver.values.insert(AUTO_EXPOSURE, 1);
            driver.values.insert(EXPOSURE, manual);
            let mut expected = vec![(AUTO_EXPOSURE, 1), (BRIGHTNESS, 10)];
            expected.extend(recorded.map(|value| (EXPOSURE, value)));
            let guard = ApplyGuard {
                connection: "connection-1".into(),
                expected: Some(expected),
                require_mode_baseline: false,
            };
            // Exercise the per-control checks after the full batch preflight.
            let batch = apply_controls(&mut driver, "camera", &desired, Some(&guard)).unwrap();
            if can_restore_mode {
                assert_eq!(batch.written, [AUTO_EXPOSURE, BRIGHTNESS]);
                assert!(batch.report.errors.is_empty());
            } else {
                assert_eq!(batch.written, [BRIGHTNESS]);
                assert_eq!(driver.values[&AUTO_EXPOSURE], 1);
                assert_eq!(driver.values[&EXPOSURE], manual);
                assert!(batch.report.errors[0].contains("manual camera value"));
            }
        }
    }

    #[test]
    fn foreground_helper_continues_independent_writes_when_the_mode_baseline_drifts() {
        for (manual, unreadable) in [(21, None), (20, Some(EXPOSURE))] {
            let mut driver = BatchCamera::new();
            driver.values.insert(AUTO_EXPOSURE, 1);
            driver.values.insert(EXPOSURE, manual);
            driver.unreadable = unreadable;
            let mut guard = ApplyGuard {
                connection: "connection-1".into(),
                expected: Some(vec![(AUTO_EXPOSURE, 1), (EXPOSURE, 20), (BRIGHTNESS, 10)]),
                require_mode_baseline: false,
            };
            let desired = [(AUTO_EXPOSURE, 3), (EXPOSURE, 30), (BRIGHTNESS, 75)].into();
            let restore = apply_saved_to(&mut driver, "synthetic-camera", &desired, Some(&guard));
            assert!(matches!(restore, ApplyOutcome::Rejected { .. }));
            assert!(driver.changes.is_empty());

            guard.require_mode_baseline = true;
            let apply = apply_saved_to(&mut driver, "synthetic-camera", &desired, Some(&guard));
            let ApplyOutcome::Verified {
                report, written, ..
            } = apply
            else {
                panic!("foreground mode rejection must continue independent writes: {apply:?}");
            };
            assert_eq!(written, [BRIGHTNESS]);
            assert_eq!(driver.values[&AUTO_EXPOSURE], 1);
            assert_eq!(driver.values[&EXPOSURE], manual);
            assert!(
                report
                    .errors
                    .iter()
                    .any(|issue| issue.contains("manual camera value"))
            );
        }
    }

    #[test]
    fn foreground_helper_skips_a_newly_writable_manual_control_when_mode_application_fails() {
        let mut driver = BatchCamera::new();
        driver.manual_became_writable = true;
        let guard = ApplyGuard {
            connection: "connection-1".into(),
            expected: Some(vec![(AUTO_EXPOSURE, 3), (BRIGHTNESS, 10)]),
            require_mode_baseline: true,
        };
        let apply = apply_saved_to(&mut driver, "synthetic-camera", &saved(), Some(&guard));
        let ApplyOutcome::Verified {
            report, written, ..
        } = apply
        else {
            panic!("foreground mode rejection must continue independent writes: {apply:?}");
        };
        assert_eq!(written, [BRIGHTNESS]);
        assert_eq!(driver.values[&AUTO_EXPOSURE], 3);
        assert_eq!(driver.values[&EXPOSURE], 20);
        assert!(
            report
                .errors
                .iter()
                .any(|issue| issue.contains("manual camera value"))
        );
    }

    #[test]
    fn foreground_helper_requires_a_readable_mode_when_the_camera_exposes_it() {
        let desired = [(EXPOSURE, 30), (BRIGHTNESS, 75)].into();
        for (mode_exposed, mode_unreadable, mode_observed) in [
            (true, true, false),
            (true, false, false),
            (true, true, true),
            (false, false, false),
        ] {
            let mut guard = ApplyGuard {
                connection: "connection-1".into(),
                expected: Some(vec![(EXPOSURE, 20), (BRIGHTNESS, 10)]),
                require_mode_baseline: true,
            };
            if mode_observed {
                guard.expected.as_mut().unwrap().push((AUTO_EXPOSURE, 1));
            }
            let mut driver = BatchCamera::new();
            if mode_exposed {
                driver.values.insert(AUTO_EXPOSURE, 1);
                driver.unreadable = mode_unreadable.then_some(AUTO_EXPOSURE);
            } else {
                driver.values.remove(&AUTO_EXPOSURE);
            }
            let apply = apply_saved_to(&mut driver, "synthetic-camera", &desired, Some(&guard));
            let ApplyOutcome::Verified {
                report, written, ..
            } = apply
            else {
                panic!("an unreadable mode must preserve unrelated settings: {apply:?}");
            };
            if mode_exposed {
                assert_eq!(written, [BRIGHTNESS]);
                assert_eq!(driver.values[&EXPOSURE], 20);
                assert!(
                    report
                        .errors
                        .iter()
                        .any(|issue| issue.contains("camera mode"))
                );
            } else {
                assert_eq!(written, [BRIGHTNESS, EXPOSURE]);
                assert_eq!(driver.values[&EXPOSURE], 30);
                assert!(report.errors.is_empty());
            }
        }
    }

    #[test]
    fn guarded_exposure_write_respects_the_observed_mode() {
        let guard = ApplyGuard {
            connection: "connection-1".into(),
            expected: Some(vec![(AUTO_EXPOSURE, 2), (EXPOSURE, 20), (BRIGHTNESS, 10)]),
            require_mode_baseline: true,
        };
        for (live_mode, expected_writes) in [(1, vec![BRIGHTNESS]), (2, vec![BRIGHTNESS, EXPOSURE])]
        {
            let mut driver = BatchCamera::new();
            driver.values.insert(AUTO_EXPOSURE, live_mode);
            let batch = apply_controls(
                &mut driver,
                "synthetic-camera",
                &[(EXPOSURE, 30), (BRIGHTNESS, 75)].into(),
                Some(&guard),
            )
            .unwrap();
            assert_eq!(batch.written, expected_writes);
            assert_eq!(driver.values[&AUTO_EXPOSURE], live_mode);
            if live_mode == 1 {
                assert_eq!(driver.values[&EXPOSURE], 20);
                assert!(batch.report.errors[0].contains("camera mode"));
            } else {
                assert_eq!(driver.values[&EXPOSURE], 30);
                assert!(batch.report.errors.is_empty());
            }
        }
    }

    #[test]
    fn guarded_exposure_write_rechecks_a_mode_after_its_own_write() {
        let guard = ApplyGuard {
            connection: "connection-1".into(),
            expected: Some(vec![(AUTO_EXPOSURE, 3), (BRIGHTNESS, 10)]),
            require_mode_baseline: true,
        };
        for mode_after_readback in [Some(2), None] {
            let mut driver = BatchCamera::new();
            driver.mode_after_readback = mode_after_readback;
            let batch =
                apply_controls(&mut driver, "synthetic-camera", &saved(), Some(&guard)).unwrap();
            assert_eq!(
                driver.values[&AUTO_EXPOSURE],
                mode_after_readback.unwrap_or(1)
            );
            if mode_after_readback.is_some() {
                assert_eq!(batch.written, [AUTO_EXPOSURE, BRIGHTNESS]);
                assert_eq!(driver.values[&EXPOSURE], 20);
                assert!(
                    batch
                        .report
                        .errors
                        .iter()
                        .any(|issue| issue.contains("camera mode"))
                );
            } else {
                assert_eq!(batch.written, [AUTO_EXPOSURE, BRIGHTNESS, EXPOSURE]);
                assert_eq!(driver.values[&EXPOSURE], 30);
                assert!(batch.report.errors.is_empty());
            }
        }
    }

    #[test]
    fn replacement_stops_the_remaining_writes() {
        let mut driver = BatchCamera::new();
        driver.replace_at = 3;
        let error = apply_controls(&mut driver, "synthetic-camera", &saved(), None).unwrap_err();
        assert_eq!(driver.changes, [AUTO_EXPOSURE]);
        assert!(error.to_string().contains("Camera connection changed"));
    }

    #[test]
    fn later_control_side_effect_invalidates_an_earlier_result() {
        let mut driver = BatchCamera::new();
        driver.drift = true;
        let report = apply_controls(&mut driver, "synthetic-camera", &saved(), None)
            .unwrap()
            .report;
        assert_eq!(driver.values[&BRIGHTNESS], 45);
        assert_eq!(report.applied.len(), 2);
        assert_eq!(report.errors.len(), 1);
        assert!(report.errors[0].contains("00980900"));
    }

    #[test]
    fn successful_write_is_retained_when_the_immediate_read_times_out() {
        let mut driver = BatchCamera::new();
        driver.immediate_failure = Some(BRIGHTNESS);
        let guard = ApplyGuard {
            connection: "connection-1".into(),
            expected: Some(vec![(BRIGHTNESS, 10)]),
            require_mode_baseline: true,
        };
        let batch = apply_controls(
            &mut driver,
            "synthetic-camera",
            &[(BRIGHTNESS, 75)].into(),
            Some(&guard),
        )
        .unwrap();
        assert_eq!(batch.written, [BRIGHTNESS]);
        assert_eq!(
            batch
                .controls
                .iter()
                .find(|c| c.id == BRIGHTNESS)
                .unwrap()
                .current,
            Some(75)
        );
        assert!(batch.report.applied.is_empty());
        assert_eq!(batch.report.errors.len(), 1);
    }
}
