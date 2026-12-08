//! Hardware replies must belong to the explicit operation before updating UI proof.
use crate::protocol::{Request, Response};
use std::collections::BTreeSet;

pub(super) fn read_target(request: Option<&Request>) -> Option<&str> {
    match request {
        Some(
            Request::CameraControls { device_id }
            | Request::ProbeDevice { device_id }
            | Request::SetHostControl { device_id, .. },
        ) => Some(device_id),
        _ => None,
    }
}

pub(super) fn validate_device_response(
    request: Option<&Request>,
    response: &Response,
) -> Result<(), &'static str> {
    let endpoints_match = |target: &str, entries: &[crate::devices::registry::ProbedDevice]| {
        let mut ids = BTreeSet::new();
        entries.iter().all(|entry| {
            ids.insert(&entry.device.id)
                && (entry.device.id == target
                    || entry
                        .device
                        .hidpp
                        .as_ref()
                        .and_then(|a| a.parent_id.as_deref())
                        == Some(target))
        })
    };
    let valid = match (request, response) {
        (
            Some(Request::CameraControls { device_id }),
            Response::CameraControls {
                device_id: returned,
                ..
            },
        ) => device_id == returned,
        (
            Some(Request::ProbeDevice { device_id }),
            Response::HeadsetState {
                device_id: returned,
                ..
            },
        ) => device_id == returned,
        (
            Some(Request::ProbeDevice { device_id } | Request::SetHostControl { device_id, .. }),
            Response::HidppStates(entries),
        ) => endpoints_match(device_id, entries),
        (Some(Request::ApplyDevice { device_id, .. }), Response::Applied(report)) => {
            device_id == &report.device_id
        }
        (
            Some(
                Request::CameraControls { .. }
                | Request::ProbeDevice { .. }
                | Request::SetHostControl { .. }
                | Request::ApplyDevice { .. },
            ),
            _,
        ) => false,
        (
            _,
            Response::CameraControls { .. }
            | Response::HeadsetState { .. }
            | Response::HidppStates(_)
            | Response::Applied(_),
        ) => false,
        _ => true,
    };
    if valid {
        Ok(())
    } else {
        Err(
            "The device response did not match the requested operation. Read the device again and retry.",
        )
    }
}
