//! Centurion framing reconstructed from public protocol references; see docs/research.
use super::{
    Connections, Device, HidConnection,
    firmware::{Component, Entity, Versions, parse_centurion},
    transport::{Hidraw, Transport},
};
use crate::{
    error::{Error, Result},
    model::{
        Lighting, LightingEffect, LightingWaveDirection, OnboardParametricBand,
        OnboardParametricEq, SignatureLightingKind, ZoneLighting,
    },
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
    time::{Duration, Instant},
};
mod audio_prompts;
mod signature_lighting;
pub use audio_prompts::PromptSoundReading;
pub use signature_lighting::SignatureLightingReading;

const SOFTWARE_ID: u8 = 0x0d;
const MAX_FRAME_PAYLOAD: usize = 60;
const REQUEST_TIMEOUT: Duration = Duration::from_millis(600);
const PRESET_NAME_REFRESH: Duration = Duration::from_secs(300);

fn request_deadline(operation: Option<Instant>) -> Instant {
    let deadline = Instant::now() + REQUEST_TIMEOUT;
    operation.map_or(deadline, |operation| deadline.min(operation))
}
fn protocol(message: &str) -> Error {
    Error::Protocol(message.into())
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Framing {
    #[default]
    Unaddressed,
    G522,
    G522Wired([u8; 2]),
}

impl Framing {
    fn prefix(&self) -> &[u8] {
        match self {
            Self::Unaddressed => &[0x51],
            Self::G522 => &[0x50, 0x23],
            Self::G522Wired(prefix) => prefix,
        }
    }

    fn is_g522(self) -> bool {
        !matches!(self, Self::Unaddressed)
    }

    fn is_wired(self) -> bool {
        matches!(self, Self::G522Wired(_))
    }

    fn frame(self, payload: &[u8], flags: u8) -> Result<[u8; 64]> {
        if payload.len() > MAX_FRAME_PAYLOAD {
            return Err(protocol("Centurion frame is too large"));
        }
        let prefix = self.prefix();
        let mut report = [0; 64];
        report[..prefix.len()].copy_from_slice(prefix);
        report[prefix.len()] = (payload.len() + 1) as u8;
        report[prefix.len() + 1] = flags;
        let start = prefix.len() + 2;
        report[start..start + payload.len()].copy_from_slice(payload);
        Ok(report)
    }

    fn payload(self, report: &[u8]) -> Result<Option<&[u8]>> {
        let prefix = self.prefix();
        if !report.starts_with(prefix) {
            return Ok(None);
        }
        let start = prefix.len() + 2;
        if report.len() < start
            || report[prefix.len()] == 0
            || usize::from(report[prefix.len()]) > MAX_FRAME_PAYLOAD + 1
        {
            return Err(protocol("Malformed Centurion report length"));
        }
        let length = usize::from(report[prefix.len()]) - 1;
        if report.len() < start + length {
            return Err(protocol("Truncated Centurion report"));
        }
        if report[prefix.len() + 1] != 0 {
            return Err(protocol(
                "Fragmented input requires a supported response decoder",
            ));
        }
        Ok(Some(&report[start..start + length]))
    }
}

#[cfg(test)]
fn frame(payload: &[u8], flags: u8) -> Result<[u8; 64]> {
    Framing::Unaddressed.frame(payload, flags)
}

#[cfg(test)]
fn payload(report: &[u8]) -> Result<Option<&[u8]>> {
    Framing::Unaddressed.payload(report)
}

pub fn encode_bridge(
    bridge: u8,
    feature: u8,
    function: u8,
    swid: u8,
    params: &[u8],
) -> Result<Vec<[u8; 64]>> {
    encode_bridge_framed(
        Framing::Unaddressed,
        bridge,
        feature,
        function,
        swid,
        params,
    )
}

fn encode_bridge_framed(
    framing: Framing,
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
        let capacity = MAX_FRAME_PAYLOAD - if index == 0 { 4 } else { 0 };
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
        frames.push(framing.frame(&part, ((index as u8) << 1) | u8::from(more))?);
        offset += count;
        index += 1;
    }
    Ok(frames)
}
enum BridgeReply {
    Unrelated,
    Acknowledged,
    Disconnected,
    Rejected(u8),
    Data(Vec<u8>),
}

fn receiver_rejection(code: u8) -> Error {
    Error::Protocol(format!(
        "Receiver rejected the Centurion bridge request (error {code:02x})"
    ))
}

pub fn parse_bridge(report: &[u8], bridge: u8, feature: u8, fn_sw: u8) -> Result<Option<Vec<u8>>> {
    match decode_bridge_reply(Framing::Unaddressed, report, bridge, feature, fn_sw)? {
        BridgeReply::Unrelated | BridgeReply::Acknowledged => Ok(None),
        BridgeReply::Disconnected => Err(Error::HeadsetOffline),
        BridgeReply::Rejected(code) => Err(receiver_rejection(code)),
        BridgeReply::Data(bytes) => Ok(Some(bytes)),
    }
}

fn disconnect_event(framing: Framing, payload: &[u8], bridge: u8) -> bool {
    framing == Framing::G522
        && bridge != 0
        && matches!(payload, [index, 0, 0, 0, ..] if *index == bridge)
}

fn decode_bridge_reply(
    framing: Framing,
    report: &[u8],
    bridge: u8,
    feature: u8,
    fn_sw: u8,
) -> Result<BridgeReply> {
    let Some(p) = framing.payload(report)? else {
        return Ok(BridgeReply::Unrelated);
    };
    if let [0xff, rejected_bridge, send, code, ..] = p
        && *rejected_bridge == bridge
        && *send == (0x10 | (fn_sw & 0x0f))
    {
        return Ok(BridgeReply::Rejected(*code));
    }
    if disconnect_event(framing, p, bridge) {
        return Ok(BridgeReply::Disconnected);
    }
    if framing == Framing::G522
        && matches!(p, [index, send, ..] if *index == bridge && *send == (0x10 | (fn_sw & 0x0f)))
    {
        return Ok(BridgeReply::Acknowledged);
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
fn read_firmware(
    component: Component,
    feature: Result<Feature>,
    mut read: impl FnMut(u8, &[u8]) -> Result<Vec<u8>>,
) -> Versions {
    let feature = match feature {
        Ok(feature) => feature,
        Err(error) => {
            return Versions {
                component,
                entities: Vec::new(),
                issue: Some(error.to_string()),
            };
        }
    };
    // Older Device Information versions expose one unindexed firmware entity.
    let indexed = feature.version >= 6;
    let mut seen = Vec::new();
    Versions::read(component, if indexed { 8 } else { 1 }, |index| {
        let selector = indexed.then_some(index);
        let mut data = read(feature.index, selector.as_slice())?;
        let entity = parse_centurion(&data)?;
        data.truncate(5 + usize::from(data[4]));
        if seen.contains(&data) {
            return Ok(None);
        }
        seen.push(data);
        Ok(Some(entity))
    })
}

fn read_hardware_revision(
    versions: &mut Versions,
    feature_index: Option<u8>,
    read: impl FnOnce(u8) -> Result<Vec<u8>>,
) {
    let Some(feature_index) = feature_index else {
        return;
    };
    if versions.issue.is_some() || versions.entities.iter().any(|entity| entity.kind == 2) {
        return;
    }
    match read(feature_index).and_then(|data| match data.as_slice() {
        [_, revision, _, _, ..] => Ok(*revision),
        _ => Err(protocol("Incomplete Centurion device information")),
    }) {
        Ok(revision) => versions.entities.push(Entity {
            kind: 2,
            name: "Device code".into(),
            version: format!("0x{revision:02X}"),
        }),
        Err(error) => versions.issue = Some(format!("Hardware revision unavailable ({error})")),
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Feature {
    pub index: u8,
    pub version: u8,
}

fn parse_feature(data: &[u8]) -> Result<Option<Feature>> {
    let &[index, _, version, ..] = data else {
        return Err(protocol("Incomplete feature discovery reply"));
    };
    Ok((index != 0).then_some(Feature { index, version }))
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HeadsetState {
    pub battery: Option<u8>,
    pub charging: bool,
    pub sidetone: Option<u8>,
    pub sleep_minutes: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub battery_saver: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mic_led: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hardware_mic_muted: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt_frequency: Option<crate::model::HeadsetPromptFrequency>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt_sound: Option<PromptSoundReading>,
    pub diagnostics: Vec<String>,
    pub onboard_eq: Option<[EqBand; 5]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub onboard_parametric_eq: Option<OnboardParametricEq>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub onboard_parametric_slots: Option<ParametricEqSlots>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub onboard_parametric_names: BTreeMap<u8, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lighting: Option<HeadsetLighting>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub signature_lighting: BTreeMap<SignatureLightingKind, SignatureLightingReading>,
}

/// The reported G522 onboard lighting cluster and its current ten-byte effect.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct HeadsetLighting {
    pub location: u16,
    pub effects: BTreeMap<u16, u8>,
    pub current: [u8; 10],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_name: Option<String>,
}

fn parse_custom_lighting_name(reply: &[u8]) -> Option<String> {
    let (&length, bytes) = reply.split_first()?;
    let name = std::str::from_utf8(bytes.get(..usize::from(length))?).ok()?;
    (!name.chars().any(char::is_control)).then(|| name.to_owned())
}

pub(crate) const G522_SIGNATURE_SECONDARY: [u8; 3] = [255, 0, 171];

const G522_WAVE_DIRECTIONS: [LightingWaveDirection; 4] = [
    LightingWaveDirection::Horizontal,
    LightingWaveDirection::Vertical,
    LightingWaveDirection::ReverseHorizontal,
    LightingWaveDirection::ReverseVertical,
];

impl HeadsetLighting {
    pub fn supports_off(&self) -> bool {
        self.effects.contains_key(&0)
    }

    pub fn supports_static(&self) -> bool {
        self.effects.get(&0).is_some_and(|flags| flags & 1 != 0)
    }

    pub fn fixed_color(&self) -> Option<[u8; 3]> {
        (self.current[1..3] == [0, 0]).then(|| [self.current[3], self.current[4], self.current[5]])
    }

    pub fn wave_directions(&self) -> Vec<LightingWaveDirection> {
        let flags = self.effects.get(&2).copied().unwrap_or_default();
        G522_WAVE_DIRECTIONS
            .into_iter()
            .enumerate()
            .filter_map(|(index, direction)| (flags & (1 << (index + 3)) != 0).then_some(direction))
            .collect()
    }

    pub(crate) fn wave_direction_or_default(
        &self,
        direction: Option<LightingWaveDirection>,
    ) -> Option<LightingWaveDirection> {
        direction.or_else(|| self.wave_directions().first().copied())
    }

    pub fn supports_effect(&self, effect: LightingEffect) -> bool {
        let flags = |id| self.effects.get(&id).copied().unwrap_or_default();
        match effect {
            LightingEffect::Off => self.supports_off(),
            LightingEffect::Static => self.supports_static(),
            LightingEffect::Cycle => flags(1) & 0x0e == 0x0e,
            LightingEffect::Wave => flags(2) & 0x07 == 0x07 && !self.wave_directions().is_empty(),
            LightingEffect::Breathing => flags(3) & 0x07 == 0x07,
            LightingEffect::Signature => flags(4) & 0x07 == 0x07,
            LightingEffect::Custom => self.effects.contains_key(&5),
            _ => false,
        }
    }

    pub fn available_effects(&self) -> Vec<LightingEffect> {
        [
            LightingEffect::Off,
            LightingEffect::Static,
            LightingEffect::Breathing,
            LightingEffect::Cycle,
            LightingEffect::Wave,
            LightingEffect::Signature,
            LightingEffect::Custom,
        ]
        .into_iter()
        .filter(|&effect| self.supports_effect(effect))
        .collect()
    }

    pub fn current_lighting(&self) -> Option<Lighting> {
        let mut lighting = Lighting::default();
        let current = &self.current;
        match u16::from_be_bytes([current[1], current[2]]) {
            0 => {
                lighting.color = self.fixed_color()?;
                if lighting.color == [0; 3] {
                    lighting.effect = LightingEffect::Off;
                }
            }
            1 | 2 => {
                lighting.effect = if current[2] == 1 {
                    LightingEffect::Cycle
                } else {
                    LightingEffect::Wave
                };
                lighting.brightness = current[3];
                lighting.period_ms = u32::from(u16::from_be_bytes([current[4], current[5]]));
                lighting.saturation = Some(current[6]);
                if lighting.effect == LightingEffect::Wave {
                    lighting.wave_direction =
                        Some(*G522_WAVE_DIRECTIONS.get(usize::from(current[7]))?);
                }
            }
            3 => {
                lighting.effect = LightingEffect::Breathing;
                lighting.color = [current[3], current[4], current[5]];
                lighting.brightness = current[6];
                lighting.period_ms = u32::from(u16::from_be_bytes([current[7], current[8]]));
            }
            4 => {
                lighting.effect = LightingEffect::Signature;
                lighting.color = [current[3], current[4], current[5]];
                lighting.secondary_color = Some([current[6], current[7], current[8]]);
                lighting.brightness = current[9];
            }
            5 => lighting.effect = LightingEffect::Custom,
            _ => return None,
        }
        lighting.parameters_valid().then_some(lighting)
    }

    fn encode_effect(&self, lighting: &Lighting) -> Result<([u8; 10], usize)> {
        if !self.supports_effect(lighting.effect) || !lighting.parameters_valid() {
            return Err(Error::Unavailable(
                "The saved G522 lighting effect or parameters are unavailable".into(),
            ));
        }
        let mut parameters = [0; 10];
        let period = (lighting.period_ms as u16).to_be_bytes();
        let length = match lighting.effect {
            LightingEffect::Off => 6,
            LightingEffect::Static => {
                parameters[3..6].copy_from_slice(&lighting.dimmed_color());
                6
            }
            LightingEffect::Cycle | LightingEffect::Wave => {
                parameters[2] = if lighting.effect == LightingEffect::Cycle {
                    1
                } else {
                    2
                };
                parameters[3] = lighting.brightness;
                parameters[4..6].copy_from_slice(&period);
                parameters[6] = lighting.saturation.unwrap_or(100);
                if lighting.effect == LightingEffect::Wave {
                    let directions = self.wave_directions();
                    let direction = self
                        .wave_direction_or_default(lighting.wave_direction)
                        .ok_or_else(|| {
                            Error::Unavailable(
                                "The saved G522 wave direction is unavailable".into(),
                            )
                        })?;
                    if !directions.contains(&direction) {
                        return Err(Error::Unavailable(
                            "The saved G522 wave direction is unavailable".into(),
                        ));
                    }
                    parameters[7] = G522_WAVE_DIRECTIONS
                        .iter()
                        .position(|&candidate| candidate == direction)
                        .unwrap() as u8;
                    8
                } else {
                    7
                }
            }
            LightingEffect::Breathing => {
                parameters[2] = 3;
                parameters[3..6].copy_from_slice(&lighting.color);
                parameters[6] = lighting.brightness;
                parameters[7..9].copy_from_slice(&period);
                9
            }
            LightingEffect::Signature => {
                parameters[2] = 4;
                parameters[3..6].copy_from_slice(&lighting.color);
                parameters[6..9]
                    .copy_from_slice(&lighting.secondary_color.unwrap_or(G522_SIGNATURE_SECONDARY));
                parameters[9] = lighting.brightness;
                10
            }
            LightingEffect::Custom => {
                // The native setter sends an all-zero parameter tail for the
                // one stored custom effect. Only the cluster and ID are
                // meaningful in the corresponding native readback.
                parameters[2] = 5;
                3
            }
            _ => {
                return Err(Error::Unavailable(
                    "The saved G522 lighting effect is unavailable".into(),
                ));
            }
        };
        Ok((parameters, length))
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ParametricEqSlots {
    pub active: u8,
    pub factory_per_context: u8,
    pub custom_per_context: u8,
    pub contexts: u8,
}

impl ParametricEqSlots {
    pub fn count(self) -> u8 {
        if self.factory_per_context > 15
            || self.custom_per_context > 15
            || !(1..=3).contains(&self.contexts)
        {
            return 0;
        }
        (self.factory_per_context + self.custom_per_context) * self.contexts
    }

    pub fn is_custom(self, slot: u8) -> bool {
        slot < self.count()
            && slot % (self.factory_per_context + self.custom_per_context)
                >= self.factory_per_context
    }
}

#[derive(Default)]
pub(crate) struct ParametricNameScan {
    layout: Option<ParametricEqSlots>,
    queried: BTreeSet<u8>,
    pub(crate) names: BTreeMap<u8, String>,
    paused: bool,
    completed_at: Option<Instant>,
}

impl ParametricNameScan {
    fn set_layout(&mut self, slots: ParametricEqSlots) {
        let layout = ParametricEqSlots { active: 0, ..slots };
        if self.layout != Some(layout) {
            *self = Self {
                layout: Some(layout),
                ..Self::default()
            };
        } else if self
            .completed_at
            .is_some_and(|time| time.elapsed() >= PRESET_NAME_REFRESH)
        {
            self.queried.clear();
            self.completed_at = None;
        }
    }

    fn next_slot(&self, slots: ParametricEqSlots) -> Option<u8> {
        if self.paused {
            return None;
        }
        std::iter::once(slots.active)
            .chain(0..slots.count())
            .find(|slot| *slot < slots.count() && !self.queried.contains(slot))
    }
}

fn decode_parametric_name(data: &[u8]) -> Option<String> {
    let length = usize::from(*data.first()?);
    let name = std::str::from_utf8(data.get(1..=length)?).ok()?.trim();
    (!name.is_empty() && !name.chars().any(char::is_control)).then(|| name.to_owned())
}

struct ParametricReadback {
    feature: Feature,
    settings: OnboardParametricEq,
    parameters: Vec<u8>,
}

pub struct Centurion<T: Transport> {
    transport: T,
    framing: Framing,
    bridge: u8,
    healthy: bool,
    operation_deadline: Option<Instant>,
}
impl Centurion<Hidraw> {
    pub fn open(path: &Path) -> Result<Self> {
        Self::connect(Hidraw::open(path)?)
    }

    pub(crate) fn with_current<T>(
        sysfs: &Path,
        connections: &Connections,
        device: &Device,
        deadline: Instant,
        operation: impl FnOnce(&mut Self) -> Result<T>,
    ) -> Result<T> {
        with_headset_connection(
            sysfs,
            connections,
            device,
            |path| Hidraw::open_command(path, deadline, true),
            |mut transport| {
                transport.discard_pending_reports(deadline)?;
                let framing = match device.usb_id.as_str() {
                    "046d:0b18" => Framing::G522,
                    "046d:0b19" => Self::probe_wired_framing(&mut transport, deadline)?,
                    _ => Framing::Unaddressed,
                };
                let mut client = Self::connect_until(transport, framing, Some(deadline))?;
                operation(&mut client)
            },
        )
    }
}

pub(super) fn g522_interface(observed: &HidConnection, descriptor: &[u8]) -> bool {
    let wireless = observed.usb_product(0x046d, 0x0b18).is_some()
        && observed
            .path()
            .parent()
            .and_then(|path| fs::read_to_string(path.join("bInterfaceNumber")).ok())
            .is_some_and(|number| number.trim() == "03");
    let wired = observed.usb_product(0x046d, 0x0b19).is_some();
    (wireless || wired) && super::hidpp::ReportSupport::vendor_report_64(descriptor, 0x50)
}

fn with_headset_connection<S, T>(
    sysfs: &Path,
    connections: &Connections,
    device: &Device,
    open: impl FnOnce(&Path) -> Result<S>,
    operation: impl FnOnce(S) -> Result<T>,
) -> Result<T> {
    let path = device
        .hid_path
        .as_deref()
        .filter(|_| device.supports_centurion_read())
        .ok_or_else(|| {
            Error::Unavailable("No supported Centurion HID interface was discovered".into())
        })?;
    let check_connection = || {
        if device.is_g522() {
            let mut candidates =
                connections
                    .physical_interfaces(&device.id)
                    .filter(|(_, observed)| {
                        fs::read(observed.path().join("report_descriptor"))
                            .is_ok_and(|descriptor| g522_interface(observed, &descriptor))
                    });
            if !matches!(candidates.next(), Some((candidate, _)) if candidate == path)
                || candidates.next().is_some()
            {
                return Err(Error::Unavailable(
                    "Expected one G522 control interface with report 0x50".into(),
                ));
            }
        }
        connections
            .owns_hid(sysfs, device)
            .then_some(())
            .ok_or_else(|| {
                Error::Unavailable(
                    "Headset connection changed. Refresh the headset to confirm its settings."
                        .into(),
                )
            })
    };
    check_connection()?;
    let session = open(path)?;
    // The interface may have gone away while the previous command held the lock.
    check_connection()?;
    let result = operation(session);
    if matches!(&result, Ok(_) | Err(Error::HeadsetOffline)) {
        check_connection()?;
    }
    result
}
impl<T: Transport> Centurion<T> {
    pub fn connect(transport: T) -> Result<Self> {
        Self::connect_until(transport, Framing::Unaddressed, None)
    }

    fn connect_until(
        mut transport: T,
        framing: Framing,
        operation_deadline: Option<Instant>,
    ) -> Result<Self> {
        let response = Self::direct(&mut transport, framing, 0, 0, &[0, 3], operation_deadline)?;
        let bridge = parse_feature(&response)?.map(|feature| feature.index);
        if framing.is_wired() && bridge.is_some() {
            return Err(protocol("Unexpected Centurion bridge on the wired headset"));
        }
        if !framing.is_wired() && bridge.is_none() {
            return Err(Error::Unavailable(
                "Centurion bridge feature is unavailable".into(),
            ));
        }
        Ok(Self {
            transport,
            framing,
            bridge: bridge.unwrap_or(0),
            healthy: true,
            operation_deadline,
        })
    }
    // The pinned public addressed transport uses ROOT.GetProtocolVersion to
    // learn the endpoint. Probe only the selected bidirectional USB interface.
    fn probe_wired_framing(transport: &mut T, deadline: Instant) -> Result<Framing> {
        let deadline = deadline.min(Instant::now() + Duration::from_secs(2));
        for address in 0..=u8::MAX {
            if Instant::now() >= deadline {
                return Err(Error::Timeout);
            }
            let framing = Framing::G522Wired([0x50, address]);
            let candidate_deadline = deadline.min(Instant::now() + Duration::from_millis(5));
            transport.send(&framing.frame(&[0, 0x10, 0, 0, 0], 0)?)?;
            match Self::wait_direct(transport, framing, 0, 0x10, candidate_deadline) {
                Ok(reply) if !reply.is_empty() => return Ok(framing),
                Ok(_) | Err(Error::Timeout) => continue,
                Err(error) => return Err(error),
            }
        }
        Err(Error::Unavailable(
            "No addressed Centurion headset responded".into(),
        ))
    }

    fn direct(
        transport: &mut T,
        framing: Framing,
        feature: u8,
        function: u8,
        data: &[u8],
        operation_deadline: Option<Instant>,
    ) -> Result<Vec<u8>> {
        let deadline = request_deadline(operation_deadline);
        if deadline <= Instant::now() {
            return Err(Error::Timeout);
        }
        let address = (function << 4) | SOFTWARE_ID;
        let mut params = vec![feature, address];
        params.extend_from_slice(data);
        transport.send(&framing.frame(&params, 0)?)?;
        Self::wait_direct(transport, framing, feature, address, deadline)
    }

    fn wait_direct(
        transport: &mut T,
        framing: Framing,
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
            if Instant::now() >= deadline {
                return Err(Error::Timeout);
            }
            let Some(p) = framing.payload(&report)? else {
                continue;
            };
            if disconnect_event(framing, p, feature) {
                return Err(Error::HeadsetOffline);
            }
            if p.len() >= 4 && p[0] == 0xff && p[1] == feature && p[2] == fn_sw {
                return Err(protocol("Receiver rejected the Centurion request"));
            }
            if p.len() >= 2 && p[0] == feature && p[1] == fn_sw {
                return Ok(p[2..].to_vec());
            }
        }
    }
    pub(super) fn reported_versions(&mut self) -> Vec<Versions> {
        let deadline = self.operation_deadline;
        let framing = self.framing;
        let receiver_request = |transport: &mut T, feature, function, params: &[u8]| {
            Self::direct(transport, framing, feature, function, params, deadline)
        };
        let receiver = (!framing.is_wired()).then(|| {
            let feature = receiver_request(&mut self.transport, 0, 0, &[1, 0]).and_then(|info| {
                parse_feature(&info)?.ok_or_else(|| {
                    Error::Unavailable("USB receiver firmware information is unavailable".into())
                })
            });
            let index = feature.as_ref().ok().map(|feature| feature.index);
            let versions = read_firmware(Component::Receiver, feature, |index, selector| {
                receiver_request(&mut self.transport, index, 1, selector)
            });
            (index, versions)
        });
        let headset_feature = self.feature(0x0100);
        let headset_index = headset_feature.as_ref().ok().map(|feature| feature.index);
        let mut headset = read_firmware(Component::Headset, headset_feature, |index, selector| {
            self.request(index, 1, selector)
        });

        // Finish the firmware reads for all components before spending the
        // remaining time on optional hardware revisions.
        let mut versions = Vec::new();
        if let Some((index, mut receiver)) = receiver {
            read_hardware_revision(&mut receiver, index, |index| {
                receiver_request(&mut self.transport, index, 0, &[])
            });
            versions.push(receiver);
        }
        read_hardware_revision(&mut headset, headset_index, |index| {
            self.request(index, 0, &[])
        });
        versions.push(headset);
        versions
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
        let deadline = request_deadline(self.operation_deadline);
        if deadline <= Instant::now() {
            return Err(Error::Timeout);
        }
        if self.framing.is_wired() {
            return Self::direct(
                &mut self.transport,
                self.framing,
                feature,
                function,
                params,
                self.operation_deadline,
            );
        }
        for report in encode_bridge_framed(
            self.framing,
            self.bridge,
            feature,
            function,
            SOFTWARE_ID,
            params,
        )? {
            self.transport.send(&report)?;
        }
        let mut acknowledged = false;
        let failure = loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                break Error::Timeout;
            }
            let report = match self.transport.receive(remaining) {
                Err(Error::Timeout) => break Error::Timeout,
                result => result?,
            };
            if Instant::now() >= deadline {
                break Error::Timeout;
            }
            match decode_bridge_reply(
                self.framing,
                &report,
                self.bridge,
                feature,
                (function << 4) | SOFTWARE_ID,
            )? {
                BridgeReply::Unrelated => {}
                BridgeReply::Acknowledged => acknowledged = true,
                BridgeReply::Disconnected => return Err(Error::HeadsetOffline),
                BridgeReply::Data(reply) => return Ok(reply),
                BridgeReply::Rejected(code) => {
                    let status_deadline = if self.framing == Framing::G522 {
                        request_deadline(self.operation_deadline)
                    } else {
                        deadline
                    };
                    return Err(self.bridge_failure(receiver_rejection(code), status_deadline));
                }
            }
        };
        if acknowledged && self.framing == Framing::G522 {
            // An acknowledged but unanswered message can mean the headset
            // powered off. Allow a status request within the operation budget,
            // even after the response's individual request window expires.
            return Err(self.bridge_failure(failure, request_deadline(self.operation_deadline)));
        }
        Err(failure)
    }

    fn bridge_failure(&mut self, failure: Error, deadline: Instant) -> Error {
        match self.receiver_is_disconnected(deadline) {
            Ok(true) | Err(Error::HeadsetOffline) => Error::HeadsetOffline,
            _ => failure,
        }
    }
    fn receiver_is_disconnected(&mut self, deadline: Instant) -> Result<bool> {
        if Instant::now() >= deadline {
            return Err(Error::Timeout);
        }
        // The direct status function uses a different response header from a bridge
        // acknowledgement or result. Never send another command to the headset here.
        self.transport
            .send(&self.framing.frame(&[self.bridge, SOFTWARE_ID], 0)?)?;
        let status = Self::wait_direct(
            &mut self.transport,
            self.framing,
            self.bridge,
            SOFTWARE_ID,
            deadline,
        )?;
        Ok(matches!(status.as_slice(), [_, _, 0, 0, ..]))
    }
    fn available_feature(&mut self, id: u16) -> Result<Option<Feature>> {
        let data = self.request(0, 0, &id.to_be_bytes())?;
        parse_feature(&data)
    }
    pub fn feature(&mut self, id: u16) -> Result<Feature> {
        self.available_feature(id)?
            .ok_or_else(|| Error::Unavailable(format!("Headset feature {id:04x} is not available")))
    }
    fn sidetone_raw(&mut self) -> Result<(Feature, Vec<u8>, u16)> {
        let feature = self.feature(0x0604)?;
        self.sidetone_raw_for_feature(feature)
    }
    fn sidetone_raw_for_feature(&mut self, feature: Feature) -> Result<(Feature, Vec<u8>, u16)> {
        let data = self.request(feature.index, 0, &[])?;
        let required = if feature.version <= 1 { 3 } else { 4 };
        if data.len() < required || data[0] == 0 {
            return Err(protocol("Incomplete sidetone reply"));
        }
        if self.framing.is_g522() && (feature.version < 2 || data[0] != 1 || data[1] != 1) {
            return Err(protocol("Unsupported G522 sidetone configuration"));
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
        let index = if feature.version <= 1 { 2 } else { 3 };
        if u16::from(data[index]) >= steps {
            return Err(protocol("Sidetone value is outside its advertised range"));
        }
        Ok((feature, data, steps))
    }
    pub fn sidetone(&mut self) -> Result<u8> {
        let (f, data, steps) = self.sidetone_raw()?;
        let index = if f.version <= 1 { 2 } else { 3 };
        Ok(((u16::from(data[index]) * 100 + (steps - 1) / 2) / (steps - 1)) as u8)
    }
    fn sleep_timer_raw(&mut self) -> Result<(Feature, Vec<u8>, usize)> {
        let feature = self.feature(0x0108)?;
        self.sleep_timer_raw_for_feature(feature)
    }
    fn sleep_timer_raw_for_feature(
        &mut self,
        feature: Feature,
    ) -> Result<(Feature, Vec<u8>, usize)> {
        let data = self.request(feature.index, 0, &[])?;
        let index = if feature.version == 3 { 1 } else { 0 };
        let required = if feature.version >= 4 { 3 } else { index + 1 };
        if data.len() < required {
            return Err(protocol("Incomplete sleep timer reply"));
        }
        if self.framing.is_g522() && (feature.version < 4 || data.len() != 3 || data[0] > 90) {
            return Err(protocol("Unsupported G522 sleep timer configuration"));
        }
        Ok((feature, data, index))
    }
    pub fn sleep_minutes(&mut self) -> Result<u16> {
        let (_, data, index) = self.sleep_timer_raw()?;
        Ok(u16::from(data[index]))
    }
    fn battery_saver_raw(&mut self) -> Result<(Feature, bool)> {
        if !self.framing.is_g522() {
            return Err(Error::Unavailable(
                "Battery saver is not supported on this headset".into(),
            ));
        }
        let feature = self.feature(0x0618)?;
        let reply = self.request(feature.index, 0, &[])?;
        match reply.as_slice() {
            [0] => Ok((feature, false)),
            [1] => Ok((feature, true)),
            _ => Err(protocol("Invalid headset battery saver state")),
        }
    }

    pub fn set_battery_saver(&mut self, enabled: bool) -> Result<()> {
        let (feature, current) = self.battery_saver_raw()?;
        if current == enabled {
            return Ok(());
        }
        self.request(feature.index, 1, &[u8::from(enabled)])?;
        let (returned, state) = self.battery_saver_raw()?;
        if returned.index != feature.index
            || returned.version != feature.version
            || state != enabled
        {
            return Err(protocol("Battery saver readback did not match"));
        }
        Ok(())
    }

    fn mic_led_raw(&mut self) -> Result<(Feature, bool)> {
        if !self.framing.is_g522() {
            return Err(Error::Unavailable(
                "Microphone LED is not supported on this headset".into(),
            ));
        }
        let feature = self.feature(0x0601)?;
        Ok((feature, self.mic_led_state(feature)?))
    }

    fn mic_led_state(&mut self, feature: Feature) -> Result<bool> {
        let reply = self.request(feature.index, 3, &[])?;
        match reply.as_slice() {
            [0] => Ok(false),
            [1] => Ok(true),
            _ => Err(protocol("Invalid headset microphone LED state")),
        }
    }

    fn read_g522_mic_controls(
        &mut self,
        diagnostics: &mut Vec<String>,
    ) -> Result<(Option<bool>, Option<bool>)> {
        let feature = self.feature(0x0601)?;
        let led = match self.mic_led_state(feature) {
            Ok(enabled) => Some(enabled),
            Err(Error::HeadsetOffline) => return Err(Error::HeadsetOffline),
            Err(error) => {
                diagnostics.push(format!("Microphone LED: {error}"));
                None
            }
        };
        let muted = match self.request(feature.index, 0, &[]).and_then(|reply| {
            reply
                .first()
                .map(|state| state & 1 != 0)
                .ok_or_else(|| protocol("Missing headset microphone mute state"))
        }) {
            Ok(muted) => Some(muted),
            Err(Error::HeadsetOffline) => return Err(Error::HeadsetOffline),
            Err(error) => {
                diagnostics.push(format!("Headset microphone mute: {error}"));
                None
            }
        };
        Ok((led, muted))
    }

    pub fn set_mic_led(&mut self, enabled: bool) -> Result<()> {
        let (feature, current) = self.mic_led_raw()?;
        if current == enabled {
            return Ok(());
        }
        self.request(feature.index, 2, &[u8::from(enabled)])?;
        let (returned, state) = self.mic_led_raw()?;
        if returned.index != feature.index
            || returned.version != feature.version
            || state != enabled
        {
            return Err(protocol("Microphone LED readback did not match"));
        }
        Ok(())
    }

    fn battery(&mut self) -> Result<(u8, bool)> {
        let feature = self.feature(0x0104)?;
        let reply = self.request(feature.index, 0, &[])?;
        let [percent, _, status, ..] = reply.as_slice() else {
            return Err(protocol("Invalid headset battery reply"));
        };
        if *percent > 100 {
            return Err(protocol("Invalid headset battery reply"));
        }
        Ok((*percent, matches!(status, 1 | 2)))
    }

    pub fn state(&mut self) -> Result<HeadsetState> {
        let battery = match self.battery() {
            Err(error) if !self.healthy || matches!(error, Error::HeadsetOffline) => {
                return Err(error);
            }
            result => result,
        };
        let mut diagnostics = Vec::new();
        let sidetone = match self.sidetone() {
            Ok(value) => Some(value),
            Err(Error::HeadsetOffline) => return Err(Error::HeadsetOffline),
            Err(e) => {
                diagnostics.push(e.to_string());
                None
            }
        };
        let sleep_minutes = match self.sleep_minutes() {
            Ok(value) => Some(value),
            Err(Error::HeadsetOffline) => return Err(Error::HeadsetOffline),
            Err(e) => {
                diagnostics.push(e.to_string());
                None
            }
        };
        let onboard_eq = if self.framing.is_g522() {
            None
        } else {
            match self.equalizer() {
                Ok(value) => Some(value),
                Err(Error::HeadsetOffline) => return Err(Error::HeadsetOffline),
                Err(e) => {
                    diagnostics.push(e.to_string());
                    None
                }
            }
        };
        let (onboard_parametric_eq, onboard_parametric_slots) = if self.framing.is_g522() {
            match self.parametric_inventory() {
                Ok((feature, slots)) => {
                    let curve = match self.read_parametric_curve(feature, slots) {
                        Ok(value) => Some(value.settings),
                        Err(Error::HeadsetOffline) => return Err(Error::HeadsetOffline),
                        Err(e) => {
                            diagnostics.push(e.to_string());
                            None
                        }
                    };
                    (curve, Some(slots))
                }
                Err(Error::HeadsetOffline) => return Err(Error::HeadsetOffline),
                Err(e) => {
                    diagnostics.push(e.to_string());
                    (None, None)
                }
            }
        } else {
            (None, None)
        };
        let lighting = if self.framing.is_g522() {
            match self.lighting_inventory() {
                Ok(value) => Some(value),
                Err(Error::HeadsetOffline) => return Err(Error::HeadsetOffline),
                Err(error) => {
                    diagnostics.push(format!("Lighting: {error}"));
                    None
                }
            }
        } else {
            None
        };
        let signature_lighting = if self.framing.is_g522() {
            match self.read_signature_lighting(&mut diagnostics) {
                Ok(readings) => readings,
                Err(Error::HeadsetOffline) => return Err(Error::HeadsetOffline),
                Err(error) => {
                    diagnostics.push(format!("Signature lighting: {error}"));
                    BTreeMap::new()
                }
            }
        } else {
            BTreeMap::new()
        };
        let battery_saver = if self.framing.is_g522() {
            match self.battery_saver_raw() {
                Ok((_, enabled)) => Some(enabled),
                Err(Error::HeadsetOffline) => return Err(Error::HeadsetOffline),
                Err(error) => {
                    diagnostics.push(format!("Battery saver: {error}"));
                    None
                }
            }
        } else {
            None
        };
        let (prompt_frequency, prompt_sound) = if self.framing.is_g522() {
            match self.read_audio_prompts(&mut diagnostics) {
                Ok(readings) => readings,
                Err(Error::HeadsetOffline) => return Err(Error::HeadsetOffline),
                Err(error) => {
                    diagnostics.push(format!("Audio prompts: {error}"));
                    (None, None)
                }
            }
        } else {
            (None, None)
        };
        let (mic_led, hardware_mic_muted) = if self.framing.is_g522() {
            match self.read_g522_mic_controls(&mut diagnostics) {
                Ok(readings) => readings,
                Err(Error::HeadsetOffline) => return Err(Error::HeadsetOffline),
                Err(error) => {
                    diagnostics.push(format!("Headset microphone controls: {error}"));
                    (None, None)
                }
            }
        } else {
            (None, None)
        };
        // The optional name request can poison this session. Keep it after all
        // functional reads so an unavailable name cannot hide verified controls.
        let lighting = if let Some((feature, mut lighting)) = lighting {
            self.read_custom_lighting_name(feature, &mut lighting)?;
            Some(lighting)
        } else {
            None
        };
        let (battery, charging) = match battery {
            Ok((percent, charging)) => (Some(percent), charging),
            Err(error) => {
                if sidetone.is_none()
                    && sleep_minutes.is_none()
                    && battery_saver.is_none()
                    && mic_led.is_none()
                    && hardware_mic_muted.is_none()
                    && prompt_frequency.is_none()
                    && prompt_sound.is_none()
                    && onboard_eq.is_none()
                    && onboard_parametric_eq.is_none()
                    && onboard_parametric_slots.is_none()
                    && lighting.is_none()
                    && signature_lighting.is_empty()
                {
                    return Err(error);
                }
                diagnostics.insert(0, format!("Battery: {error}"));
                (None, false)
            }
        };
        Ok(HeadsetState {
            battery,
            charging,
            sidetone,
            sleep_minutes,
            battery_saver,
            mic_led,
            hardware_mic_muted,
            prompt_frequency,
            prompt_sound,
            diagnostics,
            onboard_eq,
            onboard_parametric_eq,
            onboard_parametric_slots,
            onboard_parametric_names: BTreeMap::new(),
            lighting,
            signature_lighting,
        })
    }
    #[cfg(test)]
    fn read_lighting(&mut self) -> Result<HeadsetLighting> {
        let (feature, mut lighting) = self.lighting_inventory()?;
        self.read_custom_lighting_name(feature, &mut lighting)?;
        Ok(lighting)
    }
    fn read_custom_lighting_name(
        &mut self,
        feature: Feature,
        lighting: &mut HeadsetLighting,
    ) -> Result<()> {
        if lighting.effects.contains_key(&5) {
            lighting.custom_name = match self.request(feature.index, 4, &[]) {
                Ok(reply) => parse_custom_lighting_name(&reply),
                Err(Error::HeadsetOffline) => return Err(Error::HeadsetOffline),
                Err(_) => None,
            };
        }
        Ok(())
    }

    fn lighting_inventory(&mut self) -> Result<(Feature, HeadsetLighting)> {
        if !self.framing.is_g522() {
            return Err(Error::Unavailable(
                "No supported headset lighting adapter".into(),
            ));
        }
        let feature = self.feature(0x0621)?;
        let info = self.request(feature.index, 0, &[])?;
        // The native G522 definition exposes a single all-device zone. The
        // native initializer indexes clusters by the descriptor count byte.
        let [_, 1, high, low, ..] = info.as_slice() else {
            return Err(Error::Unavailable(
                "Unsupported G522 lighting cluster layout".into(),
            ));
        };
        let location = u16::from_be_bytes([*high, *low]);
        let reply = self.request(feature.index, 1, &[0])?;
        let Some((&count, records)) = reply.split_first() else {
            return Err(protocol("Incomplete G522 lighting effect inventory"));
        };
        let records = records
            .get(..usize::from(count) * 4)
            .ok_or_else(|| protocol("Truncated G522 lighting effect inventory"))?;
        let mut effects = BTreeMap::new();
        for record in records.as_chunks::<4>().0 {
            let id = u16::from_be_bytes([record[0], record[1]]);
            if effects.insert(id, record[3]).is_some() {
                return Err(protocol("Duplicate G522 lighting effect"));
            }
        }
        let reply = self.request(feature.index, 2, &[0])?;
        let current: [u8; 10] = reply
            .get(..10)
            .and_then(|bytes| bytes.try_into().ok())
            .ok_or_else(|| protocol("Incomplete G522 current lighting effect"))?;
        if current[0] != 0 || !effects.contains_key(&u16::from_be_bytes([current[1], current[2]])) {
            return Err(protocol("Unexpected G522 current lighting effect"));
        }
        Ok((
            feature,
            HeadsetLighting {
                location,
                effects,
                current,
                custom_name: None,
            },
        ))
    }

    pub(crate) fn set_lighting(&mut self, saved: &ZoneLighting) -> Result<()> {
        let (feature, before) = self.lighting_inventory()?;
        if before.location != saved.location {
            return Err(protocol(
                "Saved G522 lighting does not match the detected cluster",
            ));
        }
        let (parameters, used) = before.encode_effect(&saved.lighting)?;
        self.request(feature.index, 3, &parameters)?;
        let (returned, after) = self.lighting_inventory()?;
        if returned.index != feature.index
            || returned.version != feature.version
            || before.location != after.location
            || before.effects != after.effects
            || after.current[..used] != parameters[..used]
        {
            return Err(protocol(
                "G522 lighting readback did not match the requested effect",
            ));
        }
        Ok(())
    }

    fn parametric_inventory(&mut self) -> Result<(Feature, ParametricEqSlots)> {
        if !self.framing.is_g522() {
            return Err(Error::Unavailable(
                "This headset has no supported parametric EQ adapter".into(),
            ));
        }
        let feature = self.feature(0x020d)?;
        let info = self.request(feature.index, 0, &[])?;
        // The native count expands mode 1 to two or three host contexts.
        // Each context has its factory slots first, followed by custom slots.
        if info.len() != 13 || info[0] != 1 || info[1] == 0 {
            return Err(protocol("Unsupported G522 parametric EQ slot layout"));
        }
        let contexts = match info[6] >> 4 {
            0 => 1,
            1 => 2 + u8::from(info[6] & 8 != 0),
            _ => return Err(protocol("Unsupported G522 parametric EQ host mode")),
        };
        let active = self.request(feature.index, 3, &[0])?;
        let [slot] = active.as_slice() else {
            return Err(protocol("Invalid G522 active EQ slot reply"));
        };
        let slots = ParametricEqSlots {
            active: *slot,
            factory_per_context: info[1] >> 4,
            custom_per_context: info[1] & 0x0f,
            contexts,
        };
        if slots.active >= slots.count() {
            return Err(protocol("G522 active EQ is outside its slot inventory"));
        }
        Ok((feature, slots))
    }

    fn read_parametric_curve(
        &mut self,
        feature: Feature,
        slots: ParametricEqSlots,
    ) -> Result<ParametricReadback> {
        let custom = slots.is_custom(slots.active);
        let function = if custom { 1 } else { 5 };
        let parameters = self.request(feature.index, function, &[0, slots.active])?;
        let header = usize::from(custom);
        let required = header + 50 + if feature.version >= 4 { 2 } else { 0 };
        if parameters.len() != required {
            return Err(protocol("Incomplete or unexpected G522 EQ parameters"));
        }
        let bands = std::array::from_fn(|i| {
            let start = header + i * 5;
            OnboardParametricBand {
                frequency_hz: u16::from_be_bytes([parameters[start], parameters[start + 1]]),
                q_steps: parameters[start + 2],
                gain_steps: i16::try_from(u16::from_be_bytes([
                    parameters[start + 3],
                    parameters[start + 4],
                ]))
                .map_or(i16::MAX, |gain| gain - 120),
            }
        });
        let settings = OnboardParametricEq {
            slot: slots.active,
            bands,
        };
        if !settings.valid() {
            return Err(protocol(
                "G522 EQ parameters are outside the supported range",
            ));
        }
        Ok(ParametricReadback {
            feature,
            settings,
            parameters,
        })
    }

    fn parametric_eq_raw(&mut self) -> Result<ParametricReadback> {
        let (feature, slots) = self.parametric_inventory()?;
        if !slots.is_custom(slots.active) {
            return Err(protocol("G522 active EQ is a factory slot"));
        }
        self.read_parametric_curve(feature, slots)
    }

    pub fn parametric_equalizer(&mut self) -> Result<OnboardParametricEq> {
        let (feature, slots) = self.parametric_inventory()?;
        Ok(self.read_parametric_curve(feature, slots)?.settings)
    }

    pub(crate) fn read_parametric_names(
        &mut self,
        slots: ParametricEqSlots,
        scan: &mut ParametricNameScan,
    ) -> Result<()> {
        scan.set_layout(slots);
        if !self.healthy || scan.next_slot(slots).is_none() {
            return Ok(());
        }
        let original_deadline = self.operation_deadline;
        let budget = Instant::now() + Duration::from_millis(1200);
        let deadline = original_deadline.map_or(budget, |original| original.min(budget));
        if deadline.saturating_duration_since(Instant::now()) < REQUEST_TIMEOUT {
            return Ok(());
        }
        // Friendly names are optional. Preserve the regular headset read and
        // finish a large inventory across automatic reads instead of using the
        // full device-operation window on labels.
        self.operation_deadline = Some(deadline);
        let result = (|| {
            let feature = self.feature(0x020d)?;
            while deadline.saturating_duration_since(Instant::now()) >= REQUEST_TIMEOUT {
                let Some(slot) = scan.next_slot(slots) else {
                    break;
                };
                let reply = self.request(feature.index, 6, &[0, slot])?;
                scan.queried.insert(slot);
                if let Some(name) = decode_parametric_name(&reply) {
                    scan.names.insert(slot, name);
                } else {
                    scan.names.remove(&slot);
                }
            }
            Ok(())
        })();
        self.operation_deadline = original_deadline;
        match result {
            Err(Error::HeadsetOffline) => Err(Error::HeadsetOffline),
            Err(_) => {
                // A failed command retires this native session. Retry names on
                // manual Refresh or after the observed connection/layout changes.
                scan.paused = true;
                Ok(())
            }
            Ok(()) => {
                if scan.queried.len() == usize::from(slots.count()) {
                    scan.completed_at = Some(Instant::now());
                }
                Ok(())
            }
        }
    }

    pub fn select_parametric_eq_slot(&mut self, slot: u8) -> Result<()> {
        let (feature, slots) = self.parametric_inventory()?;
        if slot >= slots.count() {
            return Err(protocol("G522 requested EQ slot is outside its inventory"));
        }
        if slots.active == slot {
            return Ok(());
        }
        self.request(feature.index, 4, &[0, slot])?;
        let (verified_feature, verified_slots) = self.parametric_inventory()?;
        if verified_feature.index != feature.index
            || verified_feature.version != feature.version
            || verified_slots
                != (ParametricEqSlots {
                    active: slot,
                    ..slots
                })
        {
            return Err(protocol(
                "G522 active EQ slot readback did not match the request",
            ));
        }
        Ok(())
    }

    pub fn set_parametric_equalizer(&mut self, settings: OnboardParametricEq) -> Result<()> {
        if !settings.valid() {
            return Err(protocol("Invalid saved G522 parametric EQ parameters"));
        }
        let mut observed = self.parametric_eq_raw()?;
        if observed.settings.slot != settings.slot {
            return Err(protocol(
                "G522 active EQ slot changed. Read the current EQ before applying.",
            ));
        }
        for (i, band) in settings.bands.into_iter().enumerate() {
            let start = 1 + i * 5;
            observed.parameters[start..start + 2].copy_from_slice(&band.frequency_hz.to_be_bytes());
            observed.parameters[start + 2] = band.q_steps;
            observed.parameters[start + 3..start + 5]
                .copy_from_slice(&((band.gain_steps + 120) as u16).to_be_bytes());
        }
        let mut data = vec![0, settings.slot];
        data.extend_from_slice(&observed.parameters);
        self.request(observed.feature.index, 2, &data)?;
        let verified = self.parametric_eq_raw()?;
        if verified.feature.index != observed.feature.index
            || verified.feature.version != observed.feature.version
            || verified.settings != settings
            || verified.parameters != observed.parameters
        {
            return Err(protocol(
                "G522 parametric EQ readback did not match the requested settings",
            ));
        }
        Ok(())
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
        self.apply_sidetone(percent)?
            .then_some(())
            .ok_or_else(|| Error::Unavailable("Headset feature 0604 is not available".into()))
    }
    pub(crate) fn apply_sidetone(&mut self, percent: u8) -> Result<bool> {
        if percent > 100 {
            return Err(protocol("Sidetone must be between 0 and 100"));
        }
        let Some(feature) = self.available_feature(0x0604)? else {
            return if self.framing.is_g522() {
                Ok(false)
            } else {
                Err(Error::Unavailable(
                    "Headset feature 0604 is not available".into(),
                ))
            };
        };
        let (f, data, steps) = self.sidetone_raw_for_feature(feature)?;
        let level = (((steps - 1) * u16::from(percent) + 50) / 100) as u8;
        let params = if f.version <= 1 {
            vec![data[1], level]
        } else {
            vec![data[1], 0xff, level]
        };
        self.request(f.index, 1, &params)?;
        let (returned, readback, returned_steps) = self.sidetone_raw()?;
        let index = if f.version <= 1 { 2 } else { 3 };
        if returned.version != f.version
            || returned.index != f.index
            || returned_steps != steps
            || readback[1] != data[1]
            || readback[index] != level
        {
            return Err(protocol(
                "Sidetone readback did not match the requested setting",
            ));
        }
        Ok(true)
    }
    pub fn set_sleep_minutes(&mut self, minutes: u16) -> Result<()> {
        self.apply_sleep_minutes(minutes)?
            .then_some(())
            .ok_or_else(|| Error::Unavailable("Headset feature 0108 is not available".into()))
    }
    pub(crate) fn apply_sleep_minutes(&mut self, minutes: u16) -> Result<bool> {
        let limit = if self.framing.is_g522() { 90 } else { 60 };
        if minutes > limit {
            return Err(Error::Protocol(format!(
                "Sleep timer must be between 0 and {limit} minutes"
            )));
        }
        let Some(feature) = self.available_feature(0x0108)? else {
            return if self.framing.is_g522() {
                Ok(false)
            } else {
                Err(Error::Unavailable(
                    "Headset feature 0108 is not available".into(),
                ))
            };
        };
        let (feature, mut data, index) = self.sleep_timer_raw_for_feature(feature)?;
        data[index] = minutes as u8;
        self.request(feature.index, 1, &data)?;
        let (returned, readback, returned_index) = self.sleep_timer_raw()?;
        if self.framing.is_g522() {
            // Preserve and verify both lighting inactivity timers as well.
            if returned.version != feature.version
                || returned.index != feature.index
                || readback != data
            {
                return Err(protocol(
                    "Sleep timer readback did not match all three timers",
                ));
            }
        } else if u16::from(readback[returned_index]) != minutes {
            return Err(protocol("Sleep timer readback did not match"));
        }
        Ok(true)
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

#[cfg(test)]
mod tests {
    use super::*;

    use std::collections::VecDeque;
    struct AddressedReceiver {
        requests: VecDeque<Vec<u8>>,
        replies: VecDeque<Vec<u8>>,
    }
    impl Transport for AddressedReceiver {
        fn send(&mut self, frame: &[u8]) -> Result<()> {
            let mut expected = self.requests.pop_front().expect("unexpected request");
            expected.resize(64, 0);
            assert_eq!(frame, expected);
            Ok(())
        }
        fn receive(&mut self, _: Duration) -> Result<Vec<u8>> {
            self.replies.pop_front().ok_or(Error::Timeout)
        }
    }

    struct WiredHeadset {
        exchanges: VecDeque<(Vec<u8>, Vec<Vec<u8>>)>,
        replies: VecDeque<Vec<u8>>,
    }

    impl Transport for WiredHeadset {
        fn send(&mut self, frame: &[u8]) -> Result<()> {
            assert!(self.replies.is_empty(), "previous reply was not consumed");
            let (mut expected, replies) = self.exchanges.pop_front().expect("unexpected request");
            expected.resize(64, 0);
            assert_eq!(frame, expected);
            self.replies = replies.into();
            Ok(())
        }

        fn receive(&mut self, _: Duration) -> Result<Vec<u8>> {
            self.replies.pop_front().ok_or(Error::Timeout)
        }
    }

    fn lighting_exchanges(current: [u8; 10], flags: u8) -> Vec<(Vec<u8>, Vec<Vec<u8>>)> {
        let swid = SOFTWARE_ID;
        let mut current_reply = vec![0x50, 2, 13, 0, 7, 0x20 | swid];
        current_reply.extend(current);
        vec![
            (
                vec![0x50, 2, 5, 0, 0, swid, 6, 0x21],
                vec![vec![0x50, 2, 6, 0, 0, swid, 7, 0, 1]],
            ),
            (
                vec![0x50, 2, 3, 0, 7, swid],
                vec![vec![0x50, 2, 7, 0, 7, swid, 0, 1, 0x12, 0x34]],
            ),
            (
                vec![0x50, 2, 4, 0, 7, 0x10 | swid, 0],
                vec![vec![
                    0x50,
                    2,
                    12,
                    0,
                    7,
                    0x10 | swid,
                    2,
                    0,
                    0,
                    0,
                    flags,
                    0,
                    4,
                    0,
                    7,
                ]],
            ),
            (vec![0x50, 2, 4, 0, 7, 0x20 | swid, 0], vec![current_reply]),
        ]
    }

    fn wired_lighting_fixture(exchanges: Vec<(Vec<u8>, Vec<Vec<u8>>)>) -> Centurion<WiredHeadset> {
        let swid = SOFTWARE_ID;
        let mut queue = VecDeque::from([(
            vec![0x50, 2, 5, 0, 0, swid, 0, 3],
            vec![vec![0x50, 2, 6, 0, 0, swid, 0, 0, 0]],
        )]);
        queue.extend(exchanges);
        Centurion::connect_until(
            WiredHeadset {
                exchanges: queue,
                replies: VecDeque::new(),
            },
            Framing::G522Wired([0x50, 2]),
            None,
        )
        .unwrap()
    }

    fn animated_lighting_exchanges(current: [u8; 10]) -> Vec<(Vec<u8>, Vec<Vec<u8>>)> {
        let swid = SOFTWARE_ID;
        let mut exchanges = lighting_exchanges(current, 1);
        exchanges[2].1 = vec![vec![
            0x50,
            2,
            28,
            0,
            7,
            0x10 | swid,
            6,
            0,
            0,
            0,
            1,
            0,
            1,
            0,
            0x0e,
            0,
            2,
            0,
            0x7f,
            0,
            3,
            0,
            7,
            0,
            4,
            0,
            7,
            0,
            5,
            0,
            0,
        ]];
        exchanges
    }

    fn custom_name_exchange(reply: &[u8]) -> (Vec<u8>, Vec<Vec<u8>>) {
        let mut frame = vec![0x50, 2, (3 + reply.len()) as u8, 0, 7, 0x40 | SOFTWARE_ID];
        frame.extend(reply);
        (vec![0x50, 2, 3, 0, 7, 0x40 | SOFTWARE_ID], vec![frame])
    }

    #[test]
    fn g522_animated_effects_round_trip_every_native_parameter() {
        let swid = SOFTWARE_ID;
        let cases = [
            (
                Lighting {
                    effect: LightingEffect::Cycle,
                    brightness: 37,
                    period_ms: 0x1234,
                    saturation: Some(72),
                    ..Lighting::default()
                },
                [0, 0, 1, 37, 0x12, 0x34, 72, 0, 0, 0],
                6,
            ),
            (
                Lighting {
                    effect: LightingEffect::Wave,
                    brightness: 55,
                    period_ms: 0x2345,
                    saturation: Some(45),
                    wave_direction: Some(LightingWaveDirection::ReverseVertical),
                    ..Lighting::default()
                },
                [0, 0, 2, 55, 0x23, 0x45, 45, 3, 0, 0],
                7,
            ),
            (
                Lighting {
                    effect: LightingEffect::Breathing,
                    color: [35, 100, 150],
                    brightness: 59,
                    period_ms: 0x3456,
                    ..Lighting::default()
                },
                [0, 0, 3, 35, 100, 150, 59, 0x34, 0x56, 0],
                8,
            ),
            (
                Lighting {
                    effect: LightingEffect::Signature,
                    color: [0, 184, 252],
                    secondary_color: Some([255, 0, 171]),
                    brightness: 72,
                    ..Lighting::default()
                },
                [0, 0, 4, 0, 184, 252, 255, 0, 171, 72],
                9,
            ),
        ];
        for (lighting, parameters, mismatch_index) in cases {
            for mismatch in [false, true] {
                let mut exchanges = animated_lighting_exchanges([0; 10]);
                let mut write = vec![0x50, 2, 13, 0, 7, 0x30 | swid];
                write.extend(parameters);
                exchanges.push((write, vec![vec![0x50, 2, 3, 0, 7, 0x30 | swid]]));
                let mut readback = parameters;
                if mismatch {
                    readback[mismatch_index] ^= 1;
                }
                exchanges.extend(animated_lighting_exchanges(readback));
                let mut client = wired_lighting_fixture(exchanges);
                let result = client.set_lighting(&ZoneLighting {
                    location: 0x1234,
                    lighting: lighting.clone(),
                });
                assert_eq!(result.is_err(), mismatch);
                assert!(client.transport.exchanges.is_empty());
            }
            let mut exchanges = animated_lighting_exchanges(parameters);
            exchanges.push(custom_name_exchange(b"\x06My RGB"));
            let mut reader = wired_lighting_fixture(exchanges);
            let live = reader.read_lighting().unwrap();
            assert_eq!(live.current_lighting(), Some(lighting));
            assert_eq!(live.custom_name.as_deref(), Some("My RGB"));
        }
    }

    #[test]
    fn g522_stored_custom_effect_uses_native_selector_without_writing_pattern_data() {
        let swid = SOFTWARE_ID;
        let custom = Lighting {
            effect: LightingEffect::Custom,
            ..Lighting::default()
        };
        for mismatch in [false, true] {
            let mut exchanges = animated_lighting_exchanges([0; 10]);
            exchanges.push((
                vec![0x50, 2, 13, 0, 7, 0x30 | swid, 0, 0, 5, 0, 0, 0, 0, 0, 0, 0],
                vec![vec![0x50, 2, 3, 0, 7, 0x30 | swid]],
            ));
            // The native decoder uses only the cluster and custom effect ID.
            let current = [0, 0, if mismatch { 4 } else { 5 }, 9, 8, 7, 6, 5, 4, 3];
            exchanges.extend(animated_lighting_exchanges(current));
            let mut client = wired_lighting_fixture(exchanges);
            let result = client.set_lighting(&ZoneLighting {
                location: 0x1234,
                lighting: custom.clone(),
            });
            assert_eq!(result.is_err(), mismatch);
            assert!(client.transport.exchanges.is_empty());
        }
        let mut exchanges = animated_lighting_exchanges([0, 0, 5, 9, 8, 7, 6, 5, 4, 3]);
        exchanges.push(custom_name_exchange(b"\x06My RGB\x00"));
        let mut reader = wired_lighting_fixture(exchanges);
        let live = reader.read_lighting().unwrap();
        assert_eq!(live.custom_name.as_deref(), Some("My RGB"));
        assert_eq!(live.current_lighting(), Some(custom));
        assert!(live.available_effects().contains(&LightingEffect::Custom));
        assert!(reader.transport.exchanges.is_empty());

        for reply in [&[][..], b"\x05abc", b"\x03a\x00b", b"\x01\xff"] {
            assert!(parse_custom_lighting_name(reply).is_none());
        }
        assert_eq!(parse_custom_lighting_name(b"\x00").as_deref(), Some(""));
        assert_eq!(
            parse_custom_lighting_name(b"\x02\xc3\xa9").as_deref(),
            Some("é")
        );
    }

    #[test]
    fn g522_animated_effects_require_advertised_parameters_and_direction() {
        let mut live = HeadsetLighting {
            location: 0,
            effects: BTreeMap::from([(0, 1), (1, 0x06), (2, 0x17), (3, 0x03), (4, 0x05)]),
            current: [0; 10],
            custom_name: None,
        };
        assert_eq!(
            live.available_effects(),
            [
                LightingEffect::Off,
                LightingEffect::Static,
                LightingEffect::Wave
            ]
        );
        assert_eq!(live.wave_directions(), [LightingWaveDirection::Vertical]);
        assert_eq!(
            live.wave_direction_or_default(None),
            Some(LightingWaveDirection::Vertical)
        );
        let mut lighting = Lighting {
            effect: LightingEffect::Wave,
            period_ms: 500,
            brightness: 65,
            saturation: Some(40),
            ..Lighting::default()
        };
        assert_eq!(
            live.encode_effect(&lighting).unwrap().0,
            [0, 0, 2, 65, 1, 244, 40, 1, 0, 0]
        );
        lighting.wave_direction = Some(LightingWaveDirection::Horizontal);
        assert!(live.encode_effect(&lighting).is_err());
        lighting.wave_direction = Some(LightingWaveDirection::Vertical);
        lighting.saturation = Some(101);
        assert!(live.encode_effect(&lighting).is_err());

        live.effects.insert(2, 0x7f);
        lighting.saturation = Some(40);
        lighting.wave_direction = None;
        assert_eq!(
            live.wave_direction_or_default(None),
            Some(LightingWaveDirection::Horizontal)
        );
        assert_eq!(live.encode_effect(&lighting).unwrap().0[7], 0);
        lighting.wave_direction = Some(LightingWaveDirection::ReverseVertical);
        assert_eq!(
            live.wave_direction_or_default(lighting.wave_direction),
            lighting.wave_direction
        );
        assert_eq!(live.encode_effect(&lighting).unwrap().0[7], 3);
    }

    #[test]
    fn g522_lighting_off_and_static_use_color_readback() {
        use crate::model::{Lighting, LightingEffect, ZoneLighting};
        let swid = SOFTWARE_ID;
        let signature = [0, 0, 4, 0, 184, 252, 255, 0, 171, 100];
        for (effect, expected_color) in [
            (LightingEffect::Off, [0; 3]),
            (LightingEffect::Static, [50, 75, 100]),
        ] {
            for mismatch in [false, true] {
                let mut exchanges = lighting_exchanges(signature, 1);
                let mut write = vec![0x50, 2, 13, 0, 7, 0x30 | swid, 0, 0, 0];
                write.extend(expected_color);
                write.extend([0; 4]);
                exchanges.push((write, vec![vec![0x50, 2, 3, 0, 7, 0x30 | swid]]));
                let mut current = [0; 10];
                current[3..6].copy_from_slice(&expected_color);
                if mismatch {
                    current[3] ^= 1;
                }
                exchanges.extend(lighting_exchanges(current, 1));
                let mut client = wired_lighting_fixture(exchanges);
                let result = client.set_lighting(&ZoneLighting {
                    location: 0x1234,
                    lighting: Lighting {
                        effect,
                        color: [100, 150, 200],
                        brightness: 50,
                        ..Lighting::default()
                    },
                });
                assert_eq!(result.is_err(), mismatch);
                assert!(client.transport.exchanges.is_empty());
            }
        }
    }

    fn signature_exchange(function: u8, input: &[u8], output: &[u8]) -> (Vec<u8>, Vec<Vec<u8>>) {
        let swid = SOFTWARE_ID;
        let command = (function << 4) | swid;
        let mut request = vec![0x50, 2, 3 + input.len() as u8, 0, 7, command];
        request.extend(input);
        let mut reply = vec![0x50, 2, 3 + output.len() as u8, 0, 7, command];
        reply.extend(output);
        (request, vec![reply])
    }

    fn signature_inventory_exchanges(flags: u8) -> Vec<(Vec<u8>, Vec<Vec<u8>>)> {
        let swid = SOFTWARE_ID;
        vec![
            (
                vec![0x50, 2, 5, 0, 0, swid, 6, 0x22],
                vec![vec![0x50, 2, 6, 0, 0, swid, 7, 0, 1]],
            ),
            signature_exchange(0, &[], &[3, 0, 0, 0, flags, 0, 1, 0, flags, 0, 2, 0, flags]),
        ]
    }

    fn signature_read_exchanges(
        id: u8,
        brightness: u8,
        enabled: u8,
    ) -> [(Vec<u8>, Vec<Vec<u8>>); 2] {
        [
            signature_exchange(1, &[0, id], &[0, id, 0, 184, 252, 255, 0, 171, brightness]),
            signature_exchange(3, &[0, id], &[0, id, enabled]),
        ]
    }

    #[test]
    fn g522_lifecycle_effects_require_verified_identity_and_readback() {
        use crate::model::{SignatureLightingKind::*, SignatureLightingSettings};
        let saved = SignatureLightingSettings {
            enabled: false,
            color: [15, 20, 25],
            secondary_color: [40, 50, 60],
            brightness: 70,
        };
        for (selector, kind) in [(0, Startup), (1, Shutdown), (2, Passive)] {
            for mismatched in [false, true] {
                let mut exchanges = signature_inventory_exchanges(7);
                exchanges.extend(signature_read_exchanges(selector, 50, 1));
                exchanges.push(signature_exchange(
                    2,
                    &[0, selector, 15, 20, 25, 40, 50, 60, 70],
                    &[],
                ));
                exchanges.push(signature_exchange(4, &[0, selector, 0], &[]));
                exchanges.extend(signature_inventory_exchanges(7));
                exchanges.push(signature_exchange(
                    1,
                    &[0, selector],
                    &[0, selector, 15, 20, 25, 40, 50, 60, 70],
                ));
                exchanges.push(signature_exchange(
                    3,
                    &[0, selector],
                    &[0, selector, u8::from(mismatched)],
                ));
                let mut client = wired_lighting_fixture(exchanges);
                let result = client.set_signature_lighting(&BTreeMap::from([(kind, saved)]));
                assert_eq!(result.is_err(), mismatched);
                assert!(client.transport.exchanges.is_empty());
            }
        }
        let mut exchanges = signature_inventory_exchanges(3);
        exchanges.extend(signature_read_exchanges(0, 50, 1));
        let mut client = wired_lighting_fixture(exchanges);
        assert!(
            client
                .set_signature_lighting(&BTreeMap::from([(Startup, saved)]))
                .is_err()
        );
        assert!(client.transport.exchanges.is_empty());

        // A partial parameter inventory still permits a state-only write.
        let mut exchanges = signature_inventory_exchanges(3);
        exchanges.extend(signature_read_exchanges(2, 50, 1));
        exchanges.push(signature_exchange(4, &[0, 2, 0], &[]));
        exchanges.extend(signature_inventory_exchanges(3));
        exchanges.extend(signature_read_exchanges(2, 50, 0));
        let mut client = wired_lighting_fixture(exchanges);
        let state_only = SignatureLightingSettings {
            enabled: false,
            color: [0, 184, 252],
            secondary_color: [255, 0, 171],
            brightness: 50,
        };
        client
            .set_signature_lighting(&BTreeMap::from([(Passive, state_only)]))
            .unwrap();
        assert!(client.transport.exchanges.is_empty());

        let mut exchanges = signature_inventory_exchanges(7);
        exchanges.push(signature_exchange(
            1,
            &[0, 0],
            &[0, 1, 0, 184, 252, 255, 0, 171, 50],
        ));
        exchanges.push(signature_exchange(3, &[0, 0], &[0, 0, 1]));
        let mut client = wired_lighting_fixture(exchanges);
        assert!(
            client
                .set_signature_lighting(&BTreeMap::from([(Startup, saved)]))
                .is_err()
        );
        assert!(client.transport.exchanges.is_empty());

        let mut exchanges = signature_inventory_exchanges(7);
        exchanges.extend(signature_read_exchanges(0, 50, 1));
        exchanges.extend(signature_read_exchanges(1, 80, 0));
        exchanges.extend(signature_read_exchanges(2, 25, 1));
        let mut client = wired_lighting_fixture(exchanges);
        let read = client.read_signature_lighting(&mut Vec::new()).unwrap();
        assert_eq!(read[&Startup].settings.brightness, 50);
        assert!(!read[&Shutdown].settings.enabled);
        assert_eq!(read[&Passive].settings.secondary_color, [255, 0, 171]);
        assert!(client.transport.exchanges.is_empty());
    }

    #[test]
    fn g522_battery_saver_reads_and_verifies_native_state() {
        let swid = SOFTWARE_ID;
        let feature = |index, version| {
            (
                vec![0x50, 2, 5, 0, 0, swid, 6, 0x18],
                vec![vec![0x50, 2, 6, 0, 0, swid, index, 0, version]],
            )
        };
        let read = |index, state| {
            (
                vec![0x50, 2, 3, 0, index, swid],
                vec![vec![0x50, 2, 4, 0, index, swid, state]],
            )
        };
        for (before, requested, after, readback_version, accepted) in [
            (0, true, 1, 1, true),
            (1, false, 0, 1, true),
            (0, true, 0, 1, false),
            (0, true, 1, 2, false),
        ] {
            let value = u8::from(requested);
            let write = (
                vec![0x50, 2, 4, 0, 8, 0x10 | swid, value],
                vec![vec![0x50, 2, 3, 0, 8, 0x10 | swid]],
            );
            let mut client = wired_lighting_fixture(vec![
                feature(8, 1),
                read(8, before),
                write,
                feature(8, readback_version),
                read(8, after),
            ]);
            assert_eq!(client.set_battery_saver(requested).is_ok(), accepted);
            assert!(client.transport.exchanges.is_empty());
        }
        let mut unchanged = wired_lighting_fixture(vec![feature(8, 1), read(8, 1)]);
        unchanged.set_battery_saver(true).unwrap();
        assert!(unchanged.transport.exchanges.is_empty());
        for state in [2, 255] {
            let mut invalid = wired_lighting_fixture(vec![feature(8, 1), read(8, state)]);
            assert!(invalid.set_battery_saver(true).is_err());
            assert!(invalid.transport.exchanges.is_empty());
        }
        let mut absent = wired_lighting_fixture(vec![feature(0, 0)]);
        assert!(absent.set_battery_saver(true).is_err());
        assert!(absent.transport.exchanges.is_empty());
    }

    #[test]
    fn g522_battery_saver_uses_addressed_receiver_frames() {
        let swid = SOFTWARE_ID;
        let feature = vec![0x50, 0x23, 10, 0, 3, 0x10 | swid, 0, 5, 0, 0, swid, 6, 0x18];
        let feature_reply = vec![0x50, 0x23, 11, 0, 3, 0x10, 0, 6, 0, 0, swid, 8, 0, 1];
        let read = vec![0x50, 0x23, 8, 0, 3, 0x10 | swid, 0, 3, 0, 8, swid];
        let read_reply = |state| vec![0x50, 0x23, 9, 0, 3, 0x10, 0, 4, 0, 8, swid, state];
        for (before, after) in [(0, 1), (1, 0)] {
            let transport = AddressedReceiver {
                requests: VecDeque::from([
                    vec![0x50, 0x23, 5, 0, 0, swid, 0, 3],
                    feature.clone(),
                    read.clone(),
                    vec![
                        0x50,
                        0x23,
                        9,
                        0,
                        3,
                        0x10 | swid,
                        0,
                        4,
                        0,
                        8,
                        0x10 | swid,
                        after,
                    ],
                    feature.clone(),
                    read.clone(),
                ]),
                replies: VecDeque::from([
                    vec![0x50, 0x23, 6, 0, 0, swid, 3, 0, 1],
                    feature_reply.clone(),
                    read_reply(before),
                    vec![0x50, 0x23, 8, 0, 3, 0x10, 0, 3, 0, 8, 0x10 | swid],
                    feature_reply.clone(),
                    read_reply(after),
                ]),
            };
            let mut client = Centurion::connect_until(transport, Framing::G522, None).unwrap();
            client.set_battery_saver(after == 1).unwrap();
            assert!(client.transport.requests.is_empty());
            assert!(client.transport.replies.is_empty());
        }
    }

    #[test]
    fn g522_mic_led_reads_and_verifies_native_state() {
        let swid = SOFTWARE_ID;
        let feature = |index, version| {
            (
                vec![0x50, 2, 5, 0, 0, swid, 6, 1],
                vec![vec![0x50, 2, 6, 0, 0, swid, index, 0, version]],
            )
        };
        let read = |index, state| {
            (
                vec![0x50, 2, 3, 0, index, 0x30 | swid],
                vec![vec![0x50, 2, 4, 0, index, 0x30 | swid, state]],
            )
        };
        for (before, requested, after, readback_version, accepted) in [
            (0, true, 1, 1, true),
            (1, false, 0, 1, true),
            (0, true, 0, 1, false),
            (0, true, 1, 2, false),
        ] {
            let value = u8::from(requested);
            let write = (
                vec![0x50, 2, 4, 0, 8, 0x20 | swid, value],
                vec![vec![0x50, 2, 3, 0, 8, 0x20 | swid]],
            );
            let mut client = wired_lighting_fixture(vec![
                feature(8, 1),
                read(8, before),
                write,
                feature(8, readback_version),
                read(8, after),
            ]);
            assert_eq!(client.set_mic_led(requested).is_ok(), accepted);
            assert!(client.transport.exchanges.is_empty());
        }
        let mut unchanged = wired_lighting_fixture(vec![feature(8, 1), read(8, 1)]);
        unchanged.set_mic_led(true).unwrap();
        assert!(unchanged.transport.exchanges.is_empty());
        for state in [2, 255] {
            let mut invalid = wired_lighting_fixture(vec![feature(8, 1), read(8, state)]);
            assert!(invalid.set_mic_led(true).is_err());
            assert!(invalid.transport.exchanges.is_empty());
        }
        let mut absent = wired_lighting_fixture(vec![feature(0, 0)]);
        assert!(absent.set_mic_led(true).is_err());
        assert!(absent.transport.exchanges.is_empty());
    }

    #[test]
    fn g522_mic_led_uses_addressed_receiver_frames() {
        let swid = SOFTWARE_ID;
        let feature = vec![0x50, 0x23, 10, 0, 3, 0x10 | swid, 0, 5, 0, 0, swid, 6, 1];
        let feature_reply = vec![0x50, 0x23, 11, 0, 3, 0x10, 0, 6, 0, 0, swid, 8, 0, 1];
        let read = vec![0x50, 0x23, 8, 0, 3, 0x10 | swid, 0, 3, 0, 8, 0x30 | swid];
        let read_reply = |state| vec![0x50, 0x23, 9, 0, 3, 0x10, 0, 4, 0, 8, 0x30 | swid, state];
        for (before, after) in [(0, 1), (1, 0)] {
            let transport = AddressedReceiver {
                requests: VecDeque::from([
                    vec![0x50, 0x23, 5, 0, 0, swid, 0, 3],
                    feature.clone(),
                    read.clone(),
                    vec![
                        0x50,
                        0x23,
                        9,
                        0,
                        3,
                        0x10 | swid,
                        0,
                        4,
                        0,
                        8,
                        0x20 | swid,
                        after,
                    ],
                    feature.clone(),
                    read.clone(),
                ]),
                replies: VecDeque::from([
                    vec![0x50, 0x23, 6, 0, 0, swid, 3, 0, 1],
                    feature_reply.clone(),
                    read_reply(before),
                    vec![0x50, 0x23, 8, 0, 3, 0x10, 0, 3, 0, 8, 0x20 | swid],
                    feature_reply.clone(),
                    read_reply(after),
                ]),
            };
            let mut client = Centurion::connect_until(transport, Framing::G522, None).unwrap();
            client.set_mic_led(after == 1).unwrap();
            assert!(client.transport.requests.is_empty());
            assert!(client.transport.replies.is_empty());
        }
    }

    #[test]
    fn g522_mute_read_uses_bit_zero_and_keeps_led_independent() {
        let swid = SOFTWARE_ID;
        for (led, mute, expected_led, expected_mute) in [
            (0, vec![0x80], Some(false), Some(false)),
            (1, vec![0x81, 0x7f], Some(true), Some(true)),
            (2, vec![1], None, Some(true)),
            (1, vec![], Some(true), None),
        ] {
            let mut mute_reply = vec![0x50, 2, (3 + mute.len()) as u8, 0, 8, swid];
            mute_reply.extend(mute);
            let mut client = wired_lighting_fixture(vec![
                (
                    vec![0x50, 2, 5, 0, 0, swid, 6, 1],
                    vec![vec![0x50, 2, 6, 0, 0, swid, 8, 0, 1]],
                ),
                (
                    vec![0x50, 2, 3, 0, 8, 0x30 | swid],
                    vec![vec![0x50, 2, 4, 0, 8, 0x30 | swid, led]],
                ),
                (vec![0x50, 2, 3, 0, 8, swid], vec![mute_reply]),
            ]);
            let mut diagnostics = Vec::new();
            assert_eq!(
                client.read_g522_mic_controls(&mut diagnostics).unwrap(),
                (expected_led, expected_mute)
            );
            assert_eq!(
                diagnostics.len(),
                usize::from(expected_led.is_none() || expected_mute.is_none())
            );
            assert!(client.transport.exchanges.is_empty());
        }
    }

    #[test]
    fn g522_wireless_mute_read_uses_addressed_receiver() {
        let swid = SOFTWARE_ID;
        let transport = AddressedReceiver {
            requests: VecDeque::from([
                vec![0x50, 0x23, 5, 0, 0, swid, 0, 3],
                vec![0x50, 0x23, 10, 0, 3, 0x10 | swid, 0, 5, 0, 0, swid, 6, 1],
                vec![0x50, 0x23, 8, 0, 3, 0x10 | swid, 0, 3, 0, 8, 0x30 | swid],
                vec![0x50, 0x23, 8, 0, 3, 0x10 | swid, 0, 3, 0, 8, swid],
            ]),
            replies: VecDeque::from([
                vec![0x50, 0x23, 6, 0, 0, swid, 3, 0, 1],
                vec![0x50, 0x23, 11, 0, 3, 0x10, 0, 6, 0, 0, swid, 8, 0, 1],
                vec![0x50, 0x23, 9, 0, 3, 0x10, 0, 4, 0, 8, 0x30 | swid, 0],
                vec![0x50, 0x23, 9, 0, 3, 0x10, 0, 4, 0, 8, swid, 1],
            ]),
        };
        let mut client = Centurion::connect_until(transport, Framing::G522, None).unwrap();
        let mut diagnostics = Vec::new();
        assert_eq!(
            client.read_g522_mic_controls(&mut diagnostics).unwrap(),
            (Some(false), Some(true))
        );
        assert!(diagnostics.is_empty());
        assert!(client.transport.requests.is_empty());
        assert!(client.transport.replies.is_empty());
    }

    fn prompt_feature_exchange(index: u8, version: u8) -> (Vec<u8>, Vec<Vec<u8>>) {
        let swid = SOFTWARE_ID;
        (
            vec![0x50, 2, 5, 0, 0, swid, 6, 0x0b],
            vec![vec![0x50, 2, 6, 0, 0, swid, index, 0, version]],
        )
    }

    fn prompt_exchange(function: u8, params: &[u8], reply: &[u8]) -> (Vec<u8>, Vec<Vec<u8>>) {
        let command = (function << 4) | SOFTWARE_ID;
        let mut frame = vec![0x50, 2, (3 + params.len()) as u8, 0, 8, command];
        frame.extend(params);
        let mut response = vec![0x50, 2, (3 + reply.len()) as u8, 0, 8, command];
        response.extend(reply);
        (frame, vec![response])
    }

    #[test]
    fn g522_prompt_frequency_uses_all_three_native_states() {
        use crate::model::HeadsetPromptFrequency as Frequency;
        for (requested, native) in [
            (Frequency::Disabled, 0),
            (Frequency::Enabled, 1),
            (Frequency::Partial, 2),
        ] {
            for mismatch in [false, true] {
                let before = (native + 1) % 3;
                let mut client = wired_lighting_fixture(vec![
                    prompt_feature_exchange(8, 1),
                    prompt_exchange(0, &[], &[before]),
                    prompt_exchange(1, &[native], &[]),
                    prompt_feature_exchange(8, 1),
                    prompt_exchange(0, &[], &[if mismatch { before } else { native }]),
                ]);
                assert_eq!(client.set_prompt_frequency(requested).is_ok(), !mismatch);
                assert!(client.transport.exchanges.is_empty());
            }
        }
        let mut invalid = wired_lighting_fixture(vec![
            prompt_feature_exchange(8, 1),
            prompt_exchange(0, &[], &[3]),
        ]);
        assert!(invalid.set_prompt_frequency(Frequency::Enabled).is_err());
        assert!(invalid.transport.exchanges.is_empty());
        let mut unchanged = wired_lighting_fixture(vec![
            prompt_feature_exchange(8, 1),
            prompt_exchange(0, &[], &[2]),
        ]);
        unchanged.set_prompt_frequency(Frequency::Partial).unwrap();
        assert!(unchanged.transport.exchanges.is_empty());
    }

    #[test]
    fn g522_prompt_sound_uses_reported_big_endian_inventory() {
        use crate::model::HeadsetPromptSound as Sound;
        let inventory = [3, 0, 0, 0, 1, 0, 2];
        let observed = |current: u8| {
            vec![
                prompt_feature_exchange(8, 1),
                prompt_exchange(3, &[], &inventory),
                prompt_exchange(4, &[], &[0, current]),
            ]
        };
        for mismatch in [false, true] {
            let mut exchanges = observed(0);
            exchanges.push(prompt_exchange(5, &[0, 2], &[]));
            exchanges.extend(observed(if mismatch { 1 } else { 2 }));
            let mut client = wired_lighting_fixture(exchanges);
            assert_eq!(
                client.set_prompt_sound(Sound::EnglishVoice2).is_ok(),
                !mismatch
            );
            assert!(client.transport.exchanges.is_empty());
        }
        let mut unavailable = wired_lighting_fixture(vec![
            prompt_feature_exchange(8, 1),
            prompt_exchange(3, &[], &[2, 0, 0, 0, 1]),
            prompt_exchange(4, &[], &[0, 0]),
        ]);
        assert!(unavailable.set_prompt_sound(Sound::EnglishVoice2).is_err());
        assert!(unavailable.transport.exchanges.is_empty());
        for invalid in [&[2, 0, 0][..], &[2, 0, 1, 0, 1][..]] {
            let mut client = wired_lighting_fixture(vec![
                prompt_feature_exchange(8, 1),
                prompt_exchange(3, &[], invalid),
            ]);
            assert!(client.set_prompt_sound(Sound::EnglishVoice2).is_err());
            assert!(client.transport.exchanges.is_empty());
        }
        let mut unchanged = wired_lighting_fixture(observed(1));
        unchanged.set_prompt_sound(Sound::EnglishVoice1).unwrap();
        assert!(unchanged.transport.exchanges.is_empty());
        let mut partial = wired_lighting_fixture(vec![
            prompt_feature_exchange(8, 1),
            prompt_exchange(0, &[], &[2]),
            prompt_exchange(3, &[], &[2, 0, 0, 0, 1]),
            prompt_exchange(4, &[], &[0, 3]),
        ]);
        let mut diagnostics = Vec::new();
        let (frequency, sound) = partial.read_audio_prompts(&mut diagnostics).unwrap();
        assert_eq!(
            frequency,
            Some(crate::model::HeadsetPromptFrequency::Partial)
        );
        assert!(sound.is_none() && diagnostics.len() == 1);
        assert!(partial.transport.exchanges.is_empty());
    }

    #[test]
    fn optional_custom_name_failure_preserves_signature_state() {
        let swid = SOFTWARE_ID;
        let mut exchanges: Vec<_> = [[1, 4], [6, 4], [1, 8], [2, 0x0d]]
            .into_iter()
            .map(|[high, low]| {
                (
                    vec![0x50, 2, 5, 0, 0, swid, high, low],
                    vec![vec![0x50, 2, 6, 0, 0, swid, 0, 0, 0]],
                )
            })
            .collect();
        exchanges.extend(animated_lighting_exchanges([0, 0, 5, 0, 0, 0, 0, 0, 0, 0]));
        exchanges.extend(signature_inventory_exchanges(7));
        for selector in 0..3 {
            exchanges.extend(signature_read_exchanges(selector, 50, 1));
        }
        exchanges.push((
            vec![0x50, 2, 5, 0, 0, swid, 6, 0x18],
            vec![vec![0x50, 2, 6, 0, 0, swid, 0, 0, 0]],
        ));
        exchanges.push((
            vec![0x50, 2, 5, 0, 0, swid, 6, 0x0b],
            vec![vec![0x50, 2, 6, 0, 0, swid, 0, 0, 0]],
        ));
        exchanges.push((
            vec![0x50, 2, 5, 0, 0, swid, 6, 1],
            vec![vec![0x50, 2, 6, 0, 0, swid, 8, 0, 1]],
        ));
        exchanges.push((
            vec![0x50, 2, 3, 0, 8, 0x30 | swid],
            vec![vec![0x50, 2, 4, 0, 8, 0x30 | swid, 0]],
        ));
        exchanges.push((
            vec![0x50, 2, 3, 0, 8, swid],
            vec![vec![0x50, 2, 4, 0, 8, swid, 1]],
        ));
        exchanges.push((vec![0x50, 2, 3, 0, 7, 0x40 | swid], vec![]));
        let mut client = wired_lighting_fixture(exchanges);
        let state = client.state().unwrap();
        assert_eq!(state.lighting.unwrap().custom_name, None);
        assert_eq!(state.mic_led, Some(false));
        assert_eq!(state.hardware_mic_muted, Some(true));
        assert_eq!(state.signature_lighting.len(), 3);
        assert!(
            state
                .signature_lighting
                .values()
                .all(|reading| reading.settings.enabled)
        );
        assert!(!client.healthy);
        assert!(client.transport.exchanges.is_empty());
    }

    #[test]
    fn g522_apply_skips_only_initially_absent_headset_features() {
        let swid = SOFTWARE_ID;
        let feature = |id: u16, index, version| {
            let [high, low] = id.to_be_bytes();
            (
                vec![0x50, 2, 5, 0, 0, swid, high, low],
                vec![vec![0x50, 2, 6, 0, 0, swid, index, 0, version]],
            )
        };
        let mut absent = wired_lighting_fixture(vec![feature(0x0604, 0, 0), feature(0x0108, 0, 0)]);
        assert!(!absent.apply_sidetone(67).unwrap());
        assert!(!absent.apply_sleep_minutes(75).unwrap());
        assert!(absent.transport.exchanges.is_empty());
        assert!(absent.healthy);

        let mut rejected = wired_lighting_fixture(vec![
            feature(0x0108, 8, 4),
            (
                vec![0x50, 2, 3, 0, 8, swid],
                vec![vec![0x50, 2, 6, 0, 8, swid, 25, 4, 6]],
            ),
            (
                vec![0x50, 2, 6, 0, 8, 0x10 | swid, 75, 4, 6],
                vec![vec![0x50, 2, 3, 0, 8, 0x10 | swid]],
            ),
            feature(0x0108, 0, 0),
        ]);
        assert!(rejected.apply_sleep_minutes(75).is_err());
        assert!(rejected.transport.exchanges.is_empty());
        let mut failed_discovery =
            wired_lighting_fixture(vec![(vec![0x50, 2, 5, 0, 0, swid, 6, 4], vec![])]);
        assert!(failed_discovery.apply_sidetone(67).is_err());
        assert!(failed_discovery.transport.exchanges.is_empty());
    }

    #[test]
    fn g522_lighting_only_read_keeps_verified_state() {
        let swid = SOFTWARE_ID;
        let mut exchanges: Vec<_> = [[1, 4], [6, 4], [1, 8], [2, 0x0d]]
            .into_iter()
            .map(|[high, low]| {
                (
                    vec![0x50, 2, 5, 0, 0, swid, high, low],
                    vec![vec![0x50, 2, 6, 0, 0, swid, 0, 0, 0]],
                )
            })
            .collect();
        exchanges.extend(lighting_exchanges([0; 10], 1));
        exchanges.push((
            vec![0x50, 2, 5, 0, 0, swid, 6, 0x22],
            vec![vec![0x50, 2, 6, 0, 0, swid, 0, 0, 0]],
        ));
        exchanges.push((
            vec![0x50, 2, 5, 0, 0, swid, 6, 0x18],
            vec![vec![0x50, 2, 6, 0, 0, swid, 0, 0, 0]],
        ));
        exchanges.push((
            vec![0x50, 2, 5, 0, 0, swid, 6, 0x0b],
            vec![vec![0x50, 2, 6, 0, 0, swid, 0, 0, 0]],
        ));
        exchanges.push((
            vec![0x50, 2, 5, 0, 0, swid, 6, 1],
            vec![vec![0x50, 2, 6, 0, 0, swid, 0, 0, 0]],
        ));
        let mut client = wired_lighting_fixture(exchanges);
        let state = client.state().unwrap();
        assert_eq!(state.lighting.unwrap().fixed_color(), Some([0; 3]));
        assert!(
            state.battery.is_none() && state.sidetone.is_none() && state.sleep_minutes.is_none()
        );
        assert!(client.transport.exchanges.is_empty());
    }

    #[test]
    fn g522_lighting_rejects_unadvertised_color_and_stale_zone() {
        use crate::model::{Lighting, ZoneLighting};
        for (location, flags) in [(0x1234, 0), (0x1235, 1)] {
            let mut client = wired_lighting_fixture(lighting_exchanges([0; 10], flags));
            assert!(
                client
                    .set_lighting(&ZoneLighting {
                        location,
                        lighting: Lighting::default(),
                    })
                    .is_err()
            );
            assert!(client.transport.exchanges.is_empty());
        }
    }

    #[test]
    fn g522_lighting_requires_complete_reported_layout() {
        let swid = SOFTWARE_ID;
        let valid = lighting_exchanges([0; 10], 1);
        let mut client = wired_lighting_fixture(valid.clone());
        let lighting = client.read_lighting().unwrap();
        assert_eq!(lighting.location, 0x1234);
        assert_eq!(lighting.effects.keys().copied().collect::<Vec<_>>(), [0, 4]);
        assert!(lighting.supports_static());
        assert_eq!(lighting.fixed_color(), Some([0; 3]));
        for (count, reply) in [
            (2, vec![0x50, 2, 7, 0, 7, swid, 0, 2, 0x12, 0x34]),
            (3, vec![0x50, 2, 8, 0, 7, 0x10 | swid, 2, 0, 0, 0, 1]),
            (
                4,
                vec![0x50, 2, 13, 0, 7, 0x20 | swid, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0],
            ),
        ] {
            let mut exchanges = valid[..count].to_vec();
            exchanges[count - 1].1 = vec![reply];
            let mut client = wired_lighting_fixture(exchanges);
            assert!(client.read_lighting().is_err());
            assert!(client.transport.exchanges.is_empty());
        }
    }

    #[test]
    fn wired_g522_learns_address_and_uses_direct_readback() {
        let swid = SOFTWARE_ID;
        let mut transport = WiredHeadset {
            exchanges: VecDeque::from([
                (vec![0x50, 0, 6, 0, 0, 0x10, 0, 0, 0], vec![]),
                (
                    vec![0x50, 1, 6, 0, 0, 0x10, 0, 0, 0],
                    vec![vec![0x50, 1, 4, 0, 0, 0x20, 1]],
                ),
                (
                    vec![0x50, 2, 6, 0, 0, 0x10, 0, 0, 0],
                    vec![
                        vec![0x50, 1, 5, 0, 0, 0x10, 2, 0],
                        vec![0x50, 2, 5, 0, 0, 0x10, 2, 0],
                    ],
                ),
                (
                    vec![0x50, 2, 5, 0, 0, swid, 0, 3],
                    vec![vec![0x50, 2, 6, 0, 0, swid, 0, 0, 0]],
                ),
                (
                    vec![0x50, 2, 5, 0, 0, swid, 1, 4],
                    vec![vec![0x50, 2, 6, 0, 0, swid, 9, 0, 1]],
                ),
                (
                    vec![0x50, 2, 3, 0, 9, swid],
                    vec![vec![0x50, 2, 6, 0, 9, swid, 73, 1, 2]],
                ),
                (
                    vec![0x50, 2, 5, 0, 0, swid, 1, 8],
                    vec![vec![0x50, 2, 6, 0, 0, swid, 8, 0, 4]],
                ),
                (
                    vec![0x50, 2, 3, 0, 8, swid],
                    vec![vec![0x50, 2, 6, 0, 8, swid, 25, 4, 6]],
                ),
                (
                    vec![0x50, 2, 6, 0, 8, 0x10 | swid, 75, 4, 6],
                    vec![vec![0x50, 2, 3, 0, 8, 0x10 | swid]],
                ),
                (
                    vec![0x50, 2, 5, 0, 0, swid, 1, 8],
                    vec![vec![0x50, 2, 6, 0, 0, swid, 8, 0, 4]],
                ),
                (
                    vec![0x50, 2, 3, 0, 8, swid],
                    vec![vec![0x50, 2, 6, 0, 8, swid, 75, 4, 6]],
                ),
            ]),
            replies: VecDeque::new(),
        };
        let deadline = Instant::now() + Duration::from_secs(2);
        let framing = Centurion::probe_wired_framing(&mut transport, deadline).unwrap();
        assert_eq!(framing, Framing::G522Wired([0x50, 2]));
        let mut client = Centurion::connect_until(transport, framing, Some(deadline)).unwrap();
        assert_eq!(client.battery().unwrap(), (73, true));
        client.set_sleep_minutes(75).unwrap();
        assert!(client.transport.exchanges.is_empty());
        assert!(client.transport.replies.is_empty());
    }

    #[test]
    fn wired_g522_refuses_an_unexpected_bridge() {
        let swid = SOFTWARE_ID;
        let transport = WiredHeadset {
            exchanges: VecDeque::from([(
                vec![0x50, 2, 5, 0, 0, swid, 0, 3],
                vec![vec![0x50, 2, 6, 0, 0, swid, 3, 0, 1]],
            )]),
            replies: VecDeque::new(),
        };
        assert!(matches!(
            Centurion::connect_until(transport, Framing::G522Wired([0x50, 2]), None),
            Err(Error::Protocol(_))
        ));
    }

    #[test]
    fn wired_g522_probe_has_a_finite_address_and_time_budget() {
        let mut transport = WiredHeadset {
            exchanges: (0..=u8::MAX)
                .map(|address| (vec![0x50, address, 6, 0, 0, 0x10, 0, 0, 0], vec![]))
                .collect(),
            replies: VecDeque::new(),
        };
        assert!(matches!(
            Centurion::probe_wired_framing(&mut transport, Instant::now() + Duration::from_secs(2)),
            Err(Error::Unavailable(_))
        ));
        assert!(transport.exchanges.is_empty());
        assert!(matches!(
            Centurion::probe_wired_framing(&mut transport, Instant::now()),
            Err(Error::Timeout)
        ));
    }

    #[test]
    fn g522_battery_uses_addressed_frames_and_discovers_feature_indexes() {
        let swid = SOFTWARE_ID;
        for sleep in [None, Some(75)] {
            let mut transport = AddressedReceiver {
                requests: VecDeque::from([
                    vec![0x50, 0x23, 5, 0, 0, swid, 0, 3],
                    vec![0x50, 0x23, 10, 0, 3, 0x10 | swid, 0, 5, 0, 0, swid, 1, 4],
                    vec![0x50, 0x23, 8, 0, 3, 0x10 | swid, 0, 3, 0, 5, swid],
                    vec![0x50, 0x23, 10, 0, 3, 0x10 | swid, 0, 5, 0, 0, swid, 6, 4],
                    vec![0x50, 0x23, 10, 0, 3, 0x10 | swid, 0, 5, 0, 0, swid, 1, 8],
                ]),
                replies: VecDeque::from([
                    vec![0x50, 0x23, 6, 0, 0, swid, 3, 0, 1],
                    vec![0x50, 0x23, 3, 0, 3, 0x10 | swid],
                    vec![0x50, 0x23, 11, 0, 3, 0x10, 0, 6, 0, 0, swid, 5, 0, 1],
                    vec![0x50, 0x22, 11, 0, 3, 0x10, 0, 6, 0, 5, swid, 99, 0, 0],
                    vec![0x50, 0x23, 11, 0, 3, 0x10, 0, 6, 0, 5, swid, 73, 0, 1],
                    vec![0x50, 0x23, 11, 0, 3, 0x10, 0, 6, 0, 0, swid, 0, 0, 0],
                    vec![
                        0x50,
                        0x23,
                        11,
                        0,
                        3,
                        0x10,
                        0,
                        6,
                        0,
                        0,
                        swid,
                        if sleep.is_some() { 11 } else { 0 },
                        0,
                        4,
                    ],
                ]),
            };
            if let Some(minutes) = sleep {
                transport.requests.push_back(vec![
                    0x50,
                    0x23,
                    8,
                    0,
                    3,
                    0x10 | swid,
                    0,
                    3,
                    0,
                    11,
                    swid,
                ]);
                transport.replies.push_back(vec![
                    0x50, 0x23, 11, 0, 3, 0x10, 0, 6, 0, 11, swid, minutes, 2, 5,
                ]);
            }
            transport.requests.push_back(vec![
                0x50,
                0x23,
                10,
                0,
                3,
                0x10 | swid,
                0,
                5,
                0,
                0,
                swid,
                2,
                0x0d,
            ]);
            transport
                .replies
                .push_back(vec![0x50, 0x23, 11, 0, 3, 0x10, 0, 6, 0, 0, swid, 0, 0, 0]);
            transport.requests.push_back(vec![
                0x50,
                0x23,
                10,
                0,
                3,
                0x10 | swid,
                0,
                5,
                0,
                0,
                swid,
                6,
                0x21,
            ]);
            transport
                .replies
                .push_back(vec![0x50, 0x23, 11, 0, 3, 0x10, 0, 6, 0, 0, swid, 0, 0, 0]);
            transport.requests.push_back(vec![
                0x50,
                0x23,
                10,
                0,
                3,
                0x10 | swid,
                0,
                5,
                0,
                0,
                swid,
                6,
                0x22,
            ]);
            transport
                .replies
                .push_back(vec![0x50, 0x23, 11, 0, 3, 0x10, 0, 6, 0, 0, swid, 0, 0, 0]);
            transport.requests.push_back(vec![
                0x50,
                0x23,
                10,
                0,
                3,
                0x10 | swid,
                0,
                5,
                0,
                0,
                swid,
                6,
                0x18,
            ]);
            transport
                .replies
                .push_back(vec![0x50, 0x23, 11, 0, 3, 0x10, 0, 6, 0, 0, swid, 0, 0, 0]);
            transport.requests.push_back(vec![
                0x50,
                0x23,
                10,
                0,
                3,
                0x10 | swid,
                0,
                5,
                0,
                0,
                swid,
                6,
                0x0b,
            ]);
            transport
                .replies
                .push_back(vec![0x50, 0x23, 11, 0, 3, 0x10, 0, 6, 0, 0, swid, 0, 0, 0]);
            transport.requests.push_back(vec![
                0x50,
                0x23,
                10,
                0,
                3,
                0x10 | swid,
                0,
                5,
                0,
                0,
                swid,
                6,
                1,
            ]);
            transport
                .replies
                .push_back(vec![0x50, 0x23, 11, 0, 3, 0x10, 0, 6, 0, 0, swid, 0, 0, 0]);
            let mut client = Centurion::connect_until(transport, Framing::G522, None).unwrap();
            let state = client.state().unwrap();
            assert_eq!(state.battery, Some(73));
            assert!(state.charging);
            assert_eq!(state.sleep_minutes, sleep.map(u16::from));
            assert!(
                state.sidetone.is_none()
                    && state.onboard_eq.is_none()
                    && state.onboard_parametric_eq.is_none()
            );
            assert!(client.transport.requests.is_empty());
            assert!(client.transport.replies.is_empty());
        }
    }

    #[test]
    fn g522_sidetone_uses_advertised_steps_and_exact_readback() {
        let swid = SOFTWARE_ID;
        let open = vec![0x50, 0x23, 5, 0, 0, swid, 0, 3];
        let open_reply = vec![0x50, 0x23, 6, 0, 0, swid, 3, 0, 1];
        let feature = vec![0x50, 0x23, 10, 0, 3, 0x10 | swid, 0, 5, 0, 0, swid, 6, 4];
        let feature_reply = vec![0x50, 0x23, 11, 0, 3, 0x10, 0, 6, 0, 0, swid, 9, 0, 2];
        let get = vec![0x50, 0x23, 8, 0, 3, 0x10 | swid, 0, 3, 0, 9, swid];
        let get_reply = |count, mic, level| {
            vec![
                0x50, 0x23, 12, 0, 3, 0x10, 0, 7, 0, 9, swid, count, mic, 0xff, level,
            ]
        };
        let settings = vec![0x50, 0x23, 8, 0, 3, 0x10 | swid, 0, 3, 0, 9, 0x20 | swid];
        let settings_reply = vec![
            0x50,
            0x23,
            11,
            0,
            3,
            0x10,
            0,
            6,
            0,
            9,
            0x20 | swid,
            0,
            0,
            10,
        ];
        let set = vec![
            0x50,
            0x23,
            11,
            0,
            3,
            0x10 | swid,
            0,
            6,
            0,
            9,
            0x10 | swid,
            1,
            0xff,
            6,
        ];
        let set_reply = vec![0x50, 0x23, 8, 0, 3, 0x10, 0, 3, 0, 9, 0x10 | swid];
        for (verified, level) in [(true, 6), (false, 4)] {
            let transport = AddressedReceiver {
                requests: VecDeque::from([
                    open.clone(),
                    feature.clone(),
                    get.clone(),
                    settings.clone(),
                    set.clone(),
                    feature.clone(),
                    get.clone(),
                    settings.clone(),
                ]),
                replies: VecDeque::from([
                    open_reply.clone(),
                    feature_reply.clone(),
                    get_reply(1, 1, 2),
                    settings_reply.clone(),
                    set_reply.clone(),
                    feature_reply.clone(),
                    get_reply(1, 1, level),
                    settings_reply.clone(),
                ]),
            };
            let mut client = Centurion::connect_until(transport, Framing::G522, None).unwrap();
            assert_eq!(client.set_sidetone(67).is_ok(), verified);
            assert!(client.transport.requests.is_empty());
            assert!(client.transport.replies.is_empty());
        }
        // A multi-microphone configuration must never be treated as mic 1.
        for (count, mic) in [(2, 1), (1, 2)] {
            let transport = AddressedReceiver {
                requests: VecDeque::from([open.clone(), feature.clone(), get.clone()]),
                replies: VecDeque::from([
                    open_reply.clone(),
                    feature_reply.clone(),
                    get_reply(count, mic, 2),
                ]),
            };
            let mut client = Centurion::connect_until(transport, Framing::G522, None).unwrap();
            assert!(client.set_sidetone(67).is_err());
            assert!(client.transport.requests.is_empty());
        }
        let transport = AddressedReceiver {
            requests: VecDeque::from([open, feature, get, settings]),
            replies: VecDeque::from([
                open_reply,
                feature_reply,
                get_reply(1, 1, 6),
                settings_reply,
            ]),
        };
        let mut client = Centurion::connect_until(transport, Framing::G522, None).unwrap();
        assert_eq!(client.sidetone().unwrap(), 67);
    }

    #[test]
    fn g522_sleep_preserves_lighting_timers_and_verifies_the_complete_reply() {
        let swid = SOFTWARE_ID;
        let open = vec![0x50, 0x23, 5, 0, 0, swid, 0, 3];
        let open_reply = vec![0x50, 0x23, 6, 0, 0, swid, 3, 0, 1];
        let feature = vec![0x50, 0x23, 10, 0, 3, 0x10 | swid, 0, 5, 0, 0, swid, 1, 8];
        let feature_reply = |index, version| {
            vec![
                0x50, 0x23, 11, 0, 3, 0x10, 0, 6, 0, 0, swid, index, 0, version,
            ]
        };
        let get = |index| vec![0x50, 0x23, 8, 0, 3, 0x10 | swid, 0, 3, 0, index, swid];
        let get_reply = |index, timers: &[u8]| {
            let mut reply = vec![
                0x50,
                0x23,
                8 + timers.len() as u8,
                0,
                3,
                0x10,
                0,
                3 + timers.len() as u8,
                0,
                index,
                swid,
            ];
            reply.extend_from_slice(timers);
            reply
        };
        for (minutes, index, version, timers, expected) in [
            (90, 11, 4, [90, 2, 5], true),
            (0, 11, 4, [0, 2, 5], true),
            (90, 11, 4, [60, 2, 5], false),
            (90, 11, 4, [90, 3, 5], false),
            (90, 11, 5, [90, 2, 5], false),
            (90, 12, 4, [90, 2, 5], false),
        ] {
            let transport = AddressedReceiver {
                requests: VecDeque::from([
                    open.clone(),
                    feature.clone(),
                    get(11),
                    vec![
                        0x50,
                        0x23,
                        11,
                        0,
                        3,
                        0x10 | swid,
                        0,
                        6,
                        0,
                        11,
                        0x10 | swid,
                        minutes,
                        2,
                        5,
                    ],
                    feature.clone(),
                    get(index),
                ]),
                replies: VecDeque::from([
                    open_reply.clone(),
                    feature_reply(11, 4),
                    get_reply(11, &[30, 2, 5]),
                    vec![0x50, 0x23, 8, 0, 3, 0x10, 0, 3, 0, 11, 0x10 | swid],
                    feature_reply(index, version),
                    get_reply(index, &timers),
                ]),
            };
            let mut client = Centurion::connect_until(transport, Framing::G522, None).unwrap();
            assert_eq!(
                client.set_sleep_minutes(u16::from(minutes)).is_ok(),
                expected
            );
            assert!(client.transport.requests.is_empty());
            assert!(client.transport.replies.is_empty());
        }
        for (version, timers) in [
            (3, vec![30, 2, 5]),
            (4, vec![30, 2]),
            (4, vec![30, 2, 5, 1]),
            (4, vec![91, 2, 5]),
        ] {
            let transport = AddressedReceiver {
                requests: VecDeque::from([open.clone(), feature.clone(), get(11)]),
                replies: VecDeque::from([
                    open_reply.clone(),
                    feature_reply(11, version),
                    get_reply(11, &timers),
                ]),
            };
            let mut client = Centurion::connect_until(transport, Framing::G522, None).unwrap();
            assert!(client.set_sleep_minutes(90).is_err());
            assert!(client.transport.requests.is_empty());
        }
        let transport = AddressedReceiver {
            requests: VecDeque::from([open, feature, get(11)]),
            replies: VecDeque::from([open_reply, feature_reply(11, 4), get_reply(11, &[75, 2, 5])]),
        };
        let mut client = Centurion::connect_until(transport, Framing::G522, None).unwrap();
        assert!(client.set_sleep_minutes(91).is_err());
        assert_eq!(client.sleep_minutes().unwrap(), 75);
        assert!(client.transport.requests.is_empty());
    }

    #[test]
    fn g522_friendly_names_are_length_delimited_and_safe_to_display() {
        assert_eq!(decode_parametric_name(b"\x05Voice\0"), Some("Voice".into()));
        assert_eq!(decode_parametric_name(b"\x04  EQ"), Some("EQ".into()));
        assert_eq!(decode_parametric_name(&[2, 0xc3, 0xa9]), Some("é".into()));
        for malformed in [
            &[][..],
            &[0],
            &[2, b'A'],
            &[1, 0xff],
            b"\x03a\nb",
            b"\x02  ",
        ] {
            assert_eq!(decode_parametric_name(malformed), None);
        }
    }

    #[test]
    fn g522_name_scan_prefers_active_slot_and_retains_names_for_the_layout() {
        let swid = SOFTWARE_ID;
        let open = vec![0x50, 0x23, 5, 0, 0, swid, 0, 3];
        let open_reply = vec![0x50, 0x23, 6, 0, 0, swid, 3, 0, 1];
        let lookup = vec![0x50, 0x23, 10, 0, 3, 0x10 | swid, 0, 5, 0, 0, swid, 2, 0x0d];
        let lookup_reply = vec![0x50, 0x23, 11, 0, 3, 0x10, 0, 6, 0, 0, swid, 13, 0, 4];
        let request = |slot| {
            vec![
                0x50,
                0x23,
                10,
                0,
                3,
                0x10 | swid,
                0,
                5,
                0,
                13,
                0x60 | swid,
                0,
                slot,
            ]
        };
        let reply = |name: &[u8]| {
            let mut frame = vec![
                0x50,
                0x23,
                8 + name.len() as u8,
                0,
                3,
                0x10,
                0,
                3 + name.len() as u8,
                0,
                13,
                0x60 | swid,
            ];
            frame.extend_from_slice(name);
            frame
        };
        let slots = ParametricEqSlots {
            active: 1,
            factory_per_context: 1,
            custom_per_context: 2,
            contexts: 1,
        };
        let mut scan = ParametricNameScan::default();
        let mut client = Centurion::connect_until(
            AddressedReceiver {
                requests: VecDeque::from([
                    open.clone(),
                    lookup.clone(),
                    request(1),
                    request(0),
                    request(2),
                ]),
                replies: VecDeque::from([
                    open_reply.clone(),
                    lookup_reply.clone(),
                    reply(b"\x0aCustom Mix"),
                    reply(b"\x09Reference"),
                    reply(&[1, 0xff]),
                ]),
            },
            Framing::G522,
            None,
        )
        .unwrap();
        client.read_parametric_names(slots, &mut scan).unwrap();
        assert_eq!(
            scan.names,
            BTreeMap::from([(0, "Reference".into()), (1, "Custom Mix".into())])
        );
        assert!(client.transport.requests.is_empty());
        assert!(client.transport.replies.is_empty());
        client
            .read_parametric_names(ParametricEqSlots { active: 0, ..slots }, &mut scan)
            .unwrap();
        assert!(client.transport.requests.is_empty());
        assert_eq!(scan.names.len(), 2);
        scan.completed_at = Some(Instant::now() - PRESET_NAME_REFRESH);
        scan.set_layout(slots);
        assert_eq!(scan.names.len(), 2);
        assert!(scan.queried.is_empty());
        assert_eq!(scan.next_slot(slots), Some(1));

        let mut failed = ParametricNameScan::default();
        let mut client = Centurion::connect_until(
            AddressedReceiver {
                requests: VecDeque::from([open.clone(), lookup, request(1)]),
                replies: VecDeque::from([open_reply.clone(), lookup_reply]),
            },
            Framing::G522,
            None,
        )
        .unwrap();
        client.read_parametric_names(slots, &mut failed).unwrap();
        assert!(failed.paused && failed.names.is_empty());
        assert!(client.transport.requests.is_empty());
        let mut reconnect = Centurion::connect_until(
            AddressedReceiver {
                requests: VecDeque::from([open]),
                replies: VecDeque::from([open_reply]),
            },
            Framing::G522,
            None,
        )
        .unwrap();
        reconnect.read_parametric_names(slots, &mut failed).unwrap();
        assert!(reconnect.transport.requests.is_empty());
        let changed = ParametricEqSlots {
            custom_per_context: 1,
            ..slots
        };
        failed.set_layout(changed);
        assert!(!failed.paused && failed.names.is_empty());
        assert_eq!(failed.next_slot(changed), Some(1));
    }

    #[test]
    fn addressed_parametric_eq_preserves_parameters_and_checks_active_slot() {
        let swid = SOFTWARE_ID;
        let open = vec![0x50, 0x23, 5, 0, 0, swid, 0, 3];
        let open_reply = vec![0x50, 0x23, 6, 0, 0, swid, 3, 0, 1];
        let lookup = vec![0x50, 0x23, 10, 0, 3, 0x10 | swid, 0, 5, 0, 0, swid, 2, 0x0d];
        let lookup_reply =
            |version| vec![0x50, 0x23, 11, 0, 3, 0x10, 0, 6, 0, 0, swid, 13, 0, version];
        let request = |function, params: &[u8]| {
            let mut frame = vec![
                0x50,
                0x23,
                8 + params.len() as u8,
                0,
                3,
                0x10 | swid,
                0,
                3 + params.len() as u8,
                0,
                13,
                function | swid,
            ];
            frame.extend_from_slice(params);
            frame
        };
        let reply = |function, params: &[u8]| {
            let mut frame = vec![
                0x50,
                0x23,
                8 + params.len() as u8,
                0,
                3,
                0x10,
                0,
                3 + params.len() as u8,
                0,
                13,
                function | swid,
            ];
            frame.extend_from_slice(params);
            frame
        };
        let info = [1, 2, 10, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        let frequencies = [20, 50, 125, 250, 500, 1000, 2500, 5000, 10000, 20000];
        let original = OnboardParametricEq {
            slot: 1,
            bands: frequencies.map(|frequency_hz| OnboardParametricBand {
                frequency_hz,
                gain_steps: 0,
                q_steps: 22,
            }),
        };
        let mut edited = original;
        edited.bands[1] = OnboardParametricBand {
            frequency_hz: 65,
            gain_steps: 23,
            q_steps: 33,
        };
        for (version, valid) in [(3, true), (4, true), (4, false)] {
            let mut previous = vec![0x02];
            for frequency in frequencies {
                previous.extend_from_slice(&frequency.to_be_bytes());
                previous.extend_from_slice(&[22, 0, 120]);
            }
            if version == 4 {
                previous.extend_from_slice(&[0x80, 0x81]);
            }
            let mut changed = previous.clone();
            changed[6..11].copy_from_slice(&[0, 65, 33, 0, 143]);
            let mut payload = vec![0, 1];
            payload.extend_from_slice(&changed);
            let mut readback = changed.clone();
            if !valid {
                *readback.last_mut().unwrap() = 0x80;
            }
            let mut requests = VecDeque::from([
                open.clone(),
                lookup.clone(),
                request(0, &[]),
                request(0x30, &[0]),
                request(0x10, &[0, 1]),
            ]);
            if version == 3 {
                let expected = request(0x20, &payload);
                assert_eq!(expected.len(), 64);
                requests.push_back(expected);
            } else {
                let mut first = vec![0x50, 0x23, 61, 1, 3, 0x10 | swid, 0, 58, 0, 13, 0x20 | swid];
                first.extend_from_slice(&payload[..53]);
                requests.push_back(first);
                requests.push_back(vec![0x50, 0x23, 3, 2, 0x80, 0x81]);
            }
            requests.extend([
                lookup.clone(),
                request(0, &[]),
                request(0x30, &[0]),
                request(0x10, &[0, 1]),
            ]);
            let replies = VecDeque::from([
                open_reply.clone(),
                lookup_reply(version),
                reply(0, &info),
                reply(0x30, &[1]),
                reply(0x10, &previous),
                reply(0x20, &[]),
                lookup_reply(version),
                reply(0, &info),
                reply(0x30, &[1]),
                reply(0x10, &readback),
            ]);
            let mut client = Centurion::connect_until(
                AddressedReceiver { requests, replies },
                Framing::G522,
                None,
            )
            .unwrap();
            assert_eq!(client.set_parametric_equalizer(edited).is_ok(), valid);
            assert!(client.transport.requests.is_empty());
            assert!(client.transport.replies.is_empty());
        }
        let mut previous = vec![0];
        for frequency in frequencies {
            previous.extend_from_slice(&frequency.to_be_bytes());
            previous.extend_from_slice(&[22, 0, 120]);
        }
        let requests = VecDeque::from([
            open.clone(),
            lookup.clone(),
            request(0, &[]),
            request(0x30, &[0]),
            request(0x10, &[0, 1]),
        ]);
        let replies = VecDeque::from([
            open_reply.clone(),
            lookup_reply(3),
            reply(0, &info),
            reply(0x30, &[1]),
            reply(0x10, &previous),
        ]);
        let mut client =
            Centurion::connect_until(AddressedReceiver { requests, replies }, Framing::G522, None)
                .unwrap();
        assert_eq!(client.parametric_equalizer().unwrap(), original);
        let mut host_layout = info;
        host_layout[6] = 0x18;
        let requests = VecDeque::from([
            open.clone(),
            lookup.clone(),
            request(0, &[]),
            request(0x30, &[0]),
            request(0x10, &[0, 5]),
        ]);
        let replies = VecDeque::from([
            open_reply.clone(),
            lookup_reply(3),
            reply(0, &host_layout),
            reply(0x30, &[5]),
            reply(0x10, &previous),
        ]);
        let mut client =
            Centurion::connect_until(AddressedReceiver { requests, replies }, Framing::G522, None)
                .unwrap();
        assert_eq!(
            client.parametric_equalizer().unwrap(),
            OnboardParametricEq {
                slot: 5,
                ..original
            }
        );
        let mut mixed = info;
        mixed[1] = 0x12;
        for (host_mode, slot, custom) in [
            (0, 0, false),
            (0, 1, true),
            (0, 3, false),
            (0x10, 3, false),
            (0x10, 4, true),
            (0x18, 7, true),
            (0x18, 9, false),
        ] {
            mixed[6] = host_mode;
            let mut requests = VecDeque::from([
                open.clone(),
                lookup.clone(),
                request(0, &[]),
                request(0x30, &[0]),
            ]);
            let mut replies = VecDeque::from([
                open_reply.clone(),
                lookup_reply(3),
                reply(0, &mixed),
                reply(0x30, &[slot]),
            ]);
            if custom {
                requests.push_back(request(0x10, &[0, slot]));
                replies.push_back(reply(0x10, &previous));
            }
            let mut client = Centurion::connect_until(
                AddressedReceiver { requests, replies },
                Framing::G522,
                None,
            )
            .unwrap();
            if custom {
                assert_eq!(
                    client.parametric_equalizer().unwrap(),
                    OnboardParametricEq { slot, ..original }
                );
            } else {
                assert!(client.set_parametric_equalizer(edited).is_err());
            }
            assert!(client.transport.requests.is_empty());
            assert!(client.transport.replies.is_empty());
        }
        // The factory-default reply omits the custom parameter byte. A
        // slot switch is a separate verified operation, with no curve write.
        mixed[6] = 0;
        for version in [3, 4] {
            let mut defaults = previous[1..].to_vec();
            if version == 4 {
                defaults.extend_from_slice(&[0x80, 0x81]);
            }
            let mut client = Centurion::connect_until(
                AddressedReceiver {
                    requests: VecDeque::from([
                        open.clone(),
                        lookup.clone(),
                        request(0, &[]),
                        request(0x30, &[0]),
                        request(0x50, &[0, 0]),
                    ]),
                    replies: VecDeque::from([
                        open_reply.clone(),
                        lookup_reply(version),
                        reply(0, &mixed),
                        reply(0x30, &[0]),
                        reply(0x50, &defaults),
                    ]),
                },
                Framing::G522,
                None,
            )
            .unwrap();
            assert_eq!(
                client.parametric_equalizer().unwrap(),
                OnboardParametricEq {
                    slot: 0,
                    ..original
                }
            );
            assert!(client.transport.requests.is_empty());
            assert!(client.transport.replies.is_empty());
        }
        for (active, target, readback, valid) in [
            (0, 1, 1, true),
            (1, 0, 0, true),
            (0, 1, 0, false),
            (0, 3, 0, false),
            (1, 1, 1, true),
        ] {
            let mut requests = VecDeque::from([
                open.clone(),
                lookup.clone(),
                request(0, &[]),
                request(0x30, &[0]),
            ]);
            let mut replies = VecDeque::from([
                open_reply.clone(),
                lookup_reply(4),
                reply(0, &mixed),
                reply(0x30, &[active]),
            ]);
            if target < 3 && target != active {
                requests.extend([
                    request(0x40, &[0, target]),
                    lookup.clone(),
                    request(0, &[]),
                    request(0x30, &[0]),
                ]);
                replies.extend([
                    reply(0x40, &[]),
                    lookup_reply(4),
                    reply(0, &mixed),
                    reply(0x30, &[readback]),
                ]);
            }
            let mut client = Centurion::connect_until(
                AddressedReceiver { requests, replies },
                Framing::G522,
                None,
            )
            .unwrap();
            assert_eq!(client.select_parametric_eq_slot(target).is_ok(), valid);
            assert!(client.transport.requests.is_empty());
            assert!(client.transport.replies.is_empty());
        }
        let wrong_slot = OnboardParametricEq { slot: 0, ..edited };
        let requests = VecDeque::from([
            open,
            lookup,
            request(0, &[]),
            request(0x30, &[0]),
            request(0x10, &[0, 1]),
        ]);
        let replies = VecDeque::from([
            open_reply,
            lookup_reply(3),
            reply(0, &info),
            reply(0x30, &[1]),
            reply(0x10, &previous),
        ]);
        let mut client =
            Centurion::connect_until(AddressedReceiver { requests, replies }, Framing::G522, None)
                .unwrap();
        assert!(client.set_parametric_equalizer(wrong_slot).is_err());
        assert!(client.transport.requests.is_empty());
    }

    #[test]
    fn g522_disconnect_event_and_ack_timeout_recover_with_exact_identity() {
        use std::collections::VecDeque;
        struct Receiver {
            requests: VecDeque<Vec<u8>>,
            replies: VecDeque<Result<Vec<u8>>>,
        }
        impl Transport for Receiver {
            fn send(&mut self, frame: &[u8]) -> Result<()> {
                let mut expected = self.requests.pop_front().expect("unexpected request");
                expected.resize(64, 0);
                assert_eq!(frame, expected);
                Ok(())
            }
            fn receive(&mut self, _: Duration) -> Result<Vec<u8>> {
                self.replies.pop_front().unwrap_or(Err(Error::Timeout))
            }
        }
        let swid = SOFTWARE_ID;
        let open = || vec![0x50, 0x23, 5, 0, 0, swid, 0, 3];
        let open_reply = || vec![0x50, 0x23, 6, 0, 0, swid, 3, 0, 1];
        let feature = || vec![0x50, 0x23, 10, 0, 3, 0x10 | swid, 0, 5, 0, 0, swid, 1, 4];
        let feature_reply = || vec![0x50, 0x23, 11, 0, 3, 0x10, 0, 6, 0, 0, swid, 5, 0, 1];
        let status = || vec![0x50, 0x23, 3, 0, 3, swid];
        let status_reply = |connected| vec![0x50, 0x23, 8, 0, 3, swid, 3, 0xe8, 0, connected, 1];
        let ack = || vec![0x50, 0x23, 3, 0, 3, 0x10 | swid];
        let event = |address, bridge, connected| vec![0x50, address, 5, 0, bridge, 0, 0, connected];
        for (confirm, status_messages) in [
            (true, vec![Ok(status_reply(0))]),
            (false, vec![Ok(status_reply(1))]),
            (false, vec![Ok(vec![0x50, 0x23, 4, 0, 3, swid, 1])]),
            (true, vec![Ok(event(0x23, 3, 0))]),
            (false, vec![Err(Error::Timeout)]),
        ] {
            let mut replies = VecDeque::from([Ok(open_reply()), Ok(ack()), Err(Error::Timeout)]);
            replies.extend(status_messages);
            let mut client = Centurion::connect_until(
                Receiver {
                    requests: VecDeque::from([open(), feature(), status()]),
                    replies,
                },
                Framing::G522,
                None,
            )
            .unwrap();
            let error = client.feature(0x0104).unwrap_err();
            assert!(if confirm {
                matches!(error, Error::HeadsetOffline)
            } else {
                matches!(error, Error::Timeout)
            });
            assert!(client.transport.requests.is_empty());
        }
        let mut client = Centurion::connect_until(
            Receiver {
                requests: VecDeque::from([open(), feature()]),
                replies: VecDeque::from([Ok(open_reply()), Ok(event(0x23, 3, 0))]),
            },
            Framing::G522,
            None,
        )
        .unwrap();
        assert!(matches!(client.feature(0x0104), Err(Error::HeadsetOffline)));
        assert!(client.transport.requests.is_empty());
        let mut client = Centurion::connect_until(
            Receiver {
                requests: VecDeque::from([open(), feature()]),
                replies: VecDeque::from([
                    Ok(open_reply()),
                    Ok(event(0x24, 3, 0)),
                    Ok(event(0x23, 4, 0)),
                    Ok(event(0x23, 3, 1)),
                    Ok(feature_reply()),
                ]),
            },
            Framing::G522,
            None,
        )
        .unwrap();
        assert_eq!(client.feature(0x0104).unwrap().index, 5);
        let mut client = Centurion::connect_until(
            Receiver {
                requests: VecDeque::from([open(), feature()]),
                replies: VecDeque::from([
                    Ok(open_reply()),
                    Ok(vec![0x50, 0x23, 3, 0, 3, 0x1c]),
                    Err(Error::Timeout),
                ]),
            },
            Framing::G522,
            None,
        )
        .unwrap();
        assert!(matches!(client.feature(0x0104), Err(Error::Timeout)));
        assert!(client.transport.requests.is_empty());

        struct DeadlineReceiver(Receiver);
        impl Transport for DeadlineReceiver {
            fn send(&mut self, frame: &[u8]) -> Result<()> {
                self.0.send(frame)
            }
            fn receive(&mut self, timeout: Duration) -> Result<Vec<u8>> {
                let result = self.0.receive(timeout);
                if matches!(result, Err(Error::Timeout)) {
                    std::thread::sleep(timeout);
                }
                result
            }
        }
        let mut client = Centurion::connect_until(
            DeadlineReceiver(Receiver {
                requests: VecDeque::from([open(), feature()]),
                replies: VecDeque::from([Ok(open_reply()), Ok(ack()), Err(Error::Timeout)]),
            }),
            Framing::G522,
            Some(Instant::now() + Duration::from_millis(200)),
        )
        .unwrap();
        assert!(matches!(client.feature(0x0104), Err(Error::Timeout)));
        assert!(client.transport.0.requests.is_empty());
    }

    #[test]
    fn addressed_frames_use_the_full_payload_without_overflow() {
        let framing = Framing::G522;
        assert!(framing.frame(&[0; 61], 0).is_err());
        let report = framing.frame(&[0; 60], 0).unwrap();
        assert_eq!(&report[..4], &[0x50, 0x23, 61, 0]);
        assert_eq!(framing.payload(&report).unwrap().unwrap().len(), 60);
        assert!(framing.payload(&report[..62]).is_err());
        let mut unrelated = report;
        unrelated[1] = 0x24;
        assert!(framing.payload(&unrelated).unwrap().is_none());
    }

    struct ReceiverFixture {
        sysfs: tempfile::TempDir,
        endpoint: std::path::PathBuf,
        replacement: std::path::PathBuf,
        device: Device,
        connections: Connections,
    }

    impl ReceiverFixture {
        fn new() -> Self {
            use crate::devices::observation::Hid;
            use std::{fs, os::unix::fs::symlink};

            let sysfs = tempfile::tempdir().unwrap();
            let root = sysfs.path();
            let hidraw = root.join("hidraw42");
            let interface = root.join("class/hidraw/hidraw42");
            let original = root.join("devices/original");
            let replacement = root.join("devices/replacement");
            fs::write(&hidraw, b"untouched").unwrap();
            fs::create_dir_all(&interface).unwrap();
            for path in [&original, &replacement] {
                fs::create_dir_all(path).unwrap();
                fs::write(path.join("uevent"), "HID_ID=0003:0000046D:00000AF7\n").unwrap();
            }
            let endpoint = interface.join("device");
            symlink(&original, &endpoint).unwrap();
            let device = Device {
                id: "test-receiver".into(),
                model_id: String::new(),
                name: "PRO X 2 LIGHTSPEED".into(),
                kind: "HEADSET".into(),
                usb_id: "046d:0af7".into(),
                hid_path: Some(hidraw.clone()),
                capabilities: Vec::new(),
                status: String::new(),
                battery: None,
                hidpp: None,
            };
            let mut connections = Connections::default();
            connections.insert(
                hidraw,
                device.id.clone(),
                Hid::read(root, &endpoint).unwrap(),
            );
            assert!(connections.owns_hid(root, &device));
            Self {
                sysfs,
                endpoint,
                replacement,
                device,
                connections,
            }
        }

        fn hidraw(&self) -> &Path {
            self.device.hid_path.as_deref().unwrap()
        }

        fn replace(&self) {
            std::fs::remove_file(&self.endpoint).unwrap();
            std::os::unix::fs::symlink(&self.replacement, &self.endpoint).unwrap();
        }

        fn assert_unchanged(&self) {
            assert_eq!(std::fs::read(self.hidraw()).unwrap(), b"untouched");
        }
    }

    #[test]
    fn current_receiver_commands_require_the_lock_and_the_observed_interface() {
        let fixture = ReceiverFixture::new();
        let held = Hidraw::open_command(
            fixture.hidraw(),
            Instant::now() + Duration::from_secs(1),
            false,
        )
        .unwrap();
        let operation =
            |_: &mut Centurion<Hidraw>| -> Result<()> { panic!("unexpected receiver command") };
        let operate = |deadline| {
            Centurion::with_current(
                fixture.sysfs.path(),
                &fixture.connections,
                &fixture.device,
                deadline,
                operation,
            )
        };
        assert!(matches!(
            operate(Instant::now() + Duration::from_millis(25)),
            Err(Error::Timeout)
        ));
        drop(held);

        fixture.replace();
        assert!(
            matches!(operate(Instant::now() + Duration::from_secs(1)), Err(Error::Unavailable(message)) if message.contains("connection changed"))
        );
        fixture.assert_unchanged();
    }

    #[test]
    fn replacement_while_waiting_for_the_lock_sends_no_command() {
        let fixture = ReceiverFixture::new();
        let deadline = Instant::now() + Duration::from_secs(4);
        let held = Hidraw::open_command(fixture.hidraw(), deadline, false).unwrap();
        let (blocked, reached_lock) = std::sync::mpsc::channel();
        std::thread::scope(|scope| {
            let operation = scope.spawn(|| {
                with_headset_connection(
                    fixture.sysfs.path(),
                    &fixture.connections,
                    &fixture.device,
                    |path| {
                        assert!(matches!(
                            Hidraw::open_command(path, deadline, false),
                            Err(Error::HidBusy)
                        ));
                        blocked.send(()).unwrap();
                        Hidraw::open_command(path, deadline, true)
                    },
                    |mut transport| transport.send(b"unexpected command"),
                )
            });
            reached_lock.recv_timeout(Duration::from_secs(2)).unwrap();
            fixture.replace();
            drop(held);
            let result = operation.join().unwrap();
            assert!(
                matches!(result, Err(Error::Unavailable(message)) if message.contains("connection changed"))
            );
        });
        fixture.assert_unchanged();
    }

    #[test]
    fn replacement_before_return_discards_successful_and_offline_receiver_results() {
        for offline in [false, true] {
            let fixture = ReceiverFixture::new();
            let read = |replace_after_read| {
                with_headset_connection(
                    fixture.sysfs.path(),
                    &fixture.connections,
                    &fixture.device,
                    |_| {
                        Ok(Receiver {
                            requested_timeout: Duration::ZERO,
                        })
                    },
                    |mut transport| {
                        let reply = Centurion::direct(
                            &mut transport,
                            Framing::Unaddressed,
                            1,
                            0,
                            &[],
                            None,
                        )?;
                        if replace_after_read {
                            fixture.replace();
                        }
                        if offline {
                            Err(Error::HeadsetOffline)
                        } else {
                            Ok(reply)
                        }
                    },
                )
            };
            if offline {
                assert!(matches!(read(false), Err(Error::HeadsetOffline)));
            } else {
                assert_eq!(read(false).unwrap(), [2]);
            }
            assert!(
                matches!(read(true), Err(Error::Unavailable(message)) if message.contains("connection changed"))
            );
        }
    }

    #[test]
    fn firmware_version_five_uses_one_request_without_an_entity_index() {
        let feature = parse_feature(&[2, 0, 5]).unwrap().unwrap();
        let mut requests = Vec::new();
        let versions = read_firmware(Component::Receiver, Ok(feature), |index, params| {
            requests.push((index, params.to_vec()));
            Ok(vec![1, 2, 0, 2, 0])
        });
        assert_eq!(requests, [(2, vec![])]);
        assert_eq!(versions.entities[0].version, "0.02");
        assert_eq!(versions.entities[0].label(), "Bootloader");
        assert!(versions.issue.is_none());
    }

    #[test]
    fn firmware_version_six_keeps_indexed_reads_and_stops_at_a_repeat() {
        let feature = parse_feature(&[3, 0, 6]).unwrap().unwrap();
        let mut selectors = Vec::new();
        let versions = read_firmware(Component::Headset, Ok(feature), |index, params| {
            assert_eq!(index, 3);
            let &[selector] = params else {
                panic!("Firmware request needs one entity index");
            };
            selectors.push(selector);
            if selector == 0 {
                Ok(vec![1, 2, 0, 2, 0, 0])
            } else {
                Ok(vec![0, 0, 3, 32, 0, 0])
            }
        });
        assert_eq!(selectors, [0, 1, 2]);
        assert_eq!(versions.entities.len(), 2);
        assert_eq!(versions.entities[1].version, "3.32");
        assert!(versions.issue.is_none());
    }

    #[test]
    fn hardware_revision_reads_device_information_without_losing_firmware() {
        for (reply, revision) in [
            (vec![4, 17, 0x0a, 0xf7], Some("0x11")),
            (vec![0x1a, 0xff, 5, 9], Some("0xFF")),
            (vec![4, 17, 0x0a], None),
        ] {
            let mut versions = read_firmware(
                Component::Receiver,
                Ok(Feature {
                    index: 2,
                    version: 5,
                }),
                |_, _| Ok(vec![1, 2, 0, 2, 0]),
            );
            read_hardware_revision(&mut versions, Some(2), |index| {
                assert_eq!(index, 2);
                Ok(reply)
            });
            assert_eq!(versions.entities[0].version, "0.02");
            assert_eq!(
                versions.entities.get(1).map(|entity| (
                    entity.label(),
                    entity.name.as_str(),
                    entity.version.as_str()
                )),
                revision.map(|value| ("Hardware revision", "Device code", value))
            );
            assert_eq!(versions.issue.is_none(), revision.is_some());
        }
    }

    #[test]
    fn hardware_revision_does_not_repeat_an_entity_or_retry_an_offline_component() {
        let mut reported = Versions::read(Component::Receiver, 1, |_| {
            Ok(Some(Entity {
                kind: 2,
                name: String::new(),
                version: "11".into(),
            }))
        });
        let mut offline = read_firmware(
            Component::Headset,
            Ok(Feature {
                index: 3,
                version: 5,
            }),
            |_, _| Err(Error::Timeout),
        );
        read_hardware_revision(&mut reported, Some(2), |_| {
            panic!("already read the hardware revision")
        });
        read_hardware_revision(&mut offline, Some(3), |_| panic!("headset is offline"));
        assert_eq!(reported.entities.len(), 1);
        assert!(offline.entities.is_empty() && offline.issue.is_some());
    }

    #[test]
    fn component_versions_read_firmware_before_requesting_each_revision() {
        type Exchange = (&'static [u8], &'static [u8]);
        struct FirmwareTransport {
            exchanges: std::collections::VecDeque<Exchange>,
            reply: Option<&'static [u8]>,
        }

        impl Transport for FirmwareTransport {
            fn send(&mut self, report: &[u8]) -> Result<()> {
                let (request, reply) = self.exchanges.pop_front().expect("expected getter");
                assert_eq!(payload(report)?, Some(request));
                assert!(self.reply.replace(reply).is_none());
                Ok(())
            }

            fn receive(&mut self, _: Duration) -> Result<Vec<u8>> {
                Ok(frame(self.reply.take().expect("expected reply"), 0)?.to_vec())
            }
        }

        let transport = FirmwareTransport {
            exchanges: [
                (&[0, 0x0d, 0, 3][..], &[0, 0x0d, 4, 0, 0][..]),
                (&[0, 0x0d, 1, 0], &[0, 0x0d, 2, 0, 5]),
                (&[2, 0x1d], &[2, 0x1d, 1, 2, 0, 2, 0]),
                (
                    &[4, 0x1d, 0, 5, 0, 0, 0x0d, 1, 0],
                    &[4, 0x10, 0, 6, 0, 0, 0x0d, 3, 0, 5],
                ),
                (
                    &[4, 0x1d, 0, 3, 0, 3, 0x1d],
                    &[4, 0x10, 0, 8, 0, 3, 0x1d, 1, 2, 0, 3, 0],
                ),
                (&[2, 0x0d], &[2, 0x0d, 0x1a, 0xff, 5, 9]),
                (
                    &[4, 0x1d, 0, 3, 0, 3, 0x0d],
                    &[4, 0x10, 0, 7, 0, 3, 0x0d, 0x1b, 0x12, 0x0a, 0xf7],
                ),
            ]
            .into(),
            reply: None,
        };
        let mut client = Centurion::connect(transport).unwrap();
        let [receiver, headset]: [Versions; 2] = client.reported_versions().try_into().unwrap();
        assert_eq!(receiver.component, Component::Receiver);
        assert_eq!(receiver.entities[0].version, "0.02");
        assert_eq!(receiver.entities[1].version, "0xFF");
        assert_eq!(headset.component, Component::Headset);
        assert_eq!(headset.entities[0].version, "0.03");
        assert_eq!(headset.entities[1].version, "0x12");
        assert!(receiver.issue.is_none() && headset.issue.is_none());
        assert!(client.transport.exchanges.is_empty());
    }

    #[test]
    fn g522_receiver_and_headset_firmware_use_separate_addressed_reads() {
        let swid = SOFTWARE_ID;
        for headset_available in [true, false] {
            let mut requests = VecDeque::from([
                vec![0x50, 0x23, 5, 0, 0, swid, 0, 3],
                vec![0x50, 0x23, 5, 0, 0, swid, 1, 0],
                vec![0x50, 0x23, 3, 0, 2, 0x10 | swid],
                vec![0x50, 0x23, 10, 0, 3, 0x10 | swid, 0, 5, 0, 0, swid, 1, 0],
            ]);
            let mut replies = VecDeque::from([
                vec![0x50, 0x23, 6, 0, 0, swid, 3, 0, 1],
                vec![0x50, 0x23, 6, 0, 0, swid, 2, 0, 5],
                vec![0x50, 0x23, 8, 0, 2, 0x10 | swid, 1, 2, 1, 42, 0],
                vec![
                    0x50,
                    0x23,
                    11,
                    0,
                    3,
                    0x10,
                    0,
                    6,
                    0,
                    0,
                    swid,
                    if headset_available { 8 } else { 0 },
                    0,
                    5,
                ],
            ]);
            if headset_available {
                requests.push_back(vec![
                    0x50,
                    0x23,
                    8,
                    0,
                    3,
                    0x10 | swid,
                    0,
                    3,
                    0,
                    8,
                    0x10 | swid,
                ]);
                replies.push_back(vec![
                    0x50,
                    0x23,
                    13,
                    0,
                    3,
                    0x10,
                    0,
                    8,
                    0,
                    8,
                    0x10 | swid,
                    0,
                    0,
                    3,
                    21,
                    0,
                ]);
            }
            requests.push_back(vec![0x50, 0x23, 3, 0, 2, swid]);
            replies.push_back(vec![0x50, 0x23, 7, 0, 2, swid, 4, 17, 0x0b, 0x18]);
            if headset_available {
                requests.push_back(vec![0x50, 0x23, 8, 0, 3, 0x10 | swid, 0, 3, 0, 8, swid]);
                replies.push_back(vec![
                    0x50, 0x23, 12, 0, 3, 0x10, 0, 7, 0, 8, swid, 4, 18, 0x0b, 0x19,
                ]);
            }
            let mut client = Centurion::connect_until(
                AddressedReceiver { requests, replies },
                Framing::G522,
                None,
            )
            .unwrap();
            let [receiver, headset]: [Versions; 2] = client.reported_versions().try_into().unwrap();
            assert_eq!(receiver.component, Component::Receiver);
            assert_eq!(receiver.entities[0].version, "1.42");
            assert_eq!(receiver.entities[1].version, "0x11");
            assert!(receiver.issue.is_none());
            assert_eq!(headset.component, Component::Headset);
            if headset_available {
                assert_eq!(headset.entities[0].version, "3.21");
                assert_eq!(headset.entities[1].version, "0x12");
                assert!(headset.issue.is_none());
            } else {
                assert!(headset.entities.is_empty() && headset.issue.is_some());
            }
            assert!(client.transport.requests.is_empty());
            assert!(client.transport.replies.is_empty());
        }
    }

    #[test]
    fn g522_wired_firmware_reads_only_the_headset_and_uses_indexed_version() {
        let swid = SOFTWARE_ID;
        for revision_valid in [true, false] {
            let mut client = wired_lighting_fixture(vec![
                (
                    vec![0x50, 2, 5, 0, 0, swid, 1, 0],
                    vec![vec![0x50, 2, 6, 0, 0, swid, 8, 0, 6]],
                ),
                (
                    vec![0x50, 2, 4, 0, 8, 0x10 | swid, 0],
                    vec![vec![0x50, 2, 8, 0, 8, 0x10 | swid, 0, 0, 3, 21, 0]],
                ),
                (
                    vec![0x50, 2, 4, 0, 8, 0x10 | swid, 1],
                    vec![vec![0x50, 2, 8, 0, 8, 0x10 | swid, 1, 2, 1, 7, 0]],
                ),
                (
                    vec![0x50, 2, 4, 0, 8, 0x10 | swid, 2],
                    vec![vec![0x50, 2, 8, 0, 8, 0x10 | swid, 1, 2, 1, 7, 0]],
                ),
                (
                    vec![0x50, 2, 3, 0, 8, swid],
                    vec![if revision_valid {
                        vec![0x50, 2, 7, 0, 8, swid, 4, 18, 0x0b, 0x19]
                    } else {
                        vec![0x50, 2, 5, 0, 8, swid, 4, 18]
                    }],
                ),
            ]);
            let [headset]: [Versions; 1] = client.reported_versions().try_into().unwrap();
            assert_eq!(headset.component, Component::Headset);
            assert_eq!(headset.entities[0].version, "3.21");
            assert_eq!(headset.entities[1].version, "1.07");
            if revision_valid {
                assert_eq!(headset.entities[2].version, "0x12");
                assert!(headset.issue.is_none());
            } else {
                assert_eq!(headset.entities.len(), 2);
                assert!(headset.issue.is_some());
            }
            assert!(client.transport.exchanges.is_empty());
        }
    }

    struct HeadsetReadTransport {
        battery: [u8; 3],
        sidetone: Option<u8>,
        reply: Option<Vec<u8>>,
    }

    impl Transport for HeadsetReadTransport {
        fn send(&mut self, report: &[u8]) -> Result<()> {
            let request = payload(report)?.expect("bridge request");
            let feature = request[5];
            let value = match (feature, &request[7..]) {
                (0, [0x01, 0x04]) => [3, 0, 1],
                (0, [0x06, 0x04]) if self.sidetone.is_some() => [4, 0, 1],
                (0, _) => [0, 0, 0], // Other headset state features are absent.
                (3, []) => self.battery,
                (4, []) => [1, 0, self.sidetone.expect("advertised headset sidetone")],
                _ => panic!("expected a headset settings read"),
            };
            let [a, b, c] = value;
            let response = [4, 0x10, 0, 6, 0, feature, SOFTWARE_ID, a, b, c];
            assert!(self.reply.replace(frame(&response, 0)?.to_vec()).is_none());
            Ok(())
        }

        fn receive(&mut self, _: Duration) -> Result<Vec<u8>> {
            Ok(self.reply.take().expect("expected headset settings reply"))
        }
    }

    fn read_headset_fixture(battery: [u8; 3], sidetone: Option<u8>) -> Result<HeadsetState> {
        Centurion {
            transport: HeadsetReadTransport {
                battery,
                sidetone,
                reply: None,
            },
            framing: Framing::Unaddressed,
            bridge: 4,
            healthy: true,
            operation_deadline: None,
        }
        .state()
    }

    #[test]
    fn headset_battery_distinguishes_charging_from_charge_complete() {
        for (status, charging) in [(0, false), (1, true), (2, true), (3, false)] {
            let percent = if status == 3 { 100 } else { 52 };
            let state = read_headset_fixture([percent, percent, status], None).unwrap();
            assert_eq!(state.battery, Some(percent));
            assert_eq!(state.charging, charging, "charge status {status}");
        }
    }

    #[test]
    fn invalid_battery_read_does_not_discard_verified_sidetone() {
        let state = read_headset_fixture([255, 255, 0], Some(40)).unwrap();
        assert_eq!(state.battery, None);
        assert!(!state.charging);
        assert_eq!(state.sidetone, Some(40));
        assert!(
            state
                .diagnostics
                .iter()
                .any(|message| message.contains("Invalid headset battery"))
        );
        assert!(read_headset_fixture([255, 255, 0], None).is_err());
    }

    struct Receiver {
        requested_timeout: Duration,
    }

    impl Transport for Receiver {
        fn send(&mut self, _: &[u8]) -> Result<()> {
            Ok(())
        }

        fn receive(&mut self, timeout: Duration) -> Result<Vec<u8>> {
            self.requested_timeout = timeout;
            Ok(frame(&[1, SOFTWARE_ID, 2], 0)?.to_vec())
        }
    }

    #[test]
    fn receiver_direct_read_uses_the_remaining_operation_deadline() {
        let mut transport = Receiver {
            requested_timeout: Duration::ZERO,
        };
        let budget = Duration::from_millis(250);
        let deadline = Instant::now() + budget;
        assert_eq!(
            Centurion::direct(
                &mut transport,
                Framing::Unaddressed,
                1,
                0,
                &[],
                Some(deadline)
            )
            .unwrap(),
            [2]
        );
        assert!(transport.requested_timeout <= budget);
    }
}
