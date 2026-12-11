//! A single hardware adjustment distinguishes rejection from an uncertain write.
use super::control_helper::ApplyOutcome;
use super::{CameraControl, Control, SET_CONTROL, controls_on_file, ioctl};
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
    match super::open_capture_node(device) {
        Ok((path, file)) => adjust_bound(
            &mut NativeControlIo { file, path },
            connection,
            id,
            value,
            expected,
        ),
        Err(error) => Adjustment::Rejected {
            message: error.to_string(),
        },
    }
}

pub(super) fn apply_saved(device: &Device, desired: &BTreeMap<u32, i32>) -> ApplyOutcome {
    let (path, file) = match super::open_capture_node(device) {
        Ok(source) => source,
        Err(error) => {
            return ApplyOutcome::Rejected {
                message: error.to_string(),
            };
        }
    };
    let mut io = NativeControlIo { file, path };
    match apply_controls(&mut io, &device.id, desired) {
        Ok(report) => ApplyOutcome::Verified { report },
        Err(error) => ApplyOutcome::Uncertain {
            message: error.to_string(),
        },
    }
}

const MODE_CONTROLS: [u32; 3] = [0x0098090c, 0x009a0901, 0x009a090c];

fn apply_controls(
    io: &mut impl ControlIo,
    device_id: &str,
    desired: &BTreeMap<u32, i32>,
) -> Result<ApplyReport> {
    let mut report = ApplyReport {
        device_id: device_id.into(),
        ..Default::default()
    };
    if desired.is_empty() {
        report
            .unavailable
            .push("No camera controls have been changed in this profile.".into());
        return Ok(report);
    }

    let connection = io.connection()?;
    let mut requests: Vec<_> = desired.iter().collect();
    requests.sort_by_key(|(id, _)| (!MODE_CONTROLS.contains(id), **id));
    let changed =
        || Error::Unavailable("Camera connection changed while applying saved settings".into());
    let mut verify = Vec::new();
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
        let matching = control.current == Some(value);
        if !matching {
            let result = control
                .validate_value(value)
                .and_then(|_| io.set(id, value))
                .and_then(|_| io.current(id));
            match result {
                Ok(current) if current == value => {}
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
    Ok(report)
}

// Every operation uses the same validated file object. No control operation
// resolves or reopens its former path after the camera identity was checked.
struct NativeControlIo {
    file: File,
    path: std::path::PathBuf,
}
impl ControlIo for NativeControlIo {
    fn connection(&mut self) -> Result<String> {
        super::connection_in(&self.file, &self.path, std::path::Path::new("/sys"))
    }
    fn controls(&mut self) -> Result<Vec<CameraControl>> {
        controls_on_file(&self.file)
    }
    fn set(&mut self, id: u32, value: i32) -> Result<()> {
        ioctl(&self.file, SET_CONTROL, &mut Control { id, value })?;
        Ok(())
    }
    fn current(&mut self, id: u32) -> Result<i32> {
        super::current(&self.file, id)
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
    }

    impl BatchCamera {
        fn new() -> Self {
            Self {
                values: BTreeMap::from([(AUTO_EXPOSURE, 3), (EXPOSURE, 20), (BRIGHTNESS, 10)]),
                changes: Vec::new(),
                connection_checks: 0,
                replace_at: 0,
                drift: false,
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
                    current: Some(value),
                    flags: if id == EXPOSURE && self.values[&AUTO_EXPOSURE] != 1 {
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
            Ok(())
        }

        fn current(&mut self, id: u32) -> Result<i32> {
            Ok(self.values[&id])
        }
    }

    fn saved() -> BTreeMap<u32, i32> {
        BTreeMap::from([(AUTO_EXPOSURE, 1), (EXPOSURE, 30), (BRIGHTNESS, 75)])
    }

    #[test]
    fn saved_modes_enable_controls_before_values_are_applied() {
        let mut driver = BatchCamera::new();
        let report = apply_controls(&mut driver, "synthetic-camera", &saved()).unwrap();
        assert_eq!(driver.changes, [AUTO_EXPOSURE, BRIGHTNESS, EXPOSURE]);
        assert_eq!(driver.values, saved());
        assert_eq!(report.applied.len(), 3);
        assert!(report.errors.is_empty());
    }

    #[test]
    fn replacement_stops_the_remaining_writes() {
        let mut driver = BatchCamera::new();
        driver.replace_at = 3;
        let error = apply_controls(&mut driver, "synthetic-camera", &saved()).unwrap_err();
        assert_eq!(driver.changes, [AUTO_EXPOSURE]);
        assert!(error.to_string().contains("Camera connection changed"));
    }

    #[test]
    fn later_control_side_effect_invalidates_an_earlier_result() {
        let mut driver = BatchCamera::new();
        driver.drift = true;
        let report = apply_controls(&mut driver, "synthetic-camera", &saved()).unwrap();
        assert_eq!(driver.values[&BRIGHTNESS], 45);
        assert_eq!(report.applied.len(), 2);
        assert_eq!(report.errors.len(), 1);
        assert!(report.errors[0].contains("00980900"));
    }
}
