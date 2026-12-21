//! Hardware replies must belong to the explicit operation before updating UI proof.
use crate::protocol::{Request, Response, Snapshot};
use std::collections::BTreeSet;

pub(super) fn read_target(request: Option<&Request>) -> Option<&str> {
    match request {
        Some(Request::SetCameraControl(command)) => Some(&command.device_id),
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
        let announced = entries.iter().find(|entry| {
            entry.device.id == parent
                && entry.state.kind.as_deref() == Some("RECEIVER")
                && entry.state.pairing.is_some()
        });
        let mut ids = BTreeSet::new();
        let mut slots = BTreeSet::new();
        entries.iter().all(|entry| {
            let Some(returned) = &entry.device.hidpp else {
                return false;
            };
            let canonical = if returned.parent_id.is_none() && returned.index == 255 {
                entry.device.id == parent
            } else {
                let extended = (7..=0xfe).contains(&returned.index)
                    && !address.bluetooth
                    && returned.identity.is_some()
                    && (address.parent_id.is_some()
                        || announced.is_some_and(|root| {
                            root.state
                                .pairing_inventory
                                .as_ref()
                                .is_some_and(|inventory| {
                                    inventory.iter().any(|slot| slot.slot == returned.index)
                                })
                        }));
                ((1..=6).contains(&returned.index) || extended)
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
    let original = request;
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
        (Some(Request::SetCameraControl(command)), Response::CameraControl(reply)) => {
            known(&command.device_id).is_some_and(|d| d.kind == "CAMERA")
                && reply.validate_for(command).is_ok()
        }
        (
            Some(Request::CameraControls { device_id }),
            Response::CameraControls {
                device_id: returned,
                connection,
                controls,
            },
        ) => {
            device_id == returned
                && !connection.is_empty()
                && connection.len() <= 1024
                && crate::camera::control_helper::valid_metadata(controls)
                && known(device_id).is_some_and(|d| d.kind == "CAMERA")
        }
        (
            Some(Request::CameraPreviewResolutions { device_id }),
            Response::CameraPreviewResolutions {
                device_id: returned,
                connection,
                resolutions,
            },
        ) => {
            device_id == returned
                && !connection.is_empty()
                && connection.len() <= 1024
                && known(device_id).is_some_and(|d| d.kind == "CAMERA")
                && resolutions.len() <= crate::camera::native::MAX_PREVIEW_RESOLUTIONS
                && resolutions
                    .iter()
                    .all(|resolution| resolution.validate().is_ok())
                && resolutions.windows(2).all(|pair| pair[0] < pair[1])
        }
        (
            Some(Request::ProbeDevice { device_id }),
            Response::HeadsetState {
                device_id: returned,
                ..
            },
        ) => {
            device_id == returned
                && known(device_id)
                    .is_some_and(|d| d.usb_id == "046d:0af7" || d.supports_centurion_read())
        }
        (Some(Request::ProbeDevice { device_id }), Response::HidppStates(entries)) => {
            endpoints_match(device_id, entries)
        }
        (
            Some(Request::ProbeDevice { device_id }),
            Response::AutomaticHidppReadPaused {
                device_id: returned,
            },
        ) => {
            matches!(original, Some(Request::AutomaticReadDevice { .. }))
                && device_id == returned
                && known(device_id).is_some_and(|device| {
                    device.hidpp.as_ref().is_some_and(|address| {
                        address.parent_id.is_some() && address.identity.is_some()
                    })
                })
        }
        (
            Some(Request::SetHostControl { device_id, .. }),
            Response::HidppStates(entries) | Response::LightingControlAcknowledged(entries),
        ) => {
            matches!(entries.as_slice(), [entry] if &entry.device.id == device_id)
                && endpoints_match(device_id, entries)
        }
        (
            Some(
                Request::ApplyDevice {
                    device_id,
                    profile_id,
                    expected_revision,
                    ..
                }
                | Request::ApplyButtonMappings {
                    device_id,
                    profile_id,
                    expected_revision,
                },
            ),
            Response::Applied(applied),
        ) => {
            device_id == &applied.report.device_id
                && profile_id == &applied.profile_id
                && expected_revision == &applied.revision
        }
        (
            Some(
                Request::CameraControls { .. }
                | Request::CameraPreviewResolutions { .. }
                | Request::ProbeDevice { .. }
                | Request::SetHostControl { .. }
                | Request::ApplyDevice { .. }
                | Request::ApplyButtonMappings { .. }
                | Request::SetCameraControl(_),
            ),
            _,
        ) => false,
        (
            _,
            Response::CameraControls { .. }
            | Response::CameraPreviewResolutions { .. }
            | Response::HeadsetState { .. }
            | Response::HidppStates(_)
            | Response::AutomaticHidppReadPaused { .. }
            | Response::LightingControlAcknowledged(_)
            | Response::Applied(_)
            | Response::CameraControl(_),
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

#[cfg(test)]
mod camera_tests {
    use super::*;
    use crate::{
        camera::{
            CameraControl,
            control::Adjustment,
            control_helper::{ControlCommand, ControlReply},
        },
        devices::Device,
    };
    use uuid::Uuid;
    fn setup() -> (Snapshot, ControlCommand, ControlReply) {
        let snapshot = Snapshot {
            devices: vec![Device {
                id: "camera".into(),
                model_id: "synthetic".into(),
                name: "Generated camera".into(),
                kind: "CAMERA".into(),
                usb_id: "046d:086b".into(),
                hid_path: None,
                capabilities: vec![],
                status: "Synthetic".into(),
                battery: None,
                hidpp: None,
            }],
            ..Default::default()
        };
        let command = ControlCommand {
            connection: "fixture-connection-1".into(),
            device_id: "camera".into(),
            intent: Uuid::from_u128(42),
            id: 123,
            value: 30,
            expected_current: 10,
        };
        let reply = ControlReply {
            command: command.clone(),
            outcome: Adjustment::Verified {
                previous: 10,
                before: vec![CameraControl {
                    id: 123,
                    name: "Brightness".into(),
                    kind: 1,
                    minimum: 0,
                    maximum: 100,
                    step: 5,
                    default: 10,
                    current: Some(10),
                    flags: 0,
                    menu: Default::default(),
                }],
                controls: vec![CameraControl {
                    id: 123,
                    name: "Brightness".into(),
                    kind: 1,
                    minimum: 0,
                    maximum: 100,
                    step: 5,
                    default: 10,
                    current: Some(30),
                    flags: 0,
                    menu: Default::default(),
                }],
            },
        };
        (snapshot, command, reply)
    }
    #[test]
    fn camera_adjustment_requires_exact_intent_and_baseline() {
        let (snapshot, command, reply) = setup();
        let request = Request::SetCameraControl(command);
        assert_eq!(read_target(Some(&request)), Some("camera"));
        assert!(
            validate_device_response(
                Some(&request),
                &Response::CameraControl(reply.clone()),
                &snapshot
            )
            .is_ok()
        );
        for field in ["intent", "baseline", "value", "control"] {
            let mut wrong = reply.clone();
            match field {
                "intent" => wrong.command.intent = Uuid::from_u128(43),
                "baseline" => wrong.command.expected_current = 20,
                "value" => wrong.command.value = 35,
                _ => wrong.command.id = 124,
            }
            assert!(
                validate_device_response(
                    Some(&request),
                    &Response::CameraControl(wrong),
                    &snapshot
                )
                .is_err(),
                "{field}"
            );
        }
    }
    #[test]
    fn camera_adjustment_rejects_unsolicited_and_wrong_response_kind() {
        let (snapshot, command, reply) = setup();
        let request = Request::SetCameraControl(command);
        assert!(
            validate_device_response(None, &Response::CameraControl(reply), &snapshot).is_err()
        );
        assert!(
            validate_device_response(Some(&request), &Response::Message("ok".into()), &snapshot)
                .is_err()
        );
    }
    #[test]
    fn camera_adjustment_requires_connected_unique_camera() {
        let (mut snapshot, command, reply) = setup();
        let request = Request::SetCameraControl(command);
        let response = Response::CameraControl(reply);
        snapshot.devices[0].kind = "HEADSET".into();
        assert!(validate_device_response(Some(&request), &response, &snapshot).is_err());
        snapshot.devices[0].kind = "CAMERA".into();
        snapshot.devices.push(snapshot.devices[0].clone());
        assert!(validate_device_response(Some(&request), &response, &snapshot).is_err());
        snapshot.devices.clear();
        assert!(validate_device_response(Some(&request), &response, &snapshot).is_err());
    }
    #[test]
    fn camera_adjustment_requires_matching_verified_metadata() {
        let (snapshot, command, mut reply) = setup();
        let request = Request::SetCameraControl(command);
        if let Adjustment::Verified { controls, .. } = &mut reply.outcome {
            controls[0].current = Some(35);
        }
        assert!(
            validate_device_response(Some(&request), &Response::CameraControl(reply), &snapshot)
                .is_err()
        );
    }
}
