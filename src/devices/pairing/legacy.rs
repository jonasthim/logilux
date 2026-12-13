//! Manage pairings on supported register-based LIGHTSPEED receivers.
use super::super::{
    Device,
    hidpp::{ReportSupport, malformed},
    observation::{Connections, Hid},
    transport::{Hidraw, Transport},
};
use crate::error::{Error, Result};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

const RECEIVER: u8 = 0xff;
const SET_SHORT: u8 = 0x80;
const PAIRING: u8 = 0xb2;
const GET_SHORT: u8 = 0x81;
const GET_LONG: u8 = 0x83;
const CONNECTION_STATE: u8 = 0x02;
const RECEIVER_INFO: u8 = 0xb5;
const LAST_SLOT: u8 = 7;
const PAIRING_WINDOW_SECONDS: u8 = 15;

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct LegacyPairedSlot {
    pub slot: u8,
    pub wireless_pid: String,
    pub device_type: u8,
    pub name: Option<String>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum PairingWindow {
    Open = 1,
    Closing,
}

#[derive(Clone)]
pub(crate) struct ReceiverConnection {
    sysfs: PathBuf,
    hid_path: PathBuf,
    observed: Hid,
}

impl ReceiverConnection {
    pub(crate) fn observe(
        sysfs: &Path,
        connections: &Connections,
        device: &Device,
    ) -> Result<Self> {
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
        let Some((path, observed)) = interfaces.next().filter(|_| interfaces.next().is_none())
        else {
            return Err(Error::Unavailable(
                "Expected one HID++ control interface on the selected receiver".into(),
            ));
        };
        Ok(Self {
            sysfs: sysfs.to_path_buf(),
            hid_path: path.to_path_buf(),
            observed: observed.clone(),
        })
    }

    pub(crate) fn check(&self) -> Result<()> {
        let endpoint = self
            .sysfs
            .join("class/hidraw")
            .join(
                self.hid_path
                    .file_name()
                    .ok_or_else(|| malformed("Receiver path has no device name"))?,
            )
            .join("device");
        if Hid::read(&self.sysfs, &endpoint).as_ref() != Some(&self.observed) {
            return Err(Error::Unavailable(
                "The selected USB receiver changed".into(),
            ));
        }
        Ok(())
    }

    fn open(&self, deadline: Instant, wait: bool) -> Result<Hidraw> {
        self.check()?;
        let mut transport = Hidraw::open_command(&self.hid_path, deadline, wait)?;
        self.check()?;
        transport.discard_pending_reports(deadline)?;
        Ok(transport)
    }

    pub(crate) fn read_slots(&self) -> Result<Vec<LegacyPairedSlot>> {
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut transport = self.open(deadline, true)?;
        let slots = read_inventory(&mut transport, deadline)?;
        self.check()?;
        Ok(slots)
    }

    pub(crate) fn pair_empty(
        &self,
        cancel: &AtomicBool,
        window: impl FnMut(PairingWindow),
    ) -> Result<Option<LegacyPairedSlot>> {
        if cancel.load(Ordering::Relaxed) {
            return Ok(None);
        }
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut transport = self.open(deadline, false)?;
        pair(&mut transport, &|| self.check(), deadline, cancel, window)
    }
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

fn pair(
    transport: &mut impl Transport,
    verify: &dyn Fn() -> Result<()>,
    deadline: Instant,
    cancel: &AtomicBool,
    mut window: impl FnMut(PairingWindow),
) -> Result<Option<LegacyPairedSlot>> {
    if cancel.load(Ordering::Relaxed) {
        return Ok(None);
    }
    if !read_inventory(transport, deadline)?.is_empty() {
        return Err(Error::Unavailable(
            "The receiver already has a paired device".into(),
        ));
    }
    verify()?;
    if cancel.load(Ordering::Relaxed) {
        return Ok(None);
    }
    let started = Instant::now();
    match write_lock(transport, deadline, 1, PAIRING_WINDOW_SECONDS) {
        Ok(LockReply::Acknowledged) => {}
        Ok(LockReply::Rejected(code)) => {
            return Err(Error::Unavailable(format!(
                "The receiver rejected opening the pairing window ({code:02x})"
            )));
        }
        Err(error) => {
            // A lost acknowledgement can leave the window open on the original device.
            let _ = close_window(transport, verify);
            return Err(Error::Unavailable(format!(
                "The receiver did not confirm opening the pairing window. Check its paired slots before trying again. ({error})"
            )));
        }
    }
    window(PairingWindow::Open);
    let observed = await_pairing(
        transport,
        verify,
        started + Duration::from_secs(u64::from(PAIRING_WINDOW_SECONDS)),
        cancel,
    );
    window(PairingWindow::Closing);
    close_window(transport, verify)?;
    let inventory =
        read_inventory(transport, Instant::now() + Duration::from_secs(5)).map_err(|error| {
            Error::Unavailable(format!(
                "Could not verify the receiver’s saved pairings ({error})"
            ))
        })?;
    verify()?;
    match <[LegacyPairedSlot; 1]>::try_from(inventory) {
        Ok([slot]) => Ok(Some(slot)),
        Err(slots) if slots.is_empty() => {
            observed?;
            if cancel.load(Ordering::Relaxed) {
                Ok(None)
            } else {
                Err(Error::Unavailable(
                    "The pairing window closed without a saved device".into(),
                ))
            }
        }
        Err(_) => Err(Error::Unavailable(
            "The receiver reported multiple new pairings. Read its paired slots before trying again."
                .into(),
        )),
    }
}

fn await_pairing(
    transport: &mut impl Transport,
    verify: &dyn Fn() -> Result<()>,
    deadline: Instant,
    cancel: &AtomicBool,
) -> Result<()> {
    while !cancel.load(Ordering::Relaxed) && Instant::now() < deadline {
        verify()?;
        match pairing_count(transport, deadline) {
            Ok(0) => {}
            Ok(_) => return Ok(()),
            Err(Error::Timeout) if Instant::now() >= deadline => return Ok(()),
            Err(error) => return Err(error),
        }
        std::thread::sleep(
            Duration::from_millis(200).min(deadline.saturating_duration_since(Instant::now())),
        );
    }
    Ok(())
}

#[derive(Debug)]
enum LockReply {
    Acknowledged,
    Rejected(u8),
}

fn close_window(transport: &mut impl Transport, verify: &dyn Fn() -> Result<()>) -> Result<()> {
    verify()?;
    let deadline = Instant::now() + Duration::from_millis(350);
    if matches!(
        write_lock(transport, deadline, 2, 0),
        Ok(LockReply::Acknowledged)
    ) {
        Ok(())
    } else {
        Err(Error::Unavailable(
            "The receiver did not confirm closing the pairing window. Wait for its timeout and read its paired slots.".into(),
        ))
    }
}

fn write_lock(
    transport: &mut impl Transport,
    deadline: Instant,
    action: u8,
    seconds: u8,
) -> Result<LockReply> {
    let deadline = deadline.min(Instant::now() + Duration::from_millis(350));
    if Instant::now() >= deadline {
        return Err(Error::Timeout);
    }
    transport.send(&[0x10, RECEIVER, SET_SHORT, PAIRING, action, 0, seconds])?;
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
            [0x10, RECEIVER, SET_SHORT, PAIRING, _, _, _] => return Ok(LockReply::Acknowledged),
            [0x10, RECEIVER, 0x8f, SET_SHORT, PAIRING, code, _] => {
                return Ok(LockReply::Rejected(*code));
            }
            _ => {}
        }
    }
    Err(Error::Timeout)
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
            let seconds = if register == PAIRING && selector == 1 {
                PAIRING_WINDOW_SECONDS
            } else {
                0
            };
            assert_eq!(frame, [0x10, RECEIVER, op, register, selector, 0, seconds]);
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

    fn sample_inventory(slot: Option<u8>) -> Vec<Exchange> {
        let count_value = u8::from(slot.is_some());
        let mut exchanges = vec![count(count_value)];
        for number in 1..=LAST_SLOT {
            let selector = 0x20 + (number - 1);
            if Some(number) == slot {
                exchanges.push((
                    GET_LONG,
                    RECEIVER_INFO,
                    selector,
                    vec![record(selector, &[number, 8, 0x40, 0xab, 0, 0, 2])],
                ));
                exchanges.push((
                    GET_LONG,
                    RECEIVER_INFO,
                    0x40 + (number - 1),
                    vec![record(0x40 + (number - 1), b"\x05Mouse")],
                ));
            } else {
                exchanges.push(rejected(selector, 2));
            }
        }
        exchanges.push(count(count_value));
        exchanges
    }

    fn lock(action: u8, reply: Option<u8>) -> Exchange {
        let frames = match reply {
            Some(0) => vec![vec![0x10, RECEIVER, SET_SHORT, PAIRING, 0, 0, 0]],
            Some(code) => vec![vec![0x10, RECEIVER, 0x8f, SET_SHORT, PAIRING, code, 0]],
            None => Vec::new(),
        };
        (SET_SHORT, PAIRING, action, frames)
    }

    #[test]
    fn pairs_an_empty_receiver_and_checks_the_stored_new_slot_after_closing() {
        let mut endpoint = receiver(
            sample_inventory(None)
                .into_iter()
                .chain([lock(1, Some(0)), count(1), lock(2, Some(0))])
                .chain(sample_inventory(Some(4))),
        );
        let mut stages = Vec::new();
        let slot = pair(
            &mut endpoint,
            &|| Ok(()),
            deadline(),
            &AtomicBool::new(false),
            |stage| stages.push(stage),
        )
        .unwrap()
        .unwrap();
        assert_eq!(stages, [PairingWindow::Open, PairingWindow::Closing]);
        assert_eq!((slot.slot, slot.wireless_pid.as_str()), (4, "40ab"));
        assert_eq!(slot.name.as_deref(), Some("Mouse"));
        assert!(endpoint.exchanges.is_empty());
    }

    #[test]
    fn refuses_occupied_and_changed_receivers_without_writing() {
        let mut occupied = receiver(sample_inventory(Some(1)));
        let cancel = AtomicBool::new(false);
        assert!(
            pair(
                &mut occupied,
                &|| Ok(()),
                deadline(),
                &cancel,
                |_| unreachable!()
            )
            .unwrap_err()
            .to_string()
            .contains("already has a paired device")
        );
        assert!(occupied.exchanges.is_empty());
        let mut replaced = receiver(sample_inventory(None));
        let changed = || {
            Err(Error::Unavailable(
                "The selected USB receiver changed".into(),
            ))
        };
        assert!(
            pair(
                &mut replaced,
                &changed,
                deadline(),
                &cancel,
                |_| unreachable!()
            )
            .unwrap_err()
            .to_string()
            .contains("receiver changed")
        );
        assert!(replaced.exchanges.is_empty());
    }

    #[test]
    fn cancellation_closes_the_window_and_reports_a_pairing_that_already_completed() {
        for slot in [None, Some(3)] {
            let mut endpoint = receiver(
                sample_inventory(None)
                    .into_iter()
                    .chain([lock(1, Some(0)), lock(2, Some(0))])
                    .chain(sample_inventory(slot)),
            );
            let cancel = AtomicBool::new(false);
            let result = pair(&mut endpoint, &|| Ok(()), deadline(), &cancel, |stage| {
                if stage == PairingWindow::Open {
                    cancel.store(true, Ordering::Relaxed);
                }
            });
            if let Some(slot) = slot {
                assert_eq!(result.unwrap().unwrap().slot, slot);
            } else {
                assert!(result.unwrap().is_none());
            }
            assert!(endpoint.exchanges.is_empty());
        }
    }

    struct PollReceiver<'a> {
        endpoint: Receiver,
        open: bool,
        poll_pending: bool,
        polls: usize,
        interrupt: Option<&'a AtomicBool>,
    }

    impl Transport for PollReceiver<'_> {
        fn send(&mut self, frame: &[u8]) -> Result<()> {
            match frame {
                [0x10, RECEIVER, SET_SHORT, PAIRING, action, 0, _] => self.open = *action == 1,
                [0x10, RECEIVER, GET_SHORT, CONNECTION_STATE, 0, 0, 0] if self.open => {
                    self.poll_pending = true;
                    return Ok(());
                }
                _ => {}
            }
            self.endpoint.send(frame)
        }

        fn receive(&mut self, timeout: Duration) -> Result<Vec<u8>> {
            if std::mem::take(&mut self.poll_pending) {
                self.polls += 1;
                if let Some(interrupt) = self.interrupt {
                    interrupt.store(true, Ordering::Relaxed);
                }
                Ok(vec![0x10, RECEIVER, GET_SHORT, CONNECTION_STATE, 0, 0, 0])
            } else {
                self.endpoint.receive(timeout)
            }
        }
    }

    #[test]
    fn timeout_and_cancellation_during_empty_polling_close_the_window() {
        for interrupt in [false, true] {
            let cancel = AtomicBool::new(false);
            let endpoint = receiver(
                sample_inventory(None)
                    .into_iter()
                    .chain([lock(1, Some(0)), lock(2, Some(0))])
                    .chain(sample_inventory(None)),
            );
            let mut receiver = PollReceiver {
                endpoint,
                open: false,
                poll_pending: false,
                polls: 0,
                interrupt: interrupt.then_some(&cancel),
            };
            let result = pair(&mut receiver, &|| Ok(()), deadline(), &cancel, |_| {});
            if interrupt {
                assert!(result.unwrap().is_none());
            } else {
                assert!(
                    result
                        .unwrap_err()
                        .to_string()
                        .contains("closed without a saved device")
                );
            }
            assert!(receiver.polls >= 1);
            assert!(!receiver.open);
            assert!(receiver.endpoint.exchanges.is_empty());
        }
    }

    #[test]
    fn acknowledgement_loss_never_reports_success_and_rejected_open_writes_nothing_else() {
        for (set_commands, message) in [
            (vec![lock(1, Some(7))], "rejected opening"),
            (
                vec![lock(1, None), lock(2, Some(0))],
                "did not confirm opening",
            ),
            (
                vec![lock(1, Some(0)), count(1), lock(2, None)],
                "did not confirm closing",
            ),
        ] {
            let mut endpoint = receiver(sample_inventory(None).into_iter().chain(set_commands));
            assert!(
                pair(
                    &mut endpoint,
                    &|| Ok(()),
                    deadline(),
                    &AtomicBool::new(false),
                    |_| {}
                )
                .unwrap_err()
                .to_string()
                .contains(message)
            );
            assert!(endpoint.exchanges.is_empty());
        }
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
