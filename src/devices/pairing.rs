//! Read pairing information from supported USB receivers.
mod legacy;
mod modern;
mod targets;
use super::{
    Device,
    hidpp::{Feature, Hidpp, malformed},
    observation::Connections,
    registry,
    transport::{Hidraw, Transport},
};
use crate::error::{Error, Result};
pub(crate) use legacy::{PairingWindow, ReceiverConnection, RemovalTarget};
pub(crate) use modern::{
    ModernPairingTarget, ModernReceiverConnection, ModernRemovalResult, ModernRemovalTarget,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
    sync::atomic::AtomicBool,
    time::{Duration, Instant},
};
pub(crate) use targets::{PairingTarget, candidate_targets};

const LIGHTSPEED_PAIRING: u16 = 0x1894;
const RECEIVER_NOTIFICATIONS: u16 = 0x1895;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PairingProtocol {
    Legacy,
    Modern,
}

/// Model-specific physical action from the receiver-pairing descriptor.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PairingActivation {
    PowerCycle,
    HoldConnectivity,
    HoldLightspeed,
}

#[cfg(feature = "desktop")]
impl PairingActivation {
    pub(crate) fn instruction(self) -> &'static str {
        match self {
            Self::PowerCycle => "Turn the device off, then on",
            Self::HoldConnectivity => "Hold the connectivity button",
            Self::HoldLightspeed => "Hold the LIGHTSPEED button",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize)]
pub(crate) struct PairingTargetMetadata {
    pub family: String,
    pub activation: PairingActivation,
    pub receiver_usb_id: Option<String>,
    #[serde(default)]
    pub chargepad_compatible: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PairingMethod {
    Standard,
    Dual,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct PairingChoice {
    pub model_id: String,
    pub name: String,
    pub activation: PairingActivation,
    pub method: PairingMethod,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct PairingSlot {
    pub slot: u8,
    pub wireless_pid: String,
    pub device_type: u8,
    pub name: Option<String>,
}

pub type LegacyPairedSlot = PairingSlot;

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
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
    if let Ok(receiver) = ModernReceiverConnection::observe(sysfs, &connections, &device)
        && receiver.advertises_pairing().unwrap_or(false)
    {
        return Err(Error::Unavailable("This receiver uses modern LIGHTSPEED pairing. Use the Device page for its available pairing controls.".into()));
    }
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

fn read_receiver_inventory_until(
    sysfs: &Path,
    connections: &Connections,
    device: &Device,
    deadline: Instant,
) -> Result<Vec<PairingSlot>> {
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
    read_slot_with_feature(client, feature, slot)
}

fn read_slot_with_feature<T: Transport>(
    client: &mut Hidpp<T>,
    feature: Feature,
    slot: u8,
) -> Result<PairedSlot> {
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
    let mut announced = BTreeMap::new();
    let notifications = match client.feature(RECEIVER_NOTIFICATIONS) {
        Ok(feature) => feature,
        Err(Error::HidppRejected { .. }) => None,
        Err(error) => return Err(error),
    };
    if let Some(notifications) = notifications {
        // Request the same arrival announcements used by the native receiver enumeration.
        // The asynchronous response does not establish a complete stored-slot count.
        let observed = client.observe_request(
            notifications.index,
            2,
            Duration::from_millis(350),
            |report| {
                observe_slot_notification(report, notifications.index, &mut announced);
            },
        );
        match observed {
            Ok(()) => {}
            Err(Error::HidppRejected { .. }) => announced.clear(),
            Err(error) => return Err(error),
        }
    }
    let candidates: BTreeSet<_> = slots
        .iter()
        .copied()
        .chain(announced.keys().copied())
        .collect();
    candidates
        .into_iter()
        .map(|slot| {
            let (summary, _, _) = read_slot_summary(client, feature, slot)?;
            if let Some(wpid) = announced.get(&slot)
                && summary.wireless_pid != format!("{wpid:04x}")
            {
                return Err(malformed(
                    "Pairing record disagrees with receiver notification",
                ));
            }
            Ok(summary)
        })
        .collect()
}

fn observe_slot_notification(report: &[u8], feature: u8, announced: &mut BTreeMap<u8, u16>) {
    let length = match report.first() {
        Some(0x10) => 7,
        Some(0x11) => 20,
        Some(0x12) => 64,
        _ => return,
    };
    if report.len() != length || report[1] != 0xff || report[2] != feature {
        return;
    }
    let slot = report[4];
    if !(1..=0xfe).contains(&slot) {
        return;
    }
    match report[3] {
        // The event payload holds slot, protocol, flags and a little-endian WPID.
        0x10 if length >= 9 => {
            announced.insert(slot, u16::from_le_bytes([report[7], report[8]]));
        }
        // A departure invalidates an earlier announcement in this observation window.
        0x00 => {
            announced.remove(&slot);
        }
        _ => {}
    }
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
        before_ack: VecDeque<Vec<u8>>,
        after_ack: VecDeque<Vec<u8>>,
        collecting: bool,
        reject_trigger: bool,
    }

    impl Transport for Receiver {
        fn send(&mut self, frame: &[u8]) -> Result<()> {
            let (feature, function, params, payload) = self.replies.pop_front().unwrap();
            assert_eq!(frame[1..3], [0xff, feature]);
            assert_eq!(frame[3] >> 4, function);
            let drop_removal_ack = feature == 9 && function == 4 && payload.is_empty();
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
            self.collecting = feature == 10 && function == 2;
            if self.collecting && self.reject_trigger {
                self.next_reply = vec![0x10, 0xff, 0xff, feature, frame[3], 2, 0];
            }
            if drop_removal_ack {
                self.next_reply.clear();
            }
            Ok(())
        }

        fn receive(&mut self, _: Duration) -> Result<Vec<u8>> {
            if self.collecting
                && let Some(report) = self.before_ack.pop_front()
            {
                return Ok(report);
            }
            if !self.next_reply.is_empty() {
                return Ok(std::mem::take(&mut self.next_reply));
            }
            if self.collecting
                && let Some(report) = self.after_ack.pop_front()
            {
                return Ok(report);
            }
            Err(Error::Timeout)
        }
    }

    fn client(feature_index: u8, mut requests: VecDeque<Exchange>) -> Hidpp<Receiver> {
        requests.push_front((0, 0, vec![0x18, 0x94], vec![feature_index, 0, 2]));
        requests.push_front((0, 1, vec![], vec![]));
        Hidpp::connect(
            Receiver {
                replies: requests,
                next_reply: Vec::new(),
                before_ack: VecDeque::new(),
                after_ack: VecDeque::new(),
                collecting: false,
                reject_trigger: false,
            },
            0xff,
            ReportSupport {
                long: true,
                ..ReportSupport::default()
            },
        )
        .unwrap()
    }

    fn removal_target() -> (ModernRemovalTarget, VecDeque<Exchange>) {
        let records = VecDeque::from([
            (9, 5, vec![2], b"\x02Fixture Mouse\0".to_vec()),
            (9, 6, vec![2], (2..=14).collect()),
            (9, 7, vec![2], (2..=11).collect()),
        ]);
        let mut reader = client(9, records.clone());
        let record = read_slot_records(&mut reader, 2).unwrap();
        assert!(reader.transport.replies.is_empty());
        (
            ModernRemovalTarget {
                slot: 2,
                feature: Feature {
                    index: 9,
                    version: 2,
                },
                record,
            },
            records,
        )
    }

    #[test]
    fn modern_removal_requires_exact_ack_and_distinguishes_follow_up_records() {
        for (post_read, expected) in [
            ((2..=14).collect(), "previous slot record is still reported"),
            (vec![2; 13], "different record"),
            (vec![3; 13], "could not be verified"),
        ] {
            let (target, mut exchanges) = removal_target();
            exchanges.extend([(9, 4, vec![2], vec![2]), (9, 6, vec![2], post_read)]);
            let mut reader = client(9, exchanges);
            let status = modern::remove_once(&mut reader, &target, || Ok(())).unwrap();
            assert!(status.contains(expected), "{status}");
            assert!(reader.transport.replies.is_empty());
        }
        let (target, mut exchanges) = removal_target();
        exchanges.push_back((9, 4, vec![2], vec![7]));
        let mut reader = client(9, exchanges);
        let error = modern::remove_once(&mut reader, &target, || Ok(())).unwrap_err();
        assert!(error.to_string().contains("acknowledgement unavailable"));
        assert!(reader.transport.replies.is_empty());
    }

    #[test]
    fn modern_removal_does_not_retry_a_missing_acknowledgement() {
        let (target, mut exchanges) = removal_target();
        exchanges.push_back((9, 4, vec![2], vec![]));
        let mut reader = client(9, exchanges);
        let error = modern::remove_once(&mut reader, &target, || Ok(())).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("Refresh pairings before retrying")
        );
        assert!(reader.transport.replies.is_empty());
    }

    #[test]
    fn modern_removal_never_sends_after_a_stale_identity_or_connection() {
        let (target, exchanges) = removal_target();
        let mut reader = client(10, VecDeque::new());
        assert!(modern::remove_once(&mut reader, &target, || Ok(())).is_err());
        assert!(reader.transport.replies.is_empty());
        let mut changed_feature = target.clone();
        changed_feature.feature.version += 1;
        let mut reader = client(9, VecDeque::new());
        assert!(modern::remove_once(&mut reader, &changed_feature, || Ok(())).is_err());
        assert!(reader.transport.replies.is_empty());
        for record_index in 0..3 {
            let mut changed = exchanges.clone();
            changed[record_index].3[1] ^= 0x01;
            let mut reader = client(9, changed);
            assert!(modern::remove_once(&mut reader, &target, || Ok(())).is_err());
            assert!(reader.transport.replies.is_empty());
        }
        let mut reader = client(9, exchanges);
        assert!(
            modern::remove_once(&mut reader, &target, || Err(Error::Unavailable(
                "USB receiver changed".into()
            )))
            .is_err()
        );
        assert!(reader.transport.replies.is_empty());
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
                (0, 0, vec![0x18, 0x95], vec![0, 0, 0]),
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

    fn arrival(slot: u8, wpid: u16) -> Vec<u8> {
        let mut report = vec![0x11, 0xff, 10, 0x10, slot, 1, 0x42];
        report.extend(wpid.to_le_bytes());
        report.resize(20, 0);
        report
    }

    #[test]
    fn notification_inventory_adds_a_sleeping_slot_and_checks_its_stored_pid() {
        for (stored_pid, matches) in [(0x4028u16, true), (0x4029u16, false)] {
            let mut client = client(
                9,
                VecDeque::from([
                    (0, 0, vec![0x18, 0x95], vec![10, 0, 1]),
                    (10, 2, vec![], vec![]),
                    (9, 5, vec![2], b"\x02Mouse\0".to_vec()),
                    (
                        9,
                        6,
                        vec![2],
                        vec![2, 0, 0x40, 0xab, 0, 0, 2, 0, 0, 0, 0, 0, 0],
                    ),
                    (9, 5, vec![7], b"\x07Sleeping Keys\0".to_vec()),
                    (
                        9,
                        6,
                        vec![7],
                        vec![
                            7,
                            0,
                            stored_pid.to_be_bytes()[0],
                            stored_pid.to_be_bytes()[1],
                            0,
                            0,
                            1,
                            0,
                            0,
                            0,
                            0,
                            0,
                            0,
                        ],
                    ),
                ]),
            );
            client.transport.before_ack.push_back(arrival(2, 0x40ab));
            client.transport.after_ack.push_back(arrival(7, 0x4028));
            let mut unrelated = arrival(8, 0x1234);
            unrelated[2] = 11;
            client.transport.after_ack.push_back(unrelated);
            client.transport.after_ack.push_back(arrival(9, 0x4321));
            client
                .transport
                .after_ack
                .push_back(vec![0x10, 0xff, 10, 0, 9, 2, 0]);
            let slots = read_slot_summaries(&mut client, &[2]);
            if matches {
                let slots = slots.unwrap();
                assert_eq!(
                    slots.iter().map(|slot| slot.slot).collect::<Vec<_>>(),
                    [2, 7]
                );
                assert_eq!(slots[1].name.as_deref(), Some("Sleeping Keys"));
            } else {
                assert!(
                    slots
                        .unwrap_err()
                        .to_string()
                        .contains("disagrees with receiver notification")
                );
            }
            assert!(client.transport.replies.is_empty());
        }
    }

    #[test]
    fn rejected_arrival_request_preserves_responding_slots() {
        let mut client = client(
            9,
            VecDeque::from([
                (0, 0, vec![0x18, 0x95], vec![10, 0, 1]),
                (10, 2, vec![], vec![]),
                (9, 5, vec![2], b"\x02Mouse\0".to_vec()),
                (
                    9,
                    6,
                    vec![2],
                    vec![2, 0, 0x40, 0xab, 0, 0, 2, 0, 0, 0, 0, 0, 0],
                ),
            ]),
        );
        client.transport.reject_trigger = true;
        client.transport.before_ack.push_back(arrival(7, 0x4028));
        let slots = read_slot_summaries(&mut client, &[2]).unwrap();
        assert_eq!(slots.iter().map(|slot| slot.slot).collect::<Vec<_>>(), [2]);
        assert!(client.transport.replies.is_empty());
    }

    #[test]
    fn observed_inventory_rejects_an_incomplete_second_slot() {
        let mut client = client(
            9,
            VecDeque::from([
                (0, 0, vec![0x18, 0x95], vec![0, 0, 0]),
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
