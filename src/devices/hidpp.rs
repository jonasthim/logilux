//! HID++2 feature transport. Wire facts and pinned sources: docs/research/device-families.md.
use super::transport::Transport;
use crate::error::{Error, Result};
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

// Avoid known IDs used by G HUB (D), Solaar (B), OpenRGB (7), LGSTrayEx (A).
pub(super) const SOFTWARE_ID: u8 = 0x0c;
pub(super) fn malformed(message: &str) -> Error {
    Error::Protocol(message.into())
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportSupport {
    pub short: bool,
    pub long: bool,
    pub very_long: bool,
}

impl ReportSupport {
    /// Decode HID short items, including global push/pop and split main items.
    /// Only correctly sized input AND output reports on a vendor page qualify.
    pub fn from_descriptor(bytes: &[u8]) -> Self {
        let bits = Self::vendor_report_sizes(bytes, [16, 17, 18]).unwrap_or_default();
        Self {
            short: bits[0] == [48, 48],
            long: bits[1] == [152, 152],
            very_long: bits[2] == [504, 504],
        }
    }

    pub(super) fn vendor_report_64(bytes: &[u8], id: u32) -> bool {
        Self::vendor_report_sizes(bytes, [id]) == Some([[504, 504]])
    }

    fn vendor_report_sizes<const N: usize>(
        bytes: &[u8],
        report_ids: [u32; N],
    ) -> Option<[[u32; 2]; N]> {
        #[derive(Clone, Copy, Default)]
        struct Globals {
            page: u32,
            id: u32,
            size: u32,
            count: u32,
        }
        let mut g = Globals::default();
        let mut stack = Vec::new();
        let mut bits = [[0u32; 2]; N];
        let mut vendor = [[false; 2]; N];
        let mut offset = 0;
        while offset < bytes.len() {
            let tag = bytes[offset];
            offset += 1;
            if tag == 0xfe {
                let length = *bytes.get(offset)? as usize;
                offset = offset.checked_add(2 + length)?;
                if offset > bytes.len() {
                    return None;
                }
                continue;
            }
            let len = match tag & 3 {
                3 => 4,
                n => n as usize,
            };
            let data = bytes.get(offset..offset + len)?;
            offset += len;
            let value = data
                .iter()
                .enumerate()
                .fold(0u32, |v, (i, b)| v | (u32::from(*b) << (8 * i)));
            match tag & 0xfc {
                0x04 => g.page = value,
                0x74 => g.size = value,
                0x94 => g.count = value,
                0x84 => {
                    if value == 0 || value > 255 {
                        return None;
                    }
                    g.id = value;
                }
                0xa4 => {
                    if stack.len() >= 16 {
                        return None;
                    }
                    stack.push(g);
                }
                0xb4 => g = stack.pop()?,
                0x80 | 0x90 => {
                    if let Some(i) = report_ids.iter().position(|id| *id == g.id) {
                        let direction = usize::from(tag & 0xfc == 0x90);
                        vendor[i][direction] |= g.page >= 0xff00;
                        bits[i][direction] =
                            bits[i][direction].checked_add(g.size.checked_mul(g.count)?)?;
                        if bits[i][direction] > 504 {
                            return None;
                        }
                    }
                }
                _ => {}
            }
        }
        for (sizes, vendor_directions) in bits.iter_mut().zip(vendor) {
            if vendor_directions != [true, true] {
                *sizes = [0, 0];
            }
        }
        Some(bits)
    }
    pub fn available(self) -> bool {
        self.short || self.long || self.very_long
    }
    pub fn encode(
        self,
        device: u8,
        feature: u8,
        function: u8,
        swid: u8,
        params: &[u8],
    ) -> Result<Vec<u8>> {
        if function > 15 || !(1..=15).contains(&swid) {
            return Err(malformed("Invalid HID++ function/software ID"));
        }
        let (id, len) = [
            (self.short, 16, 7),
            (self.long, 17, 20),
            (self.very_long, 18, 64),
        ]
        .into_iter()
        .find_map(|(supported, id, len)| {
            (supported && params.len() <= len - 4).then_some((id, len))
        })
        .ok_or_else(|| malformed("No advertised HID++ report can carry this request"))?;
        let mut frame = vec![0; len];
        frame[..4].copy_from_slice(&[id, device, feature, (function << 4) | swid]);
        frame[4..4 + params.len()].copy_from_slice(params);
        Ok(frame)
    }
}

pub fn decode_reply(
    report: &[u8],
    device: u8,
    feature: u8,
    function_swid: u8,
) -> Result<Option<Vec<u8>>> {
    match match_reply(report, device, feature, function_swid)? {
        Reply::Unrelated => Ok(None),
        Reply::Data(data) => Ok(Some(data)),
        Reply::Rejected(error) => Err(error),
    }
}

enum Reply {
    Unrelated,
    Data(Vec<u8>),
    Rejected(Error),
}

fn match_reply(report: &[u8], device: u8, feature: u8, function_swid: u8) -> Result<Reply> {
    let length = match report.first() {
        Some(16) => 7,
        Some(17) => 20,
        Some(18) => 64,
        _ => return Ok(Reply::Unrelated),
    };
    if report.get(1) != Some(&device) {
        return Ok(Reply::Unrelated);
    }
    if report.len() != length {
        return Err(malformed("Truncated or oversized HID++ reply"));
    }
    if matches!(report[2], 0xff | 0x8f) {
        if report[3] == feature && report[4] == function_swid {
            let code = report[5];
            let error = if report[2] == 0xff {
                Error::HidppRejected {
                    feature,
                    function: function_swid,
                    code,
                }
            } else {
                malformed(&format!(
                    "HID++ feature {feature:02x} function {function_swid:02x} rejected: error {code:02x}"
                ))
            };
            return Ok(Reply::Rejected(error));
        }
        return Ok(Reply::Unrelated);
    }
    if report[2] != feature || report[3] != function_swid {
        return Ok(Reply::Unrelated);
    }
    Ok(Reply::Data(report[4..].to_vec()))
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Feature {
    pub index: u8,
    pub version: u8,
}

pub struct Hidpp<T: Transport> {
    pub(super) transport: T,
    pub(super) device: u8,
    pub(super) reports: ReportSupport,
    healthy: bool,
    pub(super) bluetooth: bool,
    operation_deadline: Option<Instant>,
    software_id: u8,
    sent: u64,
    pub protocol_version: (u8, u8),
}
impl<T: Transport> Hidpp<T> {
    pub fn connect(transport: T, device: u8, reports: ReportSupport) -> Result<Self> {
        Self::connect_bus(transport, device, reports, false, None)
    }
    pub fn connect_bluetooth(transport: T, reports: ReportSupport) -> Result<Self> {
        Self::connect_bus(transport, 255, reports, true, None)
    }
    #[doc(hidden)]
    pub fn connect_with_software_id(
        transport: T,
        device: u8,
        reports: ReportSupport,
        operation_deadline: Option<Instant>,
        software_id: u8,
    ) -> Result<Self> {
        Self::connect_bus_with_id(
            transport,
            device,
            reports,
            false,
            operation_deadline,
            software_id,
        )
    }

    pub(super) fn connect_bus(
        transport: T,
        device: u8,
        reports: ReportSupport,
        bluetooth: bool,
        operation_deadline: Option<Instant>,
    ) -> Result<Self> {
        Self::connect_bus_with_id(
            transport,
            device,
            reports,
            bluetooth,
            operation_deadline,
            SOFTWARE_ID,
        )
    }

    pub(super) fn connect_bus_with_id(
        transport: T,
        device: u8,
        reports: ReportSupport,
        bluetooth: bool,
        operation_deadline: Option<Instant>,
        software_id: u8,
    ) -> Result<Self> {
        Self::connect_bus_with_reply_status(
            transport,
            device,
            reports,
            bluetooth,
            operation_deadline,
            software_id,
        )
        .map_err(|(error, _)| error)
    }

    pub(super) fn connect_bus_with_reply_status(
        transport: T,
        device: u8,
        reports: ReportSupport,
        bluetooth: bool,
        operation_deadline: Option<Instant>,
        software_id: u8,
    ) -> std::result::Result<Self, (Error, bool)> {
        if !(1..=15).contains(&software_id) {
            return Err((malformed("Invalid HID++ software ID"), false));
        }
        // Modern receiver announcements identify the child address as a full
        // byte. The legacy discovery scan still uses addresses 1 through 6.
        if device == 0 {
            return Err((malformed("Invalid HID++ endpoint"), false));
        }
        let mut client = Self {
            transport,
            device,
            reports,
            healthy: true,
            bluetooth,
            operation_deadline,
            software_id,
            sent: 0,
            protocol_version: (0, 0),
        };
        let challenge = uuid::Uuid::new_v4().as_bytes()[0];
        let reply = client
            .transaction(
                0,
                1,
                &[0, 0, challenge],
                |data| data.get(2) == Some(&challenge),
                |_| {},
            )
            .map_err(|error| (error, !client.is_healthy()))?;
        if reply[0] < 2 {
            return Err((
                Error::Unavailable("Endpoint does not speak HID++2".into()),
                false,
            ));
        }
        client.protocol_version = (reply[0], reply[1]);
        Ok(client)
    }
    pub fn request(&mut self, feature: u8, function: u8, params: &[u8]) -> Result<Vec<u8>> {
        self.transaction(feature, function, params, |_| true, |_| {})
    }

    pub(super) fn request_echo(
        &mut self,
        feature: u8,
        function: u8,
        params: &[u8],
    ) -> Result<Vec<u8>> {
        self.transaction(
            feature,
            function,
            params,
            |data| data.starts_with(params),
            |_| {},
        )
    }

    pub(super) fn request_echo_observing(
        &mut self,
        feature: u8,
        function: u8,
        params: &[u8],
        observe: impl FnMut(&[u8]),
    ) -> Result<Vec<u8>> {
        self.transaction(
            feature,
            function,
            params,
            |data| data.starts_with(params),
            observe,
        )
    }

    /// Observe notifications arriving before and shortly after a successful request.
    /// A quiet receive or the observation deadline ends collection without failing the session.
    pub(super) fn observe_request(
        &mut self,
        feature: u8,
        function: u8,
        duration: Duration,
        mut observe: impl FnMut(&[u8]),
    ) -> Result<()> {
        self.transaction(feature, function, &[], |_| true, &mut observe)?;
        let deadline = Instant::now() + duration;
        let deadline = self
            .operation_deadline
            .map_or(deadline, |operation| operation.min(deadline));
        for _ in 0..256 {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                break;
            }
            match self.transport.receive(remaining) {
                Ok(report) => observe(&report),
                Err(Error::Timeout) => break,
                Err(error) => return Err(error),
            }
        }
        Ok(())
    }

    pub(super) fn sent_commands(&self) -> u64 {
        self.sent
    }

    fn transaction(
        &mut self,
        feature: u8,
        function: u8,
        params: &[u8],
        matches_payload: impl Fn(&[u8]) -> bool,
        mut observe: impl FnMut(&[u8]),
    ) -> Result<Vec<u8>> {
        if !self.healthy {
            return Err(malformed(
                "HID++ session failed; reconnect before another command",
            ));
        }
        // Validate before sending; transport failures cannot be retried on this handle.
        let frame =
            self.reports
                .encode(self.device, feature, function, self.software_id, params)?;
        let deadline = Instant::now() + Duration::from_millis(350);
        let deadline = self
            .operation_deadline
            .map_or(deadline, |operation| operation.min(deadline));
        if Instant::now() >= deadline {
            return Err(Error::Timeout);
        }
        let mut matched_rejection = false;
        let result = (|| {
            self.sent = self.sent.wrapping_add(1);
            self.transport.send(&frame)?;
            for _ in 0..256 {
                let remaining = deadline.saturating_duration_since(Instant::now());
                if remaining.is_zero() {
                    return Err(Error::Timeout);
                }
                let report = self.transport.receive(remaining)?;
                if Instant::now() >= deadline {
                    return Err(Error::Timeout);
                }
                match match_reply(
                    &report,
                    if self.bluetooth && self.device == 255 && report.get(1) == Some(&0) {
                        0
                    } else {
                        self.device
                    },
                    feature,
                    (function << 4) | self.software_id,
                )? {
                    Reply::Data(data) if matches_payload(&data) => {
                        return Ok(data);
                    }
                    Reply::Rejected(error) => {
                        matched_rejection = true;
                        return Err(error);
                    }
                    Reply::Unrelated => observe(&report),
                    _ => {}
                }
            }
            Err(Error::Timeout)
        })();
        if result.is_err() && !matched_rejection {
            self.healthy = false;
        }
        result
    }
    pub(super) fn set_operation_deadline(&mut self, deadline: Option<Instant>) {
        self.operation_deadline = deadline;
    }

    pub(super) fn software_id(&self) -> u8 {
        self.software_id
    }

    pub fn is_healthy(&self) -> bool {
        self.healthy
    }
    pub fn feature(&mut self, id: u16) -> Result<Option<Feature>> {
        let reply = self.request(0, 0, &id.to_be_bytes())?;
        Ok((reply[0] != 0).then_some(Feature {
            index: reply[0],
            version: reply[2],
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct PingFixture {
        writes: usize,
        reply: Option<Vec<u8>>,
        expire_reply: bool,
        send_delay: Duration,
    }

    impl Transport for PingFixture {
        fn send(&mut self, frame: &[u8]) -> Result<()> {
            self.writes += 1;
            std::thread::sleep(self.send_delay);
            self.reply = Some(vec![16, 255, frame[2], frame[3], 2, 0, frame[6]]);
            Ok(())
        }

        fn receive(&mut self, timeout: Duration) -> Result<Vec<u8>> {
            if self.expire_reply {
                std::thread::sleep(timeout);
            }
            self.reply.take().ok_or(Error::Timeout)
        }
    }

    fn reports() -> ReportSupport {
        ReportSupport {
            short: true,
            long: true,
            very_long: false,
        }
    }

    #[test]
    fn expired_operation_sends_no_ping() {
        struct MustNotWrite;
        impl Transport for MustNotWrite {
            fn send(&mut self, _: &[u8]) -> Result<()> {
                panic!("expired operation reached the transport");
            }
            fn receive(&mut self, _: Duration) -> Result<Vec<u8>> {
                panic!("expired operation attempted to receive");
            }
        }
        assert!(matches!(
            Hidpp::connect_bus(MustNotWrite, 255, reports(), false, Some(Instant::now())),
            Err(Error::Timeout)
        ));
    }

    #[test]
    fn presend_expiry_keeps_the_session_for_recovery() {
        let mut client = Hidpp::connect(PingFixture::default(), 255, reports()).unwrap();
        client.set_operation_deadline(Some(Instant::now()));
        assert!(matches!(client.request(2, 0, &[]), Err(Error::Timeout)));
        assert!(client.is_healthy());
        assert_eq!(client.transport.writes, 1);

        client.set_operation_deadline(Some(Instant::now() + Duration::from_secs(1)));
        assert!(client.request(2, 0, &[]).is_ok());
        assert_eq!(client.transport.writes, 2);
    }

    #[test]
    fn stalled_send_discards_the_late_reply_and_fences_the_handle() {
        let mut client = Hidpp::connect(PingFixture::default(), 255, reports()).unwrap();
        client.transport.send_delay = Duration::from_millis(100);
        client.set_operation_deadline(Some(Instant::now() + Duration::from_millis(50)));
        assert!(matches!(client.request(2, 0, &[]), Err(Error::Timeout)));
        assert!(
            client.transport.reply.is_some(),
            "no reply is consumed after the blocked send"
        );
        assert!(!client.is_healthy());
        assert!(client.request(3, 0, &[]).is_err());
        assert_eq!(client.transport.writes, 2);
    }

    #[test]
    fn late_reply_fails_the_session_and_no_further_commands_are_sent() {
        let mut client = Hidpp::connect(PingFixture::default(), 255, reports()).unwrap();
        client.transport.expire_reply = true;
        client.operation_deadline = Some(Instant::now() + Duration::from_millis(100));
        assert!(matches!(client.request(2, 0, &[]), Err(Error::Timeout)));
        assert!(!client.is_healthy());
        assert!(client.request(3, 0, &[]).is_err());
        assert_eq!(client.transport.writes, 2);
    }
}
