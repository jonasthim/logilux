//! Hardware replies must belong to the explicit operation before updating UI proof.
use crate::protocol::{Request, Response, Snapshot};
use std::collections::BTreeSet;

pub(super) fn read_target(request: Option<&Request>) -> Option<&str> {
    match request {
        Some(
            Request::CameraControls { device_id }
            | Request::AutomaticReadDevice { device_id, .. }
            | Request::ProbeDevice { device_id }
            | Request::SetHostControl { device_id, .. },
        ) => Some(device_id),
        _ => None,
    }
}

pub(super) fn validate_device_response(
    request: Option<&Request>,
    response: &Response,
    snapshot: &Snapshot,
) -> Result<(), &'static str> {
    let known = |target: &str| {
        let mut matches = snapshot.devices.iter().filter(|d| d.id == target);
        let first = matches.next()?;
        if matches.next().is_some() {
            None
        } else {
            Some(first)
        }
    };
    let endpoints_match = |target: &str, entries: &[crate::devices::registry::ProbedDevice]| {
        let Some(source) = known(target) else {
            return false;
        };
        if source.usb_id == "046d:0af7" {
            return false;
        }
        let Some(address) = &source.hidpp else {
            return false;
        };
        let parent = address.parent_id.as_deref().unwrap_or(&source.id);
        let mut ids = BTreeSet::new();
        let mut slots = BTreeSet::new();
        entries.iter().all(|entry| {
            let Some(returned) = &entry.device.hidpp else {
                return false;
            };
            let canonical = if returned.parent_id.is_none() && returned.index == 255 {
                entry.device.id == parent
            } else {
                (1..=6).contains(&returned.index)
                    && returned.parent_id.as_deref() == Some(parent)
                    && entry.device.id
                        == format!(
                            "{parent}:hidpp:{}:{}",
                            returned.index,
                            entry.state.identity.as_deref().unwrap_or("unidentified")
                        )
            };
            canonical
                && returned.identity == entry.state.identity
                && returned.bluetooth == address.bluetooth
                && returned.reports == address.reports
                && entry.device.usb_id == source.usb_id
                && entry.device.hid_path == source.hid_path
                && (address.parent_id.is_none()
                    || (entry.device.id == target
                        && returned.index == address.index
                        && returned.parent_id == address.parent_id))
                && ids.insert(&entry.device.id)
                && slots.insert(returned.index)
        })
    };
    let automatic = if let Some(Request::AutomaticReadDevice { device_id, .. }) = request {
        match known(device_id) {
            Some(device) if device.kind == "CAMERA" => Some(Request::CameraControls {
                device_id: device_id.clone(),
            }),
            Some(_) => Some(Request::ProbeDevice {
                device_id: device_id.clone(),
            }),
            None => return Err("Automatic read target is no longer connected"),
        }
    } else {
        None
    };
    let request = automatic.as_ref().or(request);
    let valid = match (request, response) {
        (
            Some(Request::CameraControls { device_id }),
            Response::CameraControls {
                device_id: returned,
                ..
            },
        ) => device_id == returned && known(device_id).is_some_and(|d| d.kind == "CAMERA"),
        (
            Some(Request::ProbeDevice { device_id }),
            Response::HeadsetState {
                device_id: returned,
                ..
            },
        ) => device_id == returned && known(device_id).is_some_and(|d| d.usb_id == "046d:0af7"),
        (
            Some(Request::ProbeDevice { device_id } | Request::SetHostControl { device_id, .. }),
            Response::HidppStates(entries),
        ) => endpoints_match(device_id, entries),
        (
            Some(Request::ApplyDevice {
                device_id,
                profile_id,
                expected_revision,
            }),
            Response::Applied(applied),
        ) => {
            device_id == &applied.report.device_id
                && profile_id == &applied.profile_id
                && expected_revision == &applied.revision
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
