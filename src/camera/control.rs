//! A single hardware adjustment distinguishes rejection from an uncertain write.
use super::{CameraControl, Control, SET_CONTROL, controls_on_file, ioctl};
use crate::devices::Device;
use crate::error::Result;
use serde::{Deserialize, Serialize};
use std::fs::File;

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
