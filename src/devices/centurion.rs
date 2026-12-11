//! Centurion framing reconstructed from public protocol references; see docs/research.
use super::transport::{Hidraw, Transport};
use crate::error::{Error, Result};
use serde::{Deserialize, Serialize};
use std::{
    path::Path,
    time::{Duration, Instant},
};
const SOFTWARE_ID: u8 = 0x0d;
const REQUEST_TIMEOUT: Duration = Duration::from_millis(600);
fn protocol(message: &str) -> Error {
    Error::Protocol(message.into())
}
fn frame(payload: &[u8], flags: u8) -> Result<[u8; 64]> {
    if payload.len() > 60 {
        return Err(protocol("Centurion frame is too large"));
    }
    let mut report = [0; 64];
    report[0] = 0x51;
    report[1] = (payload.len() + 1) as u8;
    report[2] = flags;
    report[3..3 + payload.len()].copy_from_slice(payload);
    Ok(report)
}
fn payload(report: &[u8]) -> Result<Option<&[u8]>> {
    if report.first() != Some(&0x51) {
        return Ok(None);
    }
    if report.len() < 3 || report[1] == 0 || report[1] > 61 {
        return Err(protocol("Malformed Centurion report length"));
    }
    let length = report[1] as usize - 1;
    if report.len() < 3 + length {
        return Err(protocol("Truncated Centurion report"));
    }
    if report[2] != 0 {
        return Err(protocol(
            "Fragmented input requires a supported response decoder",
        ));
    }
    Ok(Some(&report[3..3 + length]))
}
pub fn encode_bridge(
    bridge: u8,
    feature: u8,
    function: u8,
    swid: u8,
    params: &[u8],
) -> Result<Vec<[u8; 64]>> {
    if function > 15 || !(1..=15).contains(&swid) || params.len() > 4092 {
        return Err(protocol("Invalid Centurion message fields"));
    }
    let mut inner = vec![0, feature, (function << 4) | swid];
    inner.extend_from_slice(params);
    let mut frames = Vec::new();
    let mut offset = 0;
    let mut index = 0;
    while offset < inner.len() {
        let capacity = if index == 0 { 56 } else { 60 };
        let count = capacity.min(inner.len() - offset);
        let more = offset + count < inner.len();
        let mut part = Vec::new();
        if index == 0 {
            part.extend_from_slice(&[
                bridge,
                0x10 | swid,
                ((inner.len() >> 8) & 15) as u8,
                inner.len() as u8,
            ]);
        }
        part.extend_from_slice(&inner[offset..offset + count]);
        frames.push(frame(&part, ((index as u8) << 1) | u8::from(more))?);
        offset += count;
        index += 1;
    }
    Ok(frames)
}
enum BridgeReply {
    Unrelated,
    Rejected(u8),
    Data(Vec<u8>),
}

fn receiver_rejection(code: u8) -> Error {
    Error::Protocol(format!(
        "Receiver rejected the Centurion bridge request (error {code:02x})"
    ))
}

pub fn parse_bridge(report: &[u8], bridge: u8, feature: u8, fn_sw: u8) -> Result<Option<Vec<u8>>> {
    match decode_bridge_reply(report, bridge, feature, fn_sw)? {
        BridgeReply::Unrelated => Ok(None),
        BridgeReply::Rejected(code) => Err(receiver_rejection(code)),
        BridgeReply::Data(bytes) => Ok(Some(bytes)),
    }
}

fn decode_bridge_reply(report: &[u8], bridge: u8, feature: u8, fn_sw: u8) -> Result<BridgeReply> {
    let Some(p) = payload(report)? else {
        return Ok(BridgeReply::Unrelated);
    };
    if let [0xff, rejected_bridge, send, code, ..] = p
        && *rejected_bridge == bridge
        && *send == (0x10 | (fn_sw & 0x0f))
    {
        return Ok(BridgeReply::Rejected(*code));
    }
    if p.len() < 2 || p[0] != bridge || p[1] != 0x10 {
        return Ok(BridgeReply::Unrelated);
    }
    if p.len() < 7 {
        return Err(protocol("Truncated bridge response"));
    }
    let count = (((p[2] & 15) as usize) << 8) | p[3] as usize;
    if p[2] & 0xf0 != 0 || count != p.len() - 4 {
        return Err(protocol("Invalid bridge inner message length or device"));
    }
    let inner = &p[4..];
    if inner[0] != 0 {
        return Ok(BridgeReply::Unrelated);
    }
    if inner[1] == 0xff && inner.len() >= 5 && inner[2] == feature && inner[3] == fn_sw {
        return Err(Error::Protocol(format!(
            "Device rejected feature {feature:02x}: error {:02x}",
            inner[4]
        )));
    }
    if inner[1] != feature || inner[2] != fn_sw {
        return Ok(BridgeReply::Unrelated);
    }
    Ok(BridgeReply::Data(inner[3..].to_vec()))
}
#[derive(Clone, Copy, Debug)]
pub struct Feature {
    pub index: u8,
    pub version: u8,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HeadsetState {
    pub battery: u8,
    pub charging: bool,
    pub sidetone: Option<u8>,
    pub sleep_minutes: Option<u16>,
    pub diagnostics: Vec<String>,
    pub onboard_eq: Option<[EqBand; 5]>,
}
pub struct Centurion<T: Transport> {
    transport: T,
    bridge: u8,
    healthy: bool,
}
impl Centurion<Hidraw> {
    pub fn open(path: &Path) -> Result<Self> {
        Self::connect(Hidraw::open(path)?)
    }
}
impl<T: Transport> Centurion<T> {
    pub fn connect(mut transport: T) -> Result<Self> {
        let mut params = vec![0, SOFTWARE_ID];
        params.extend_from_slice(&[0, 3]);
        transport.send(&frame(&params, 0)?)?;
        let response = Self::wait_direct(
            &mut transport,
            0,
            SOFTWARE_ID,
            Instant::now() + REQUEST_TIMEOUT,
        )?;
        if response.len() < 3 || response[0] == 0 {
            return Err(Error::Unavailable(
                "Centurion bridge feature is unavailable".into(),
            ));
        }
        Ok(Self {
            transport,
            bridge: response[0],
            healthy: true,
        })
    }
    fn wait_direct(
        transport: &mut T,
        feature: u8,
        fn_sw: u8,
        deadline: Instant,
    ) -> Result<Vec<u8>> {
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(Error::Timeout);
            }
            let report = transport.receive(remaining)?;
            let Some(p) = payload(&report)? else {
                continue;
            };
            if p.len() >= 4 && p[0] == 0xff && p[1] == feature && p[2] == fn_sw {
                return Err(protocol("Receiver rejected the Centurion request"));
            }
            if p.len() >= 2 && p[0] == feature && p[1] == fn_sw {
                return Ok(p[2..].to_vec());
            }
        }
    }
    pub fn request(&mut self, feature: u8, function: u8, params: &[u8]) -> Result<Vec<u8>> {
        if !self.healthy {
            return Err(protocol(
                "HID session failed; reconnect before sending another command",
            ));
        }
        let result = self.request_inner(feature, function, params);
        if result.is_err() {
            self.healthy = false;
        }
        result
    }
    fn request_inner(&mut self, feature: u8, function: u8, params: &[u8]) -> Result<Vec<u8>> {
        let deadline = Instant::now() + REQUEST_TIMEOUT;
        for report in encode_bridge(self.bridge, feature, function, SOFTWARE_ID, params)? {
            self.transport.send(&report)?;
        }
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(Error::Timeout);
            }
            let report = self.transport.receive(remaining)?;
            match decode_bridge_reply(&report, self.bridge, feature, (function << 4) | SOFTWARE_ID)?
            {
                BridgeReply::Unrelated => {}
                BridgeReply::Data(reply) => return Ok(reply),
                BridgeReply::Rejected(code) => {
                    if let Ok(true) = self.receiver_is_disconnected(deadline) {
                        return Err(Error::Unavailable(
                            "Headset is powered off or not connected".into(),
                        ));
                    }
                    return Err(receiver_rejection(code));
                }
            }
        }
    }
    fn receiver_is_disconnected(&mut self, deadline: Instant) -> Result<bool> {
        if Instant::now() >= deadline {
            return Err(Error::Timeout);
        }
        // The direct status function uses a different response header from a bridge
        // acknowledgement or result. Never send another command to the headset here.
        self.transport
            .send(&frame(&[self.bridge, SOFTWARE_ID], 0)?)?;
        let status = Self::wait_direct(&mut self.transport, self.bridge, SOFTWARE_ID, deadline)?;
        Ok(matches!(status.as_slice(), [_, _, 0, 0, ..]))
    }
    pub fn feature(&mut self, id: u16) -> Result<Feature> {
        let data = self.request(0, 0, &id.to_be_bytes())?;
        if data.len() < 3 {
            return Err(protocol("Incomplete feature discovery reply"));
        }
        if data[0] == 0 {
            return Err(Error::Unavailable(format!(
                "Headset feature {id:04x} is not available"
            )));
        }
        Ok(Feature {
            index: data[0],
            version: data[2],
        })
    }
    fn sidetone_raw(&mut self) -> Result<(Feature, Vec<u8>, u16)> {
        let feature = self.feature(0x0604)?;
        let data = self.request(feature.index, 0, &[])?;
        let required = if feature.version <= 1 { 3 } else { 4 };
        if data.len() < required || data[0] == 0 {
            return Err(protocol("Incomplete sidetone reply"));
        }
        let steps = if feature.version <= 1 {
            101
        } else {
            let settings = self.request(feature.index, 2, &[])?;
            if settings.len() < 3 || settings[2] < 2 {
                return Err(protocol("Invalid sidetone gain steps"));
            }
            u16::from(settings[2])
        };
        Ok((feature, data, steps))
    }
    pub fn sidetone(&mut self) -> Result<u8> {
        let (f, data, steps) = self.sidetone_raw()?;
        let index = if f.version <= 1 { 2 } else { 3 };
        if u16::from(data[index]) >= steps {
            return Err(protocol("Sidetone value is outside its advertised range"));
        }
        Ok(((u16::from(data[index]) * 100 + (steps - 1) / 2) / (steps - 1)) as u8)
    }
    pub fn sleep_minutes(&mut self) -> Result<u16> {
        let f = self.feature(0x0108)?;
        let data = self.request(f.index, 0, &[])?;
        let index = if f.version == 3 { 1 } else { 0 };
        let required = if f.version >= 4 { 3 } else { index + 1 };
        if data.len() < required {
            return Err(protocol("Incomplete sleep timer reply"));
        }
        Ok(u16::from(data[index]))
    }
    pub fn state(&mut self) -> Result<HeadsetState> {
        let f = self.feature(0x0104)?;
        let battery = self.request(f.index, 0, &[])?;
        if battery.len() < 3 || battery[0] > 100 {
            return Err(protocol("Invalid headset battery reply"));
        }
        let mut diagnostics = Vec::new();
        let sidetone = match self.sidetone() {
            Ok(value) => Some(value),
            Err(e) => {
                diagnostics.push(e.to_string());
                None
            }
        };
        let sleep_minutes = match self.sleep_minutes() {
            Ok(value) => Some(value),
            Err(e) => {
                diagnostics.push(e.to_string());
                None
            }
        };
        let onboard_eq = match self.equalizer() {
            Ok(value) => Some(value),
            Err(e) => {
                diagnostics.push(e.to_string());
                None
            }
        };
        Ok(HeadsetState {
            battery: battery[0],
            charging: matches!(battery[2], 1..=3),
            sidetone,
            sleep_minutes,
            diagnostics,
            onboard_eq,
        })
    }
    pub fn equalizer(&mut self) -> Result<[EqBand; 5]> {
        let feature = self.feature(0x0636)?;
        if feature.version != 1 {
            return Err(protocol("Unsupported onboard EQ version"));
        }
        let info = self.request(feature.index, 0, &[])?;
        if info.len() < 5 || info[0] & 0x80 == 0 || info[4] != 5 {
            return Err(protocol(
                "This headset does not advertise the supported five-band hardware EQ",
            ));
        }
        // G HUB's live EQ route reads with 0x80 and writes with 0x00.
        // The reply's first byte is not the request selector.
        parse_eq_bands(&self.request(feature.index, 1, &[0x80])?)
    }
    pub fn set_equalizer(&mut self, gains: [i8; 5]) -> Result<()> {
        let mut bands = self.equalizer()?;
        for (band, gain) in bands.iter_mut().zip(gains) {
            band.gain = gain;
        }
        let parameters = eq_parameters(&bands)?;
        let feature = self.feature(0x0636)?;
        self.request(feature.index, 2, &parameters)?;
        if self.equalizer()? != bands {
            return Err(protocol(
                "Onboard EQ readback did not match the requested bands",
            ));
        }
        Ok(())
    }
    pub fn set_sidetone(&mut self, percent: u8) -> Result<()> {
        if percent > 100 {
            return Err(protocol("Sidetone must be between 0 and 100"));
        }
        let (f, data, steps) = self.sidetone_raw()?;
        let level = (((steps - 1) * u16::from(percent) + 50) / 100) as u8;
        let params = if f.version <= 1 {
            vec![data[1], level]
        } else {
            vec![data[1], 0xff, level]
        };
        self.request(f.index, 1, &params)?;
        let (_, readback, _) = self.sidetone_raw()?;
        let index = if f.version <= 1 { 2 } else { 3 };
        if readback[index] != level {
            return Err(protocol(
                "Sidetone readback did not match the requested setting",
            ));
        }
        Ok(())
    }
    pub fn set_sleep_minutes(&mut self, minutes: u16) -> Result<()> {
        if minutes > 60 {
            return Err(protocol("Sleep timer must be between 0 and 60 minutes"));
        }
        let f = self.feature(0x0108)?;
        let mut data = self.request(f.index, 0, &[])?;
        let index = if f.version == 3 { 1 } else { 0 };
        let required = if f.version >= 4 { 3 } else { index + 1 };
        if data.len() < required {
            return Err(protocol("Incomplete sleep timer reply"));
        }
        data[index] = minutes as u8;
        self.request(f.index, 1, &data)?;
        if self.sleep_minutes()? != minutes {
            return Err(protocol("Sleep timer readback did not match"));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
pub struct EqBand {
    pub frequency: u16,
    pub gain: i8,
    pub q: u8,
}
/// OnboardEQ0636 v1 five-band payload; see docs/research/protocols.md.
/// Matches pinned public reference vectors, not a vendor/acoustic measurement.
pub fn eq_parameters(bands: &[EqBand; 5]) -> Result<Vec<u8>> {
    if bands
        .iter()
        .any(|b| b.frequency == 0 || b.frequency >= 8000 || !(-12..=12).contains(&b.gain))
    {
        return Err(protocol(
            "EQ requires frequencies below 8 kHz and gains from -12 to +12 dB",
        ));
    }
    let mut result = vec![0, 5]; // active parameters; never the flash slot
    for band in bands {
        result.extend_from_slice(&band.frequency.to_be_bytes());
        result.extend_from_slice(&[band.gain as u8, band.q]);
    }
    result.extend_from_slice(&[5, 0x5a, 0xe3, 0, 3, 0x0e, 0, 2, 0, 0, 0]);
    fn fixed(output: &mut Vec<u8>, value: f64, fraction_bits: i32) {
        let quantized = (value * 2f64.powi(fraction_bits))
            .round()
            .clamp(i32::MIN as f64, i32::MAX as f64) as i32
            & !0xff;
        output.extend_from_slice(&((quantized as u32 >> 16) as u16).to_le_bytes());
        output.extend_from_slice(&(quantized as u16).to_le_bytes());
    }
    for (kind, rate) in [(1, 48000.), (2, 16000.)] {
        let mut coefficients = Vec::new();
        for band in bands {
            let a = 10f64.powf(f64::from(band.gain) / 40.);
            let w = 2. * std::f64::consts::PI * f64::from(band.frequency) / rate;
            let alpha = w.sin() / (2. * f64::from(band.q).max(0.1));
            let a0 = 1. + alpha / a;
            coefficients.push([
                (1. + alpha * a) / a0,
                -2. * w.cos() / a0,
                (1. - alpha * a) / a0,
                -2. * w.cos() / a0,
                (1. - alpha / a) / a0,
            ]);
        }
        let rescale = coefficients.iter().fold(1f64, |v, c| v.max(c[0].abs())) * 1.19;
        result.extend_from_slice(&[kind, 0, 53, 0, 5, 0]);
        for c in coefficients {
            for (index, value) in c.into_iter().enumerate() {
                fixed(
                    &mut result,
                    if index < 3 { value / rescale } else { value },
                    if index == 1 || index == 3 { 30 } else { 31 },
                );
            }
        }
        fixed(&mut result, rescale, 26);
    }
    Ok(result)
}

pub fn parse_eq_bands(data: &[u8]) -> Result<[EqBand; 5]> {
    if data.len() < 22 || data[1] != 5 {
        return Err(protocol("Expected five complete onboard EQ bands"));
    }
    let bands = std::array::from_fn(|i| {
        let n = 2 + i * 4;
        EqBand {
            frequency: u16::from_be_bytes([data[n], data[n + 1]]),
            gain: data[n + 2] as i8,
            q: data[n + 3],
        }
    });
    eq_parameters(&bands)?;
    Ok(bands)
}
