//! Read the register-based LIGHTSPEED pairing inventory.
use super::super::{
    Device,
    hidpp::{ReportSupport, malformed},
    observation::Connections,
    transport::{Hidraw, Transport},
};
use crate::error::{Error, Result};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::Path,
    time::{Duration, Instant},
};

const RECEIVER: u8 = 0xff;
const GET_SHORT: u8 = 0x81;
const GET_LONG: u8 = 0x83;
const CONNECTION_STATE: u8 = 0x02;
const RECEIVER_INFO: u8 = 0xb5;
const LAST_SLOT: u8 = 7;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LegacyPairedSlot {
    pub slot: u8,
    pub wireless_pid: String,
    pub device_type: u8,
    pub name: Option<String>,
}

pub(super) fn read_slots(
    sysfs: &Path,
    connections: &Connections,
    device: &Device,
) -> Result<Vec<LegacyPairedSlot>> {
    if !supported(device) {
        return Err(Error::Unavailable(
            "Select a supported register-based Logitech LIGHTSPEED receiver".into(),
        ));
    }
    let mut interfaces = connections
        .physical_interfaces(&device.id)
        .filter(|(_, observed)| {
            let endpoint = observed.path();
            // Legacy LIGHTSPEED receivers expose their HID++ reports on USB interface 2.
            observed.usb_path().is_some()
                && endpoint
                    .parent()
                    .and_then(|path| fs::read_to_string(path.join("bInterfaceNumber")).ok())
                    .is_some_and(|number| number.trim() == "02")
                && fs::read(endpoint.join("report_descriptor"))
                    .map(|bytes| ReportSupport::from_descriptor(&bytes))
                    .is_ok_and(|reports| reports.short && reports.long)
        });
    let Some((path, _)) = interfaces.next().filter(|_| interfaces.next().is_none()) else {
        return Err(Error::Unavailable(
            "Expected one HID++ control interface on the selected receiver".into(),
        ));
    };
    let mut device = device.clone();
    device.hid_path = Some(path.to_path_buf());
    let verify = || {
        connections
            .owns_hid(sysfs, &device)
            .then_some(())
            .ok_or_else(|| {
                Error::Unavailable("USB receiver changed during the pairing inventory read".into())
            })
    };
    let deadline = Instant::now() + Duration::from_secs(5);
    verify()?;
    let mut transport = Hidraw::open_command(path, deadline, true)?;
    verify()?;
    transport.discard_pending_reports(deadline)?;
    let slots = read_inventory(&mut transport, deadline)?;
    verify()?;
    Ok(slots)
}

pub(super) fn supported(device: &Device) -> bool {
    device.hid_path.is_some()
        && device.hidpp.as_ref().is_none_or(|address| {
            !address.bluetooth && address.index == RECEIVER && address.parent_id.is_none()
        })
        && matches!(
            device.usb_id.as_str(),
            "046d:c539"
                | "046d:c53a"
                | "046d:c53d"
                | "046d:c53f"
                | "046d:c541"
                | "046d:c545"
                | "046d:c547"
                | "046d:c54d"
        )
}

fn read_inventory(
    transport: &mut impl Transport,
    deadline: Instant,
) -> Result<Vec<LegacyPairedSlot>> {
    let expected = pairing_count(transport, deadline)?;
    let mut slots = Vec::new();
    for slot in 1..=LAST_SLOT {
        let Some(info) = read_slot_register(transport, deadline, 0x20 + (slot - 1))? else {
            continue;
        };
        let name = read_slot_register(transport, deadline, 0x40 + (slot - 1))?
            .map(|data| decode_name(&data))
            .transpose()?
            .flatten();
        slots.push(LegacyPairedSlot {
            slot,
            wireless_pid: format!("{:02x}{:02x}", info[3], info[4]),
            device_type: info[7] & 0x0f,
            name,
        });
    }
    if usize::from(expected) != slots.len() || pairing_count(transport, deadline)? != expected {
        return Err(Error::Unavailable(
            "Receiver count disagrees with the slot inventory; refresh and try again".into(),
        ));
    }
    Ok(slots)
}

fn pairing_count(transport: &mut impl Transport, deadline: Instant) -> Result<u8> {
    let reply = read_register(transport, deadline, GET_SHORT, CONNECTION_STATE, 0)?
        .ok_or_else(|| malformed("Receiver does not report its connection count"))?;
    let count = reply[1];
    if count > LAST_SLOT {
        return Err(malformed(
            "Receiver connection count exceeds the supported slot range",
        ));
    }
    Ok(count)
}

fn read_slot_register(
    transport: &mut impl Transport,
    deadline: Instant,
    selector: u8,
) -> Result<Option<Vec<u8>>> {
    read_register(transport, deadline, GET_LONG, RECEIVER_INFO, selector)
}

fn decode_name(data: &[u8]) -> Result<Option<String>> {
    let len = usize::from(data[1]);
    let name = data
        .get(2..2 + len)
        .ok_or_else(|| malformed("Pairing slot name exceeds the reply length"))?;
    Ok(std::str::from_utf8(name)
        .ok()
        .filter(|text| !text.is_empty())
        .map(str::to_owned))
}

fn read_register(
    transport: &mut impl Transport,
    deadline: Instant,
    command: u8,
    register: u8,
    selector: u8,
) -> Result<Option<Vec<u8>>> {
    let deadline = deadline.min(Instant::now() + Duration::from_millis(350));
    if Instant::now() >= deadline {
        return Err(Error::Timeout);
    }
    // Long reads still send a short request. Only the response has 16 data bytes.
    transport.send(&[0x10, RECEIVER, command, register, selector, 0, 0])?;
    for _ in 0..256 {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            break;
        }
        let report = transport.receive(remaining)?;
        if Instant::now() >= deadline {
            break;
        }
        match report.as_slice() {
            [0x10, RECEIVER, 0x8f, op, address, error, _]
                if *op == command && *address == register =>
            {
                // Unsupported subregisters and unoccupied addresses provide no slot record.
                if matches!(error, 0x02 | 0x08) {
                    return Ok(None);
                }
                return Err(malformed(&format!(
                    "Receiver register {register:02x} rejected read: error {error:02x}"
                )));
            }
            [format, RECEIVER, op, address, data @ ..]
                if *op == command && *address == register =>
            {
                let expected = if command == GET_SHORT {
                    (0x10, 3)
                } else {
                    (0x11, 16)
                };
                if (*format, data.len()) != expected {
                    return Err(malformed(
                        "Receiver register reply used an unexpected format",
                    ));
                }
                if command == GET_SHORT || data[0] == selector {
                    return Ok(Some(data.to_vec()));
                }
            }
            _ => {}
        }
    }
    Err(Error::Timeout)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    type Exchange = (u8, u8, u8, Vec<Vec<u8>>);

    struct Receiver {
        exchanges: VecDeque<Exchange>,
        replies: VecDeque<Vec<u8>>,
    }

    impl Transport for Receiver {
        fn send(&mut self, frame: &[u8]) -> Result<()> {
            let (op, register, selector, replies) = self.exchanges.pop_front().unwrap();
            assert!(self.replies.is_empty());
            assert_eq!(frame, [0x10, RECEIVER, op, register, selector, 0, 0]);
            self.replies.extend(replies);
            Ok(())
        }

        fn receive(&mut self, _: Duration) -> Result<Vec<u8>> {
            self.replies.pop_front().ok_or(Error::Timeout)
        }
    }

    fn receiver(exchanges: impl IntoIterator<Item = Exchange>) -> Receiver {
        Receiver {
            exchanges: exchanges.into_iter().collect(),
            replies: VecDeque::new(),
        }
    }

    fn count(count: u8) -> Exchange {
        (
            GET_SHORT,
            CONNECTION_STATE,
            0,
            vec![vec![
                0x10,
                RECEIVER,
                GET_SHORT,
                CONNECTION_STATE,
                0,
                count,
                0,
            ]],
        )
    }

    fn rejected(selector: u8, error: u8) -> Exchange {
        (
            GET_LONG,
            RECEIVER_INFO,
            selector,
            vec![vec![
                0x10,
                RECEIVER,
                0x8f,
                GET_LONG,
                RECEIVER_INFO,
                error,
                0,
            ]],
        )
    }

    fn record(selector: u8, bytes: &[u8]) -> Vec<u8> {
        let mut reply = vec![0x11, RECEIVER, GET_LONG, RECEIVER_INFO, selector];
        reply.extend_from_slice(bytes);
        reply.resize(20, 0);
        reply
    }

    fn deadline() -> Instant {
        Instant::now() + Duration::from_secs(2)
    }

    #[test]
    fn finds_sparse_slots_and_ignores_replies_for_other_slots() {
        let mut endpoint = receiver([
            count(2),
            rejected(0x20, 0x02),
            (
                GET_LONG,
                RECEIVER_INFO,
                0x21,
                vec![
                    record(0x20, &[0; 8]),
                    record(0x21, &[2, 8, 0x40, 0xab, 0, 0, 0xf2]),
                ],
            ),
            (
                GET_LONG,
                RECEIVER_INFO,
                0x41,
                vec![record(0x41, b"\x05Mouse")],
            ),
            rejected(0x22, 0x08),
            rejected(0x23, 0x02),
            rejected(0x24, 0x02),
            rejected(0x25, 0x02),
            (
                GET_LONG,
                RECEIVER_INFO,
                0x26,
                vec![record(0x26, &[7, 8, 0x40, 0x28, 0, 0, 1])],
            ),
            rejected(0x46, 0x02),
            count(2),
        ]);
        let slots = read_inventory(&mut endpoint, deadline()).unwrap();
        assert_eq!(slots.len(), 2);
        assert_eq!((slots[0].slot, slots[0].device_type), (2, 2));
        assert_eq!(slots[0].wireless_pid, "40ab");
        assert_eq!(slots[0].name.as_deref(), Some("Mouse"));
        assert_eq!((slots[1].slot, slots[1].device_type), (7, 1));
        assert_eq!(slots[1].wireless_pid, "4028");
        assert_eq!(slots[1].name, None);
        assert!(endpoint.exchanges.is_empty());
    }

    #[test]
    fn validates_empty_inventory_and_rejects_a_changing_count() {
        for (final_count, success) in [(0, true), (1, false)] {
            let mut endpoint = receiver(
                [count(0)]
                    .into_iter()
                    .chain((0x20..=0x26).map(|selector| rejected(selector, 2)))
                    .chain([count(final_count)]),
            );
            match read_inventory(&mut endpoint, deadline()) {
                Ok(slots) => assert!(success && slots.is_empty()),
                Err(Error::Unavailable(message)) => {
                    assert!(!success && message.contains("count disagrees"))
                }
                Err(error) => panic!("unexpected error: {error}"),
            }
            assert!(endpoint.exchanges.is_empty());
        }
    }

    #[test]
    fn rejects_busy_malformed_and_expired_operations() {
        let mut busy = receiver([count(1), rejected(0x20, 0x07)]);
        assert!(
            read_inventory(&mut busy, deadline())
                .unwrap_err()
                .to_string()
                .contains("error 07")
        );
        assert!(busy.exchanges.is_empty());

        let mut bad = receiver([
            count(1),
            (
                GET_LONG,
                RECEIVER_INFO,
                0x20,
                vec![vec![0x11, RECEIVER, GET_LONG, RECEIVER_INFO, 0x20]],
            ),
        ]);
        assert!(
            read_inventory(&mut bad, deadline())
                .unwrap_err()
                .to_string()
                .contains("unexpected format")
        );
        assert!(bad.exchanges.is_empty());

        assert!(matches!(
            read_inventory(&mut receiver([]), Instant::now()),
            Err(Error::Timeout)
        ));
        assert!(decode_name(&record(0x40, b"\x0fToo long")[4..]).is_err());
    }
}
