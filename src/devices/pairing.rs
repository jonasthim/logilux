//! Read pairing information from supported USB receivers.
mod legacy;
use super::{
    Device,
    hidpp::{Feature, Hidpp, malformed},
    observation::Connections,
    registry,
    transport::{Hidraw, Transport},
};
use crate::error::{Error, Result};
pub(crate) use legacy::{PairingWindow, ReceiverConnection, RemovalTarget};
use serde::{Deserialize, Serialize};
use std::{
    path::Path,
    sync::atomic::AtomicBool,
    time::{Duration, Instant},
};

const LIGHTSPEED_PAIRING: u16 = 0x1894;

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct PairingSlot {
    pub slot: u8,
    pub wireless_pid: String,
    pub device_type: u8,
    pub name: Option<String>,
}

pub type LegacyPairedSlot = PairingSlot;

#[derive(Debug, Serialize)]
pub struct PairedSlot {
    pub slot: u8,
    pub feature_version: u8,
    pub wireless_pid: String,
    pub device_type: u8,
    pub name: Option<String>,
    pub name_bytes: Vec<u8>,
    pub information: [u8; 12],
    pub extended_information: [u8; 9],
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
pub struct ReceiverPairingInfo {
    pub feature_version: u8,
    pub capability_byte: u8,
    pub information_bytes: [u8; 7],
    pub pairing_slots: Option<u8>,
}

pub fn read_slot(sysfs: &Path, device_id: &str, slot: u8) -> Result<PairedSlot> {
    read_verified(sysfs, device_id, |client| read_slot_records(client, slot))
}

pub fn legacy_supported(device: &Device) -> bool {
    legacy::supported(device)
}

pub fn read_slots(sysfs: &Path, device_id: &str) -> Result<Vec<PairingSlot>> {
    let (device, connections) = discover_receiver(sysfs, device_id)?;
    ReceiverConnection::observe(sysfs, &connections, &device)?.read_slots()
}

pub fn pair_empty(
    sysfs: &Path,
    device_id: &str,
    cancel: &AtomicBool,
    opened: impl FnOnce(),
) -> Result<PairingSlot> {
    let (device, connections) = discover_receiver(sysfs, device_id)?;
    let mut opened = Some(opened);
    ReceiverConnection::observe(sysfs, &connections, &device)?
        .pair_empty(cancel, |stage| {
            if stage == PairingWindow::Open
                && let Some(opened) = opened.take()
            {
                opened();
            }
        })?
        .ok_or_else(|| Error::Unavailable("Pairing cancelled".into()))
}

fn discover_receiver(sysfs: &Path, device_id: &str) -> Result<(Device, Connections)> {
    let (devices, connections) = super::discover_with_connections(sysfs);
    let device = devices
        .into_iter()
        .find(|device| device.id == device_id)
        .ok_or_else(|| Error::Unavailable("Selected receiver is no longer connected".into()))?;
    Ok((device, connections))
}

pub fn read_receiver(sysfs: &Path, device_id: &str) -> Result<ReceiverPairingInfo> {
    read_verified(sysfs, device_id, read_receiver_records)
}

fn read_verified<R>(
    sysfs: &Path,
    device_id: &str,
    read: impl FnOnce(&mut Hidpp<Hidraw>) -> Result<R>,
) -> Result<R> {
    let deadline = Instant::now() + Duration::from_secs(3);
    let (device, connections) = discover_receiver(sysfs, device_id)?;
    read_current(sysfs, &connections, &device, deadline, read)
}

pub(crate) fn read_observed_slots(
    sysfs: &Path,
    connections: &Connections,
    device: &Device,
    slots: &[u8],
    deadline: Instant,
) -> Result<Vec<PairingSlot>> {
    read_current(sysfs, connections, device, deadline, |client| {
        read_slot_summaries(client, slots)
    })
}

pub(crate) fn read_receiver_inventory(
    sysfs: &Path,
    connections: &Connections,
    device: &Device,
) -> Result<Vec<PairingSlot>> {
    let deadline = Instant::now() + Duration::from_secs(5);
    // Feature discovery identifies even uncatalogued USB receiver roots.
    read_current(sysfs, connections, device, deadline, |client| {
        pairing_feature(client).map(|_| ())
    })?;
    let slots = registry::responding_receiver_slots(device, deadline)?;
    read_observed_slots(sysfs, connections, device, &slots, deadline)
}

fn read_current<R>(
    sysfs: &Path,
    connections: &Connections,
    device: &Device,
    deadline: Instant,
    read: impl FnOnce(&mut Hidpp<Hidraw>) -> Result<R>,
) -> Result<R> {
    let usb_endpoint = device.hidpp.as_ref().is_some_and(|address| {
        address.index == 0xff && address.parent_id.is_none() && !address.bluetooth
    }) && connections.observed_hid(device).is_some_and(|hid| {
        hid.text.lines().any(|line| {
            line.strip_prefix("HID_ID=")
                .and_then(|id| id.split(':').next())
                .and_then(|bus| u16::from_str_radix(bus, 16).ok())
                == Some(3) // Linux BUS_USB
        })
    });
    if !device.usb_id.starts_with("046d:") || !usb_endpoint {
        return Err(Error::Unavailable(
            "Select a Logitech USB receiver with a HID++ control interface".into(),
        ));
    }
    let mut client = registry::open_current_verified(sysfs, connections, device, deadline)?;
    let result = read(&mut client)?;
    if !connections.owns_hid(sysfs, device) {
        return Err(Error::Unavailable(
            "USB receiver changed during the read".into(),
        ));
    }
    if Instant::now() >= deadline {
        return Err(Error::Timeout);
    }
    Ok(result)
}

fn pairing_feature<T: Transport>(client: &mut Hidpp<T>) -> Result<Feature> {
    client.feature(LIGHTSPEED_PAIRING)?.ok_or_else(|| {
        Error::Unavailable("This receiver does not advertise LIGHTSPEED pairing (0x1894)".into())
    })
}

fn read_receiver_records<T: Transport>(client: &mut Hidpp<T>) -> Result<ReceiverPairingInfo> {
    let feature = pairing_feature(client)?;
    read_receiver_feature(client, feature)
}

pub(super) fn read_advertised_receiver<T: Transport>(
    client: &mut Hidpp<T>,
) -> Result<Option<ReceiverPairingInfo>> {
    client
        .feature(LIGHTSPEED_PAIRING)?
        .map(|feature| read_receiver_feature(client, feature))
        .transpose()
}

fn read_receiver_feature<T: Transport>(
    client: &mut Hidpp<T>,
    feature: Feature,
) -> Result<ReceiverPairingInfo> {
    let capabilities = client.request(feature.index, 0, &[])?;
    let capability_byte = *capabilities
        .first()
        .ok_or_else(|| malformed("Pairing capabilities reply was empty"))?;
    let information = client.request(feature.index, 1, &[])?;
    let information_bytes = information
        .first_chunk()
        .copied()
        .ok_or_else(|| malformed("Pairing receiver information reply was too short"))?;
    Ok(ReceiverPairingInfo {
        feature_version: feature.version,
        capability_byte,
        information_bytes,
        pairing_slots: (information_bytes[2] != 0).then_some(information_bytes[2]),
    })
}

fn read_slot_records<T: Transport>(client: &mut Hidpp<T>, slot: u8) -> Result<PairedSlot> {
    let feature = pairing_feature(client)?;
    let (summary, name_bytes, information) = read_slot_summary(client, feature, slot)?;
    let extended_information = slot_bytes(&client.request(feature.index, 7, &[slot])?, slot)?;
    Ok(PairedSlot {
        slot,
        feature_version: feature.version,
        wireless_pid: summary.wireless_pid,
        device_type: summary.device_type,
        name: summary.name,
        name_bytes,
        information,
        extended_information,
    })
}

fn read_slot_summaries<T: Transport>(
    client: &mut Hidpp<T>,
    slots: &[u8],
) -> Result<Vec<PairingSlot>> {
    let feature = pairing_feature(client)?;
    slots
        .iter()
        .map(|&slot| read_slot_summary(client, feature, slot).map(|(summary, _, _)| summary))
        .collect()
}

fn read_slot_summary<T: Transport>(
    client: &mut Hidpp<T>,
    feature: Feature,
    slot: u8,
) -> Result<(PairingSlot, Vec<u8>, [u8; 12])> {
    let data = slot_bytes::<15>(&client.request(feature.index, 5, &[slot])?, slot)?;
    let name_bytes = data
        .into_iter()
        .take_while(|byte| *byte != 0)
        .collect::<Vec<_>>();
    let name = std::str::from_utf8(&name_bytes)
        .ok()
        .filter(|name| !name.is_empty())
        .map(str::to_owned);
    let information: [u8; 12] = slot_bytes(&client.request(feature.index, 6, &[slot])?, slot)?;
    let summary = PairingSlot {
        slot,
        wireless_pid: format!("{:02x}{:02x}", information[1], information[2]),
        device_type: information[5],
        name,
    };
    Ok((summary, name_bytes, information))
}

fn slot_bytes<const N: usize>(reply: &[u8], slot: u8) -> Result<[u8; N]> {
    if reply.first() != Some(&slot) {
        return Err(malformed(
            "Pairing reply did not identify the requested slot",
        ));
    }
    reply
        .get(1..=N)
        .and_then(|bytes| bytes.try_into().ok())
        .ok_or_else(|| malformed("Pairing slot reply was too short"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::devices::hidpp::ReportSupport;
    use std::collections::VecDeque;

    type Exchange = (u8, u8, Vec<u8>, Vec<u8>);

    struct Receiver {
        replies: VecDeque<Exchange>,
        next_reply: Vec<u8>,
    }

    impl Transport for Receiver {
        fn send(&mut self, frame: &[u8]) -> Result<()> {
            let (feature, function, params, payload) = self.replies.pop_front().unwrap();
            assert_eq!(frame[1..3], [0xff, feature]);
            assert_eq!(frame[3] >> 4, function);
            let short = feature != 0 && function == 1 && payload.len() <= 3;
            let response_id = if short { 0x10 } else { 0x11 };
            self.next_reply = vec![response_id, 0xff, feature, frame[3]];
            if feature == 0 && function == 1 {
                self.next_reply.extend_from_slice(&[2, 0, frame[6]]);
            } else {
                assert_eq!(&frame[4..4 + params.len()], params);
                assert!(frame[4 + params.len()..].iter().all(|byte| *byte == 0));
                self.next_reply.extend(payload);
            }
            self.next_reply.resize(if short { 7 } else { 20 }, 0);
            Ok(())
        }

        fn receive(&mut self, _: Duration) -> Result<Vec<u8>> {
            Ok(std::mem::take(&mut self.next_reply))
        }
    }

    fn client(feature_index: u8, mut requests: VecDeque<Exchange>) -> Hidpp<Receiver> {
        requests.push_front((0, 0, vec![0x18, 0x94], vec![feature_index, 0, 2]));
        requests.push_front((0, 1, vec![], vec![]));
        Hidpp::connect(
            Receiver {
                replies: requests,
                next_reply: Vec::new(),
            },
            0xff,
            ReportSupport {
                long: true,
                ..ReportSupport::default()
            },
        )
        .unwrap()
    }

    #[test]
    fn reads_the_capability_byte_and_seven_receiver_bytes_without_slot_requests() {
        let mut client = client(
            9,
            VecDeque::from([
                (9, 0, vec![], vec![0xa0, 0xff]),
                (
                    9,
                    1,
                    vec![],
                    vec![0x12, 0x34, 2, 0x21, 0x43, 0x65, 0x87, 0xff],
                ),
            ]),
        );
        let report = read_receiver_records(&mut client).unwrap();
        assert_eq!(report.feature_version, 2);
        assert_eq!(report.capability_byte, 0xa0);
        assert_eq!(report.pairing_slots, Some(2));
        assert_eq!(
            report.information_bytes,
            [0x12, 0x34, 2, 0x21, 0x43, 0x65, 0x87]
        );
        assert!(client.transport.replies.is_empty());
    }

    #[test]
    fn zero_capacity_is_unspecified_and_missing_feature_is_optional() {
        let mut supported = client(
            9,
            VecDeque::from([
                (9, 0, vec![], vec![0]),
                (9, 1, vec![], vec![0x12, 0x34, 0, 0xff, 0xff, 0xff, 0xff]),
            ]),
        );
        let report = read_advertised_receiver(&mut supported).unwrap().unwrap();
        assert_eq!(report.pairing_slots, None);
        assert_eq!(report.information_bytes[2], 0);
        let mut unsupported = client(0, VecDeque::new());
        assert_eq!(read_advertised_receiver(&mut unsupported).unwrap(), None);
    }

    #[test]
    fn refuses_unsupported_features_and_short_receiver_records() {
        let mut unsupported = client(0, VecDeque::new());
        assert!(matches!(
            read_receiver_records(&mut unsupported),
            Err(Error::Unavailable(_))
        ));
        let mut short = client(
            9,
            VecDeque::from([(9, 0, vec![], vec![1]), (9, 1, vec![], vec![1, 2, 3])]),
        );
        let error = read_receiver_records(&mut short).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("receiver information reply was too short")
        );
        assert!(short.transport.replies.is_empty());
    }

    #[test]
    fn reads_only_three_slot_records_through_the_advertised_feature() {
        let name = [b"\x02Fixture Mouse\0x".as_slice(), &[0xff]].concat();
        let mut client = client(
            9,
            VecDeque::from([
                (9, 5, vec![2], name),
                (9, 6, vec![2], (2..=14).collect()),
                (9, 7, vec![2], (2..=11).collect()),
            ]),
        );
        let report = read_slot_records(&mut client, 2).unwrap();
        assert_eq!(report.slot, 2);
        assert_eq!(report.feature_version, 2);
        assert_eq!(report.name.as_deref(), Some("Fixture Mouse"));
        assert_eq!(report.name_bytes, b"Fixture Mouse");
        assert_eq!(report.wireless_pid, "0405");
        assert_eq!(report.device_type, 8);
        assert_eq!(
            report.information,
            [3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14]
        );
        assert_eq!(report.extended_information, [3, 4, 5, 6, 7, 8, 9, 10, 11]);
        assert!(client.transport.replies.is_empty());
    }

    #[test]
    fn observed_inventory_reads_only_the_requested_slots_and_two_summary_records() {
        let mut client = client(
            9,
            VecDeque::from([
                (9, 5, vec![2], b"\x02Fixture Mouse\0".to_vec()),
                (
                    9,
                    6,
                    vec![2],
                    vec![2, 0, 0x40, 0xab, 0, 0, 2, 0, 0, 0, 0, 0, 0],
                ),
                (9, 5, vec![5], vec![5, 0]),
                (
                    9,
                    6,
                    vec![5],
                    vec![5, 0, 0x40, 0x28, 0, 0, 1, 0, 0, 0, 0, 0, 0],
                ),
            ]),
        );
        let slots = read_slot_summaries(&mut client, &[2, 5]).unwrap();
        assert_eq!(
            slots,
            vec![
                PairingSlot {
                    slot: 2,
                    wireless_pid: "40ab".into(),
                    device_type: 2,
                    name: Some("Fixture Mouse".into())
                },
                PairingSlot {
                    slot: 5,
                    wireless_pid: "4028".into(),
                    device_type: 1,
                    name: None
                },
            ]
        );
        assert!(client.transport.replies.is_empty());
    }

    #[test]
    fn observed_inventory_rejects_an_incomplete_second_slot() {
        let mut client = client(
            9,
            VecDeque::from([
                (9, 5, vec![2], b"\x02Fixture Mouse\0".to_vec()),
                (
                    9,
                    6,
                    vec![2],
                    vec![2, 0, 0x40, 0xab, 0, 0, 2, 0, 0, 0, 0, 0, 0],
                ),
                (9, 5, vec![5], vec![4, 0]),
            ]),
        );
        assert!(read_slot_summaries(&mut client, &[2, 5]).is_err());
        assert!(client.transport.replies.is_empty());
    }

    #[test]
    fn stops_on_unsupported_receivers_or_wrong_slots() {
        let mut unsupported = client(0, VecDeque::new());
        assert!(matches!(
            read_slot_records(&mut unsupported, 2),
            Err(Error::Unavailable(_))
        ));
        let mut wrong_slot = client(9, VecDeque::from([(9, 5, vec![2], vec![3])]));
        assert!(
            read_slot_records(&mut wrong_slot, 2)
                .unwrap_err()
                .to_string()
                .contains("requested slot")
        );
        assert!(wrong_slot.transport.replies.is_empty());
    }

    #[test]
    fn retains_non_utf8_name_and_rejects_short_records() {
        let mut client = client(
            9,
            VecDeque::from([
                (9, 5, vec![1], vec![1, 0xff]),
                (9, 6, vec![1], vec![1]),
                (9, 7, vec![1], vec![1]),
            ]),
        );
        let report = read_slot_records(&mut client, 1).unwrap();
        assert_eq!(report.name, None);
        assert_eq!(report.name_bytes, [0xff]);
        assert!(
            slot_bytes::<15>(&[1, 2, 3], 1)
                .unwrap_err()
                .to_string()
                .contains("too short")
        );
    }
}
