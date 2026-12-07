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

#[test]
fn receiver_enumeration_checks_all_slots_without_setters_or_cross_slot_identity() {
    use logilux::{
        devices::{hidpp::Hidpp, registry::probe_with, transport::Transport},
        error::{Error, Result},
    };
    use std::time::Duration;
    struct Endpoint {
        index: u8,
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
                    }
                }
                (2, 0) => {
                    reply[4..17].copy_from_slice(&[1, 0, 0, 0, self.index, 0, 0, 0, 1, 0, 2, 0, 3])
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
    let mut opened = Vec::new();
    let p = parent();
    let result = probe_with(&p, |index, reports| {
        opened.push(index);
        if index == 255 || index > 2 {
            return Err(Error::Timeout);
        }
        Hidpp::connect(Endpoint { index, reply: None }, index, reports)
    })
    .unwrap();
    assert_eq!(opened, vec![255, 1, 2, 3, 4, 5, 6]);
    assert_eq!(result.len(), 2);
    assert_ne!(result[0].device.id, result[1].device.id);
    assert_eq!(result[1].device.hidpp.as_ref().unwrap().index, 2);
}
