//! HID++2 feature transport. Wire facts and pinned sources: docs/research/device-families.md.
use super::transport::Transport;
use crate::error::{Error, Result};
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

// Avoid known IDs used by G HUB (D), Solaar (B), OpenRGB (7), LGSTrayEx (A).
const SOFTWARE_ID: u8 = 0x0c;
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
        #[derive(Clone, Copy, Default)]
        struct Globals {
            page: u32,
            id: u32,
            size: u32,
            count: u32,
        }
        fn parse(bytes: &[u8]) -> Option<ReportSupport> {
            let mut g = Globals::default();
            let mut stack = Vec::new();
            let mut bits = [[0u32; 2]; 3];
            let mut vendor = [[false; 2]; 3];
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
                        if let Some(i) = [16, 17, 18].iter().position(|id| *id == g.id) {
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
            Some(ReportSupport {
                short: bits[0] == [48, 48] && vendor[0] == [true, true],
                long: bits[1] == [152, 152] && vendor[1] == [true, true],
                very_long: bits[2] == [504, 504] && vendor[2] == [true, true],
            })
        }
        parse(bytes).unwrap_or_default()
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
    let length = match report.first() {
        Some(16) => 7,
        Some(17) => 20,
        Some(18) => 64,
        _ => return Ok(None),
    };
    if report.get(1) != Some(&device) {
        return Ok(None);
    }
    if report.len() != length {
        return Err(malformed("Truncated or oversized HID++ reply"));
    }
    if matches!(report[2], 0xff | 0x8f) {
        if report[3] == feature && report[4] == function_swid {
            return Err(malformed(&format!(
                "HID++ feature {feature:02x} function {function_swid:02x} rejected: error {:02x}",
                report[5]
            )));
        }
        return Ok(None);
    }
    if report[2] != feature || report[3] != function_swid {
        return Ok(None);
    }
    Ok(Some(report[4..].to_vec()))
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
    bluetooth: bool,
    pub protocol_version: (u8, u8),
}
impl<T: Transport> Hidpp<T> {
    pub fn connect(transport: T, device: u8, reports: ReportSupport) -> Result<Self> {
        Self::connect_bus(transport, device, reports, false)
    }
    pub fn connect_bluetooth(transport: T, reports: ReportSupport) -> Result<Self> {
        Self::connect_bus(transport, 255, reports, true)
    }
    fn connect_bus(
        transport: T,
        device: u8,
        reports: ReportSupport,
        bluetooth: bool,
    ) -> Result<Self> {
        if device != 0xff && !(1..=6).contains(&device) {
            return Err(malformed("Invalid HID++ endpoint"));
        }
        let mut client = Self {
            transport,
            device,
            reports,
            healthy: true,
            bluetooth,
            protocol_version: (0, 0),
        };
        let challenge = uuid::Uuid::new_v4().as_bytes()[0];
        let reply = client.transaction(0, 1, &[0, 0, challenge], Some(challenge))?;
        if reply[0] < 2 {
            return Err(Error::Unavailable("Endpoint does not speak HID++2".into()));
        }
        client.protocol_version = (reply[0], reply[1]);
        Ok(client)
    }
    pub fn request(&mut self, feature: u8, function: u8, params: &[u8]) -> Result<Vec<u8>> {
        self.transaction(feature, function, params, None)
    }
    fn transaction(
        &mut self,
        feature: u8,
        function: u8,
        params: &[u8],
        challenge: Option<u8>,
    ) -> Result<Vec<u8>> {
        if !self.healthy {
            return Err(malformed(
                "HID++ session failed; reconnect before another command",
            ));
        }
        // Validate before sending; transport failures cannot be retried on this handle.
        let frame = self
            .reports
            .encode(self.device, feature, function, SOFTWARE_ID, params)?;
        let result = (|| {
            self.transport.send(&frame)?;
            let deadline = Instant::now() + Duration::from_millis(350);
            for _ in 0..256 {
                let remaining = deadline.saturating_duration_since(Instant::now());
                if remaining.is_zero() {
                    return Err(Error::Timeout);
                }
                let report = self.transport.receive(remaining)?;
                if let Some(reply) = decode_reply(
                    &report,
                    if self.bluetooth && self.device == 255 && report.get(1) == Some(&0) {
                        0
                    } else {
                        self.device
                    },
                    feature,
                    (function << 4) | SOFTWARE_ID,
                )? && challenge.is_none_or(|n| reply.get(2) == Some(&n))
                {
                    return Ok(reply);
                }
            }
            Err(Error::Timeout)
        })();
        if result.is_err() {
            self.healthy = false;
        }
        result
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
