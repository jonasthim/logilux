//! A single hardware adjustment distinguishes rejection from an uncertain write.
use super::{CameraControl, Control, SET_CONTROL, controls_on_file, ioctl, open_capture};
use crate::devices::Device;
use crate::error::Result;
use serde::{Deserialize, Serialize};
use std::fs::File;

pub trait ControlIo {
    fn controls(&mut self) -> Result<Vec<CameraControl>>;
    fn set(&mut self, id: u32, value: i32) -> Result<()>;
    fn current(&mut self, id: u32) -> Result<i32>;
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum Adjustment {
    Verified {
        previous: i32,
        controls: Vec<CameraControl>,
    },
    Rejected {
        message: String,
    },
    Uncertain {
        message: String,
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
        return Adjustment::Verified { previous, controls };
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
    if let Err(error) = io.set(id, value) {
        return Adjustment::Uncertain {
            message: error.to_string(),
        };
    }
    match io.current(id) {
        Ok(current) if current == value => {}
        Ok(_) => {
            return Adjustment::Uncertain {
                message: "Camera readback did not match the requested value".into(),
            };
        }
        Err(error) => {
            return Adjustment::Uncertain {
                message: error.to_string(),
            };
        }
    }
    let controls = match io.controls() {
        Ok(controls) => controls,
        Err(error) => {
            return Adjustment::Uncertain {
                message: error.to_string(),
            };
        }
    };
    if !controls
        .iter()
        .any(|c| c.id == id && c.current == Some(value))
    {
        return Adjustment::Uncertain {
            message: "Camera control changed or became unreadable after adjustment".into(),
        };
    }
    Adjustment::Verified { previous, controls }
}

pub fn adjust_if_current(
    io: &mut impl ControlIo,
    id: u32,
    value: i32,
    expected: i32,
) -> Adjustment {
    adjust_checked(io, id, value, Some(expected))
}

/// Driver operations may block. The application must call this in its owned,
/// deadline-bounded control child, never directly from the desktop thread.
pub fn adjust_device(device: &Device, id: u32, value: i32, expected: i32) -> Adjustment {
    match open_capture(device) {
        Ok(file) => adjust_if_current(&mut NativeControlIo(file), id, value, expected),
        Err(error) => Adjustment::Rejected {
            message: error.to_string(),
        },
    }
}

// Every operation uses the same validated file object. No control operation
// resolves or reopens its former path after the camera identity was checked.
struct NativeControlIo(File);
impl ControlIo for NativeControlIo {
    fn controls(&mut self) -> Result<Vec<CameraControl>> {
        controls_on_file(&self.0)
    }
    fn set(&mut self, id: u32, value: i32) -> Result<()> {
        ioctl(&self.0, SET_CONTROL, &mut Control { id, value })?;
        Ok(())
    }
    fn current(&mut self, id: u32) -> Result<i32> {
        super::current(&self.0, id)
    }
}
