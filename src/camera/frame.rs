//! Bounded preview packets shared by the capture helper, service and desktop.
use crate::error::{Error, Result};
use std::io::{Read, Write};
use uuid::Uuid;

pub const HEADER_BYTES: usize = 44;
pub const MAX_WIDTH: u32 = 1920;
pub const MAX_HEIGHT: u32 = 1080;
pub const MAX_RGB_BYTES: usize = 1920 * 1080 * 3;
pub const MAX_ERROR_BYTES: usize = 4096;
const MAGIC: &[u8; 4] = b"LPVX";
const VERSION: u16 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    ToProducer,
    ToConsumer,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RgbFrame {
    pub session_id: Uuid,
    pub sequence: u64,
    pub width: u32,
    pub height: u32,
    pub rgb: Vec<u8>,
}
impl RgbFrame {
    pub fn new(
        session_id: Uuid,
        sequence: u64,
        width: u32,
        height: u32,
        rgb: Vec<u8>,
    ) -> Result<Self> {
        let frame = Self {
            session_id,
            sequence,
            width,
            height,
            rgb,
        };
        frame.validate()?;
        Ok(frame)
    }
    fn validate(&self) -> Result<()> {
        valid_session(self.session_id)?;
        if self.sequence == 0 || rgb_length(self.width, self.height)? != self.rgb.len() {
            return Err(invalid("Invalid preview frame sequence or pixel length"));
        }
        Ok(())
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PreviewPacket {
    Hello(Uuid),
    Frame(RgbFrame),
    Stop(Uuid),
    Stopped(Uuid),
    Error { session_id: Uuid, message: String },
}
fn invalid(message: &str) -> Error {
    Error::Protocol(message.into())
}
fn valid_session(session: Uuid) -> Result<()> {
    if session.is_nil() {
        Err(invalid("Preview session must have an identity"))
    } else {
        Ok(())
    }
}
fn rgb_length(width: u32, height: u32) -> Result<usize> {
    if width == 0 || height == 0 || width > MAX_WIDTH || height > MAX_HEIGHT {
        return Err(invalid("Preview dimensions exceed supported bounds"));
    }
    let length = usize::try_from(width)
        .ok()
        .and_then(|w| usize::try_from(height).ok().and_then(|h| w.checked_mul(h)))
        .and_then(|pixels| pixels.checked_mul(3))
        .filter(|length| *length <= MAX_RGB_BYTES)
        .ok_or_else(|| invalid("Preview pixel length exceeds supported bounds"))?;
    Ok(length)
}

pub fn write_packet(writer: &mut impl Write, packet: &PreviewPacket) -> Result<()> {
    let (kind, session, sequence, width, height, payload): (u16, Uuid, u64, u32, u32, &[u8]) =
        match packet {
            PreviewPacket::Hello(id) => (1, *id, 0, 0, 0, &[]),
            PreviewPacket::Frame(frame) => {
                frame.validate()?;
                (
                    2,
                    frame.session_id,
                    frame.sequence,
                    frame.width,
                    frame.height,
                    &frame.rgb,
                )
            }
            PreviewPacket::Stop(id) => (3, *id, 0, 0, 0, &[]),
            PreviewPacket::Stopped(id) => (4, *id, 0, 0, 0, &[]),
            PreviewPacket::Error {
                session_id,
                message,
            } => {
                if message.is_empty() || message.len() > MAX_ERROR_BYTES {
                    return Err(invalid("Preview error message exceeds supported bounds"));
                }
                (5, *session_id, 0, 0, 0, message.as_bytes())
            }
        };
    valid_session(session)?;
    let mut header = [0; HEADER_BYTES];
    header[..4].copy_from_slice(MAGIC);
    header[4..6].copy_from_slice(&VERSION.to_le_bytes());
    header[6..8].copy_from_slice(&kind.to_le_bytes());
    header[8..24].copy_from_slice(session.as_bytes());
    header[24..32].copy_from_slice(&sequence.to_le_bytes());
    header[32..36].copy_from_slice(&width.to_le_bytes());
    header[36..40].copy_from_slice(&height.to_le_bytes());
    header[40..44].copy_from_slice(&(payload.len() as u32).to_le_bytes());
    writer.write_all(&header)?;
    writer.write_all(payload)?;
    Ok(())
}

/// Socket owners supply deadlines/cancellation; this parser never allocates for
/// an invalid header and confirms sequence only after a complete valid payload.
pub fn read_packet(
    reader: &mut impl Read,
    expected_session: Uuid,
    direction: Direction,
    last_sequence: &mut u64,
) -> Result<PreviewPacket> {
    valid_session(expected_session)?;
    let mut header = [0; HEADER_BYTES];
    reader.read_exact(&mut header)?;
    let u16_at = |offset| u16::from_le_bytes([header[offset], header[offset + 1]]);
    let u32_at = |offset| {
        u32::from_le_bytes(
            header[offset..offset + 4]
                .try_into()
                .expect("Fixed preview header field"),
        )
    };
    if &header[..4] != MAGIC || u16_at(4) != VERSION {
        return Err(invalid("Unrecognized preview packet protocol"));
    }
    let session =
        Uuid::from_slice(&header[8..24]).map_err(|_| invalid("Invalid preview session"))?;
    if session != expected_session {
        return Err(invalid("Preview packet belongs to another session"));
    }
    let kind = u16_at(6);
    let allowed = match direction {
        Direction::ToProducer => matches!(kind, 1 | 3),
        Direction::ToConsumer => matches!(kind, 2 | 4 | 5),
    };
    if !allowed {
        return Err(invalid("Unexpected preview packet kind or direction"));
    }
    let sequence = u64::from_le_bytes(
        header[24..32]
            .try_into()
            .expect("Fixed preview sequence field"),
    );
    let width = u32_at(32);
    let height = u32_at(36);
    let length = u32_at(40) as usize;
    if kind == 2 {
        if sequence == 0 || sequence <= *last_sequence || length != rgb_length(width, height)? {
            return Err(invalid("Invalid preview frame sequence or payload length"));
        }
    } else if sequence != 0
        || width != 0
        || height != 0
        || (kind == 5 && (length == 0 || length > MAX_ERROR_BYTES))
        || (kind != 5 && length != 0)
    {
        return Err(invalid("Invalid preview control packet fields"));
    }
    let mut payload = Vec::new();
    payload
        .try_reserve_exact(length)
        .map_err(|_| Error::Unavailable("Cannot allocate preview packet buffer".into()))?;
    payload.resize(length, 0);
    reader.read_exact(&mut payload)?;
    Ok(match kind {
        1 => PreviewPacket::Hello(session),
        2 => {
            let frame = RgbFrame::new(session, sequence, width, height, payload)?;
            *last_sequence = sequence;
            PreviewPacket::Frame(frame)
        }
        3 => PreviewPacket::Stop(session),
        4 => PreviewPacket::Stopped(session),
        5 => PreviewPacket::Error {
            session_id: session,
            message: String::from_utf8(payload)
                .map_err(|_| invalid("Preview error is not UTF-8"))?,
        },
        _ => unreachable!("Validated preview packet kind"),
    })
}
