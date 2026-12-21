use logilux::devices::{
    Device,
    hidpp_controls::HidppState,
    registry::{DeviceRegistry, ProbedDevice, endpoint_device},
};
fn parent() -> Device {
    serde_json::from_value(serde_json::json!({"id":"046d:c547:usb-port7","model_id":"receiver","name":"Receiver","kind":"UNKNOWN","usb_id":"046d:c547","hid_path":"/dev/hidraw7","capabilities":[],"status":"Detected","battery":null,"hidpp":{"index":255,"reports":{"short":true,"long":true,"very_long":false},"parent_id":null,"identity":null}})).unwrap()
}
fn state(id: &str) -> HidppState {
    HidppState {
        identity: Some(id.into()),
        name: Some("Gaming Mouse".into()),
        ..Default::default()
    }
}
#[test]
fn paired_devices_have_distinct_profiles_and_resolve_only_with_connected_parent() {
    let parent = parent();
    let a = endpoint_device(&parent, 1, &state("unit-a"));
    let b = endpoint_device(&parent, 2, &state("unit-b"));
    assert_ne!(a.id, b.id);
    assert_ne!(a.id, parent.id);
    assert_eq!(a.hidpp.as_ref().unwrap().index, 1);
    let mut registry = DeviceRegistry::default();
    registry.replace(
        &parent,
        vec![
            ProbedDevice {
                device: a.clone(),
                state: state("unit-a"),
            },
            ProbedDevice {
                device: b.clone(),
                state: state("unit-b"),
            },
        ],
    );
    let list = registry.devices(std::slice::from_ref(&parent));
    assert_eq!(list.len(), 3);
    assert!(list.iter().any(|d| d.id == parent.id));
    assert_eq!(
        registry
            .resolve(std::slice::from_ref(&parent), &b.id)
            .unwrap()
            .hidpp
            .unwrap()
            .index,
        2
    );
    assert!(registry.resolve(&[], &a.id).is_err());
    assert!(
        registry
            .devices(std::slice::from_ref(&parent))
            .iter()
            .all(|d| d.id != a.id)
    );
}
#[test]
fn re_pairing_a_slot_replaces_old_identity_instead_of_reusing_saved_profile() {
    let p = parent();
    let old = endpoint_device(&p, 1, &state("old-unit"));
    let new = endpoint_device(&p, 1, &state("new-unit"));
    assert_ne!(old.id, new.id);
    let mut r = DeviceRegistry::default();
    r.replace(
        &p,
        vec![ProbedDevice {
            device: old.clone(),
            state: state("old-unit"),
        }],
    );
    r.replace(
        &p,
        vec![ProbedDevice {
            device: new.clone(),
            state: state("new-unit"),
        }],
    );
    assert!(r.resolve(std::slice::from_ref(&p), &old.id).is_err());
    assert!(r.resolve(&[p], &new.id).is_ok());
}
#[test]
fn different_parent_path_does_not_resurrect_stale_slot() {
    let p = parent();
    let d = endpoint_device(&p, 1, &state("a"));
    let mut r = DeviceRegistry::default();
    r.replace(
        &p,
        vec![ProbedDevice {
            device: d.clone(),
            state: state("a"),
        }],
    );
    let mut changed = p.clone();
    changed.hid_path = Some("/dev/hidraw99".into());
    assert!(r.resolve(&[changed], &d.id).is_err());
}

use logilux::{
    devices::{hidpp::Hidpp, registry::probe_with, transport::Transport},
    error::{Error, Result},
};
use std::time::Duration;

struct Endpoint {
    index: u8,
    unit: u8,
    timeout_after_identity: bool,
    late_reply: Option<std::rc::Rc<std::cell::Cell<bool>>>,
    allow_state_reads: bool,
    reply: Option<Vec<u8>>,
}
impl Transport for Endpoint {
    fn send(&mut self, data: &[u8]) -> Result<()> {
        assert_eq!(data[1], self.index);
        let mut reply = vec![0; 20];
        reply[..4].copy_from_slice(&[17, self.index, data[2], data[3]]);
        match (data[2], data[3] >> 4) {
            (0, 1) => reply[4..7].copy_from_slice(&[2, 0, data[6]]),
            (0, 0) => {
                let id = u16::from_be_bytes([data[4], data[5]]);
                assert!(
                    [
                        3, 5, 0x1004, 0x1000, 0x0104, 0x2202, 0x2201, 0x8061, 0x8060, 0x8071,
                        0x8070, 0x8100
                    ]
                    .contains(&id)
                );
                if id == 3 {
                    reply[4] = 2;
                } else {
                    assert!(
                        self.allow_state_reads,
                        "replacement unit settings were queried"
                    );
                    if self.timeout_after_identity && id == 5 {
                        self.timeout_after_identity = false;
                        self.late_reply.as_ref().unwrap().set(true);
                        return Ok(());
                    }
                }
            }
            (2, 0) => {
                reply[4..17].copy_from_slice(&[1, 0, 0, 0, self.unit, 0, 0, 0, 1, 0, 2, 0, 3])
            }
            _ => panic!("enumeration must never issue a setter"),
        }
        self.reply = Some(reply);
        Ok(())
    }
    fn receive(&mut self, _: Duration) -> Result<Vec<u8>> {
        self.reply.take().ok_or(Error::Timeout)
    }
}

#[test]
fn receiver_enumeration_checks_all_slots_without_setters_or_cross_slot_identity() {
    let mut opened = Vec::new();
    let p = parent();
    let result = probe_with(&p, |index, reports| {
        opened.push(index);
        if index == 255 || index > 2 {
            return Err(Error::Timeout);
        }
        Hidpp::connect(
            Endpoint {
                index,
                unit: index,
                timeout_after_identity: false,
                late_reply: None,
                allow_state_reads: true,
                reply: None,
            },
            index,
            reports,
        )
    })
    .unwrap();
    assert_eq!(opened, vec![255, 1, 2, 3, 4, 5, 6]);
    assert_eq!(result.len(), 2);
    assert_ne!(result[0].device.id, result[1].device.id);
    assert_eq!(result[1].device.hidpp.as_ref().unwrap().index, 2);
}

#[test]
fn paired_refresh_reports_unconfirmed_when_a_timed_out_getter_can_reply_late() {
    let receiver = parent();
    let expected = "00000001000100020003";
    let paired = endpoint_device(&receiver, 1, &state(expected));
    for (unit, timeout) in [(1, false), (1, true), (2, false)] {
        let late_reply = std::rc::Rc::new(std::cell::Cell::new(false));
        let mut opened = false;
        let result = probe_with(&paired, |index, reports| {
            assert!(!opened, "reopening could consume the delayed feature reply");
            opened = true;
            Hidpp::connect(
                Endpoint {
                    index,
                    unit,
                    timeout_after_identity: timeout,
                    late_reply: Some(late_reply.clone()),
                    allow_state_reads: unit == 1,
                    reply: None,
                },
                index,
                reports,
            )
        });
        if timeout {
            assert!(late_reply.get());
            assert!(
                result
                    .unwrap_err()
                    .to_string()
                    .contains("Could not confirm settings")
            );
        } else if unit == 2 {
            assert!(
                result
                    .unwrap_err()
                    .to_string()
                    .contains("slot/device changed")
            );
        } else {
            let entries = result.unwrap();
            assert_eq!(entries[0].device.id, paired.id);
            assert_eq!(entries[0].state.identity.as_deref(), Some(expected));
        }
    }
}

#[test]
fn completed_empty_receiver_scan_clears_last_observed_units() {
    use logilux::{
        devices::{hidpp::Hidpp, registry::probe_with, transport::Transport},
        error::{Error, Result},
    };
    use std::time::Duration;
    struct RespondingReceiver {
        reply: Option<Vec<u8>>,
    }
    impl Transport for RespondingReceiver {
        fn send(&mut self, data: &[u8]) -> Result<()> {
            let mut reply = vec![0; 20];
            reply[..4].copy_from_slice(&[17, 255, data[2], data[3]]);
            match (data[2], data[3] >> 4) {
                (0, 1) => reply[4..7].copy_from_slice(&[2, 0, data[6]]),
                (0, 0) => {
                    if u16::from_be_bytes([data[4], data[5]]) == 5 {
                        reply[4] = 1;
                    }
                }
                (1, 2) => reply[4] = 7,
                _ => {}
            }
            self.reply = Some(reply);
            Ok(())
        }
        fn receive(&mut self, _: Duration) -> Result<Vec<u8>> {
            self.reply.take().ok_or(Error::Timeout)
        }
    }
    let p = parent();
    let old = endpoint_device(&p, 1, &state("old"));
    let mut r = DeviceRegistry::default();
    r.replace(
        &p,
        vec![ProbedDevice {
            device: old.clone(),
            state: state("old"),
        }],
    );
    let entries = probe_with(&p, |index, reports| {
        if index != 255 {
            return Err(Error::Timeout);
        }
        Hidpp::connect(RespondingReceiver { reply: None }, index, reports)
    })
    .unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].state.kind.as_deref(), Some("RECEIVER"));
    r.replace(&p, entries);
    assert!(r.resolve(&[p], &old.id).is_err());
}

#[test]
fn modern_receiver_capacity_survives_a_connected_child_and_is_cleared_on_replacement() {
    struct ModernReceiver {
        index: u8,
        reply: Option<Vec<u8>>,
    }
    impl Transport for ModernReceiver {
        fn send(&mut self, data: &[u8]) -> Result<()> {
            assert_eq!(data[1], self.index);
            let mut reply = vec![0; 20];
            reply[..4].copy_from_slice(&[17, self.index, data[2], data[3]]);
            match (data[2], data[3] >> 4) {
                (0, 1) => reply[4..7].copy_from_slice(&[2, 0, data[6]]),
                (0, 0) => match u16::from_be_bytes([data[4], data[5]]) {
                    5 if self.index == 255 => reply[4] = 1,
                    0x1894 if self.index == 255 => reply[4..7].copy_from_slice(&[9, 0, 2]),
                    0x1894 => panic!("a paired endpoint is not a receiver"),
                    _ => {}
                },
                (1, 0) => {}
                (1, 2) => reply[4] = 7,
                (9, 0) => reply[4] = 0xa0,
                (9, 1) => reply[4..11].copy_from_slice(&[0x12, 0x34, 2, 0, 0, 0, 1]),
                _ => panic!("unexpected HID++ operation"),
            }
            self.reply = Some(reply);
            Ok(())
        }
        fn receive(&mut self, _: Duration) -> Result<Vec<u8>> {
            self.reply.take().ok_or(Error::Timeout)
        }
    }
    let mut p = parent();
    p.usb_id = "046d:0000".into();
    p.id = "046d:0000:usb-port7".into();
    let entries = probe_with(&p, |index, reports| {
        if index != 255 && index != 1 {
            return Err(Error::Timeout);
        }
        Hidpp::connect(ModernReceiver { index, reply: None }, index, reports)
    })
    .unwrap();
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0].device.id, p.id);
    assert_eq!(entries[0].device.kind, "RECEIVER");
    assert_eq!(
        entries[0].state.pairing.as_ref().unwrap().pairing_slots,
        Some(2)
    );
    assert!(entries[1].state.pairing.is_none());
    let mut registry = DeviceRegistry::default();
    registry.replace(&p, entries);
    let devices = registry.devices(std::slice::from_ref(&p));
    assert_eq!(devices[0].kind, "RECEIVER");
    assert_eq!(
        registry.states()[&p.id]
            .pairing
            .as_ref()
            .unwrap()
            .pairing_slots,
        Some(2)
    );
    p.hid_path = Some("/dev/hidraw99".into());
    assert_eq!(registry.devices(&[p.clone()]), vec![p.clone()]);
    assert!(!registry.states().contains_key(&p.id));
}

#[test]
fn unidentified_receiver_child_can_be_read_but_cannot_be_written() {
    use logilux::{
        devices::{
            hidpp::Hidpp,
            registry::{probe_with, verify_identity},
            transport::Transport,
        },
        error::{Error, Result},
    };
    use std::time::Duration;
    struct Unknown {
        reply: Option<Vec<u8>>,
    }
    impl Transport for Unknown {
        fn send(&mut self, d: &[u8]) -> Result<()> {
            assert_eq!(d[1], 2);
            let mut r = vec![16, 2, d[2], d[3], 0, 0, 0];
            if d[3] >> 4 == 1 {
                r[4..7].copy_from_slice(&[2, 0, d[6]]);
            } else {
                assert_eq!(d[2], 0);
                assert_eq!(d[3] >> 4, 0);
            }
            self.reply = Some(r);
            Ok(())
        }
        fn receive(&mut self, _: Duration) -> Result<Vec<u8>> {
            self.reply.take().ok_or(Error::Timeout)
        }
    }
    let p = parent();
    let child = endpoint_device(&p, 2, &HidppState::default());
    let entries = probe_with(&child, |i, r| {
        assert_eq!(i, 2);
        Hidpp::connect(Unknown { reply: None }, i, r)
    })
    .unwrap();
    assert_eq!(entries.len(), 1);
    let address = child.hidpp.unwrap();
    let mut d = Hidpp::connect(Unknown { reply: None }, 2, address.reports).unwrap();
    assert!(verify_identity(&mut d, &address).is_err());
}

#[test]
fn failed_feature_isolated_from_remaining_controls_and_receiver_slots() {
    use logilux::{
        devices::{hidpp::Hidpp, registry::probe_with, transport::Transport},
        error::{Error, Result},
    };
    use std::{cell::Cell, time::Duration};
    struct Slot<'a> {
        index: u8,
        reply: Option<Vec<u8>>,
        in_use: &'a Cell<bool>,
    }
    impl Drop for Slot<'_> {
        fn drop(&mut self) {
            self.in_use.set(false);
        }
    }
    impl Transport for Slot<'_> {
        fn send(&mut self, d: &[u8]) -> Result<()> {
            let mut r = vec![0; 20];
            r[..4].copy_from_slice(&[17, self.index, d[2], d[3]]);
            match (d[2], d[3] >> 4) {
                (0, 1) => r[4..7].copy_from_slice(&[2, 0, d[6]]),
                (0, 0) => {
                    let id = u16::from_be_bytes([d[4], d[5]]);
                    r[4] = match id {
                        3 => 2,
                        0x2201 if self.index == 1 => 9,
                        0x8060 => 5,
                        _ => 0,
                    };
                }
                (2, 0) => {
                    r[4..17].copy_from_slice(&[1, 0, 0, 0, self.index, 0, 0, 0, 1, 0, 2, 0, 3])
                }
                (9, 0) => r[4] = 1,
                (9, 1) => {
                    r = vec![16, self.index, 255, 9, d[3], 3, 0];
                }
                (5, 0) => r[4] = 0x8b,
                (5, 1) => r[4] = 1,
                _ => panic!("Unexpected read/write: {d:?}"),
            }
            self.reply = Some(r);
            Ok(())
        }
        fn receive(&mut self, _: Duration) -> Result<Vec<u8>> {
            self.reply.take().ok_or(Error::Timeout)
        }
    }
    let in_use = Cell::new(false);
    let result = probe_with(&parent(), |index, reports| {
        if index == 255 || index > 2 {
            Err(Error::Timeout)
        } else {
            assert!(
                !in_use.replace(true),
                "the failed command session still owns the receiver"
            );
            Hidpp::connect(
                Slot {
                    index,
                    reply: None,
                    in_use: &in_use,
                },
                index,
                reports,
            )
        }
    })
    .unwrap();
    assert_eq!(result.len(), 2);
    assert!(result[0].state.report_rate.is_some());
    assert!(
        result[0]
            .state
            .diagnostics
            .iter()
            .any(|d| d.contains("DPI"))
    );
}

#[test]
fn receiver_scan_with_no_responding_endpoint_is_a_retryable_failure() {
    use logilux::{
        devices::{hidpp::Hidpp, registry::probe_with, transport::Transport},
        error::{Error, Result},
    };
    use std::time::Duration;
    struct Silent;
    impl Transport for Silent {
        fn send(&mut self, _: &[u8]) -> Result<()> {
            Ok(())
        }
        fn receive(&mut self, _: Duration) -> Result<Vec<u8>> {
            Err(Error::Timeout)
        }
    }
    let result = probe_with(&parent(), |_index, _reports| -> Result<Hidpp<Silent>> {
        Err(Error::Timeout)
    });
    assert!(
        result.is_err(),
        "all-timeout receiver scan cannot establish a fresh successful observation"
    );
    assert!(result.unwrap_err().to_string().contains("respond"));
}
