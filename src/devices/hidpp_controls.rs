//! Feature adapters shared across HID++2 devices; all setters require discovery.
use super::{
    ApplyReport,
    hidpp::{Feature, Hidpp, malformed},
    transport::Transport,
};
use crate::{
    error::{Error, Result},
    model::{DeviceSettings, Lighting, LightingEffect, LightingWaveDirection, ZoneLighting},
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

fn need(bytes: &[u8], length: usize) -> Result<()> {
    if bytes.len() < length {
        Err(malformed("Incomplete HID++ feature response"))
    } else {
        Ok(())
    }
}
fn word(bytes: &[u8], offset: usize) -> Result<u16> {
    need(bytes, offset + 2)?;
    Ok(u16::from_be_bytes([bytes[offset], bytes[offset + 1]]))
}
fn unavailable(message: &str) -> Error {
    Error::Unavailable(message.into())
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Battery {
    pub percent: Option<u8>,
    pub charging: bool,
    pub level: Option<u8>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DpiState {
    pub current: u16,
    pub default: u16,
    pub values: Vec<u16>,
    pub sensor_count: u8,
    pub extended: bool,
    pub y_current: Option<u16>,
    pub y_values: Vec<u16>,
    pub lift_off_distance: Option<u8>,
}
impl DpiState {
    pub(crate) fn supports_y_value(&self, value: u16) -> bool {
        !self.extended || self.y_current.is_none() || self.y_values.binary_search(&value).is_ok()
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RateState {
    pub current: u16,
    pub values: Vec<u16>,
    pub extended: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ZoneEffect {
    pub index: u8,
    pub id: u16,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LightingZone {
    pub index: u8,
    pub location: u16,
    pub effects: Vec<ZoneEffect>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LightingState {
    pub feature_id: u16,
    pub readable: bool,
    pub zones: Vec<LightingZone>,
}

const SATURATED_CYCLE_EFFECT: u16 = 0x15;
const WAVE_EFFECT: u16 = 0x16;
const SOFTWARE_CLUSTERS: u8 = 1;

pub(crate) const RECONNECT_LIGHTING_DEVICE: &str = "Reconnect the USB receiver for paired gear, or reconnect a directly connected device. Then retry software control.";

/// An ambiguous recovery request can still return on this physical HID connection.
#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LightingSoftwareIds(u16);

impl LightingSoftwareIds {
    const LIGHTING_IDS: [u8; 3] = [0x0e, 0x09, 0x06];
    // Avoid the assignments documented by Solaar and used by libratbag.
    const BACKGROUND_IDS: [u8; 4] = [0x05, 0x04, 0x03, 0x02];

    pub(crate) fn reserve_lighting(mut self) -> Self {
        for id in Self::LIGHTING_IDS {
            self.retire(id);
        }
        self
    }

    pub fn available(&self, active: Option<u8>) -> Option<u8> {
        Self::LIGHTING_IDS
            .into_iter()
            .find(|&id| Some(id) != active && self.0 & (1 << id) == 0)
    }

    pub(crate) fn available_background(&self) -> Option<u8> {
        Self::BACKGROUND_IDS
            .into_iter()
            .find(|&id| self.0 & (1 << id) == 0)
    }

    pub(crate) fn retire(&mut self, id: u8) {
        self.0 |= 1 << id;
    }
}

#[derive(Clone, Copy)]
enum ModeChange {
    Onboard {
        feature: Feature,
        before: u8,
        after: u8,
    },
    Rgb {
        feature: Feature,
        before: [u8; 2],
    },
    Legacy {
        feature: Feature,
        before: Option<[u8; 2]>,
    },
}

impl LightingEffect {
    pub(crate) fn hidpp_ids(self) -> &'static [u16] {
        match self {
            Self::Off => &[0],
            Self::Static => &[1],
            Self::Cycle => &[3, SATURATED_CYCLE_EFFECT],
            Self::Breathing => &[10],
            Self::Wave => &[WAVE_EFFECT],
            _ => &[],
        }
    }
}

impl Lighting {
    fn hidpp_effect_ids(&self) -> &'static [u16] {
        if self.brightness == 0 {
            return LightingEffect::Off.hidpp_ids();
        }
        if self.effect == LightingEffect::Cycle && self.saturation.is_some_and(|value| value < 100)
        {
            return &[SATURATED_CYCLE_EFFECT];
        }
        self.effect.hidpp_ids()
    }
}

impl LightingZone {
    #[cfg(feature = "desktop")]
    pub(crate) fn supports_effect(&self, effect: LightingEffect) -> bool {
        self.resolve_effect(effect.hidpp_ids()).is_some()
    }

    #[cfg(feature = "desktop")]
    pub(crate) fn supports_cycle_saturation(&self) -> bool {
        self.resolve_effect(&[SATURATED_CYCLE_EFFECT]).is_some()
    }

    fn resolve_effect(&self, ids: &[u16]) -> Option<&ZoneEffect> {
        ids.iter()
            .find_map(|id| self.effects.iter().find(|candidate| candidate.id == *id))
    }
}

impl LightingState {
    pub fn supports_effect(&self, effect: LightingEffect) -> bool {
        !self.zones.is_empty()
            && self
                .zones
                .iter()
                .all(|zone| zone.resolve_effect(effect.hidpp_ids()).is_some())
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct HidppState {
    #[serde(default)]
    pub diagnostics: Vec<String>,
    pub kind: Option<String>,
    pub identity: Option<String>,
    pub name: Option<String>,
    pub battery: Option<Battery>,
    pub dpi: Option<DpiState>,
    pub report_rate: Option<RateState>,
    pub lighting: Option<LightingState>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub illumination: Option<super::illumination::IlluminationState>,
    pub onboard_mode: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pairing: Option<super::pairing::ReceiverPairingInfo>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pairing_inventory: Option<Vec<super::pairing::PairingSlot>>,
}

/// Zero terminates the list. E000+step denotes a range ending at the next word.
pub fn parse_dpi_list(bytes: &[u8]) -> Result<Vec<u16>> {
    let mut values = Vec::new();
    let mut offset = 0;
    let mut terminated = false;
    while offset + 1 < bytes.len() {
        let value = word(bytes, offset)?;
        offset += 2;
        if value == 0 {
            terminated = true;
            break;
        }
        if value & 0xe000 == 0xe000 {
            let step = value & 0x1fff;
            let end = word(bytes, offset)?;
            offset += 2;
            let start = *values
                .last()
                .ok_or_else(|| malformed("DPI range has no starting value"))?;
            if step == 0 || end <= start || end >= 0xe000 {
                return Err(malformed("Invalid DPI range"));
            }
            let mut n = u32::from(start) + u32::from(step);
            while n <= u32::from(end) {
                values.push(n as u16);
                n += u32::from(step);
            }
        } else {
            values.push(value);
        }
        if values.len() > 65535 {
            return Err(malformed("DPI list exceeds supported size"));
        }
    }
    if !terminated {
        return Err(malformed("DPI list has no terminator"));
    }
    values.sort_unstable();
    values.dedup();
    if values.is_empty() {
        return Err(malformed("Device advertised no DPI values"));
    }
    Ok(values)
}

impl<T: Transport> Hidpp<T> {
    pub fn identity(&mut self) -> Result<Option<String>> {
        let Some(f) = self.feature(3)? else {
            return Ok(None);
        };
        let data = self.request(f.index, 0, &[])?;
        need(&data, 13)?;
        if data[1..5].iter().all(|n| *n == 0) {
            return Ok(None);
        }
        let key = data[1..5]
            .iter()
            .chain(data[7..13].iter())
            .map(|b| format!("{b:02x}"))
            .collect();
        Ok(Some(key))
    }
    pub fn device_kind(&mut self) -> Result<Option<String>> {
        let Some(f) = self.feature(5)? else {
            return Ok(None);
        };
        let data = self.request(f.index, 2, &[])?;
        Ok(Some(
            match data[0] {
                0 | 2 => "KEYBOARD",
                3 | 5 => "MOUSE",
                7 => "RECEIVER",
                _ => "UNKNOWN",
            }
            .into(),
        ))
    }
    fn receiver_pairing(&mut self) -> Result<Option<super::pairing::ReceiverPairingInfo>> {
        super::pairing::read_advertised_receiver(self)
    }

    pub fn device_name(&mut self) -> Result<Option<String>> {
        let Some(f) = self.feature(5)? else {
            return Ok(None);
        };
        let reply = self.request(f.index, 0, &[])?;
        let length = usize::from(reply[0]);
        if length == 0 || length > 128 {
            return Ok(None);
        }
        let mut name = Vec::new();
        while name.len() < length {
            let data = self.request(f.index, 1, &[name.len() as u8])?;
            name.extend_from_slice(&data[..data.len().min(length - name.len())]);
        }
        let name =
            String::from_utf8(name).map_err(|_| malformed("Invalid device name encoding"))?;
        if name.chars().any(char::is_control) {
            return Err(malformed("Invalid device name"));
        }
        Ok(Some(name))
    }
    pub fn battery(&mut self) -> Result<Option<Battery>> {
        for (id, function) in [(0x1004, 1), (0x1000, 0), (0x0104, 0)] {
            if let Some(f) = self.feature(id)? {
                let data = self.request(f.index, function, &[])?;
                need(&data, 3)?;
                if data[0] > 100 {
                    return Err(malformed("Invalid battery percentage"));
                }
                let percent = if id != 0x0104 && data[0] == 0 {
                    None
                } else {
                    Some(data[0])
                };
                return Ok(Some(Battery {
                    percent,
                    charging: matches!(data[2], 1 | 2) || (id != 0x0104 && data[2] == 4),
                    level: (id == 0x1004).then_some(data[1]),
                }));
            }
        }
        Ok(None)
    }
    fn extended_dpi_ranges(&mut self, feature: u8, axis: u8) -> Result<Vec<u16>> {
        const PAGE_BYTES: usize = 13;
        let mut ranges = Vec::new();
        for page in 0..=u8::MAX {
            let identity = [0, axis, page];
            let data = self.request(feature, 2, &identity)?;
            need(&data, 3 + PAGE_BYTES)?;
            if data[..3] != identity {
                return Err(malformed("DPI range page identity mismatch"));
            }
            // A word can straddle two replies, so keep the full byte stream.
            ranges.extend_from_slice(&data[3..3 + PAGE_BYTES]);
            if ranges.as_chunks::<2>().0.contains(&[0, 0]) {
                return parse_dpi_list(&ranges);
            }
        }
        Err(malformed(
            "DPI ranges exceeded the page limit without a terminator",
        ))
    }

    fn dpi_info(&mut self) -> Result<Option<(Feature, DpiState)>> {
        if let Some(f) = self.feature(0x2202)? {
            let caps = self.request(f.index, 1, &[0])?;
            need(&caps, 3)?;
            if caps[0] != 0 {
                return Err(malformed("DPI capabilities returned a different sensor"));
            }
            let has_y_axis = caps[2] & 1 != 0;
            let values = self.extended_dpi_ranges(f.index, 0)?;
            let y_values = if has_y_axis {
                self.extended_dpi_ranges(f.index, 1)?
            } else {
                Vec::new()
            };
            let data = self.request(f.index, 5, &[0])?;
            need(&data, 10)?;
            if data[0] != 0 {
                return Err(malformed("DPI returned a different sensor"));
            }
            let default = word(&data, 3)?;
            let raw = word(&data, 1)?;
            let current = if raw == 0 { default } else { raw };
            let y_current = if has_y_axis {
                let raw = word(&data, 5)?;
                Some(if raw == 0 { word(&data, 7)? } else { raw })
            } else {
                None
            };
            let lift_off_distance = (caps[2] & 2 != 0).then_some(data[9]);
            if lift_off_distance.is_some_and(|v| v > 3) {
                return Err(malformed(
                    "Unsupported lift-off distance; DPI writes disabled",
                ));
            }
            return Ok(Some((
                f,
                DpiState {
                    current,
                    default,
                    values,
                    sensor_count: 1,
                    extended: true,
                    y_current,
                    y_values,
                    lift_off_distance,
                },
            )));
        }
        let Some(f) = self.feature(0x2201)? else {
            return Ok(None);
        };
        let count = self.request(f.index, 0, &[])?[0];
        if !(1..=8).contains(&count) {
            return Err(malformed("Invalid DPI sensor count"));
        }
        let data = self.request(f.index, 1, &[0])?;
        if data[0] != 0 {
            return Err(malformed("DPI range returned a different sensor"));
        }
        let values = parse_dpi_list(&data[1..])?;
        let data = self.request(f.index, 2, &[0])?;
        need(&data, 5)?;
        if data[0] != 0 {
            return Err(malformed("DPI returned a different sensor"));
        }
        let default = word(&data, 3)?;
        let raw = word(&data, 1)?;
        let current = if raw == 0 { default } else { raw };
        Ok(Some((
            f,
            DpiState {
                current,
                default,
                values,
                sensor_count: count,
                extended: false,
                y_current: None,
                y_values: Vec::new(),
                lift_off_distance: None,
            },
        )))
    }
    pub fn dpi(&mut self) -> Result<Option<DpiState>> {
        Ok(self.dpi_info()?.map(|(_, state)| state))
    }
    pub fn set_dpi(&mut self, value: u16) -> Result<u16> {
        self.set_dpi_if(value, |_, _| Ok(true)).map(|_| value)
    }
    pub(crate) fn set_dpi_if(
        &mut self,
        value: u16,
        permit: impl FnOnce(&mut Self, &DpiState) -> Result<bool>,
    ) -> Result<bool> {
        self.set_dpi_for_owned_value(value, |_| true, permit)
    }

    pub(crate) fn set_dpi_for_owned_value(
        &mut self,
        value: u16,
        still_owned: impl FnOnce(&DpiState) -> bool,
        permit: impl FnOnce(&mut Self, &DpiState) -> Result<bool>,
    ) -> Result<bool> {
        let (f, info) = self
            .dpi_info()?
            .ok_or_else(|| unavailable("Adjustable DPI 2201 is not advertised"))?;
        if !still_owned(&info) {
            return Ok(false);
        }
        if !info.values.contains(&value) {
            return Err(unavailable(
                "Selected DPI is outside the device's advertised values",
            ));
        }
        if !info.supports_y_value(value) {
            return Err(unavailable(
                "Selected DPI is outside the Y sensor's advertised values",
            ));
        }
        if !permit(self, &info)? {
            return Ok(false);
        }
        let [hi, lo] = value.to_be_bytes();
        if info.extended {
            let y = if info.y_current.is_some() {
                [hi, lo]
            } else {
                [0, 0]
            };
            let lod = info.lift_off_distance.unwrap_or(0);
            self.request(f.index, 6, &[0, hi, lo, y[0], y[1], lod])?;
            let data = self.request(f.index, 5, &[0])?;
            need(&data, 10)?;
            let raw = word(&data, 1)?;
            let x = if raw == 0 { word(&data, 3)? } else { raw };
            let raw = word(&data, 5)?;
            let y = if raw == 0 { word(&data, 7)? } else { raw };
            if data[0] != 0
                || x != value
                || (info.y_current.is_some() && y != value)
                || (info.lift_off_distance.is_some() && data[9] != lod)
            {
                return Err(malformed("Extended DPI readback did not match"));
            }
            return Ok(true);
        }
        self.request(f.index, 3, &[0, hi, lo])?;
        let data = self.request(f.index, 2, &[0])?;
        need(&data, 5)?;
        let raw = word(&data, 1)?;
        let readback = if raw == 0 { word(&data, 3)? } else { raw };
        if data[0] != 0 || readback != value {
            return Err(malformed("DPI readback did not match"));
        }
        Ok(true)
    }
    fn rate_info(&mut self) -> Result<Option<(Feature, RateState)>> {
        let extended = self.feature(0x8061)?;
        let (f, is_extended) = if let Some(f) = extended {
            (f, true)
        } else if let Some(f) = self.feature(0x8060)? {
            (f, false)
        } else {
            return Ok(None);
        };
        let flags = self.request(f.index, u8::from(is_extended), &[])?;
        let flags = if is_extended {
            word(&flags, 0)?
        } else {
            u16::from(flags[0])
        };
        let mut values = Vec::new();
        for i in 0..if is_extended { 7 } else { 8 } {
            if flags & (1 << i) != 0 {
                let hz = if is_extended {
                    125u16 << i
                } else {
                    1000 / (i + 1)
                };
                values.push(hz);
            }
        }
        if values.is_empty() {
            return Err(malformed("Device advertised no report rates"));
        }
        let selector = self.request(f.index, if is_extended { 2 } else { 1 }, &[])?[0];
        let current = if is_extended {
            if selector > 6 {
                return Err(malformed("Invalid extended report rate"));
            }
            125 << selector
        } else {
            if !(1..=8).contains(&selector) {
                return Err(malformed("Invalid report period"));
            }
            1000 / u16::from(selector)
        };
        Ok(Some((
            f,
            RateState {
                current,
                values,
                extended: is_extended,
            },
        )))
    }
    pub fn report_rate(&mut self) -> Result<Option<RateState>> {
        Ok(self.rate_info()?.map(|(_, state)| state))
    }
    pub fn set_report_rate(&mut self, hz: u16) -> Result<u16> {
        self.set_report_rate_if(hz, |_, _| Ok(true)).map(|_| hz)
    }
    pub(crate) fn set_report_rate_if(
        &mut self,
        hz: u16,
        permit: impl FnOnce(&mut Self, &RateState) -> Result<bool>,
    ) -> Result<bool> {
        self.set_report_rate_for_owned_value(hz, |_| true, permit)
    }

    pub(crate) fn set_report_rate_for_owned_value(
        &mut self,
        hz: u16,
        still_owned: impl FnOnce(&RateState) -> bool,
        permit: impl FnOnce(&mut Self, &RateState) -> Result<bool>,
    ) -> Result<bool> {
        let (f, info) = self
            .rate_info()?
            .ok_or_else(|| unavailable("Adjustable report rate is not advertised"))?;
        if !still_owned(&info) {
            return Ok(false);
        }
        if !info.values.contains(&hz) {
            return Err(unavailable(
                "Selected report rate is not advertised by this device",
            ));
        }
        if !permit(self, &info)? {
            return Ok(false);
        }
        let selector = if info.extended {
            (hz / 125).ilog2() as u8
        } else {
            (1000 / hz) as u8
        };
        self.request(f.index, if info.extended { 3 } else { 2 }, &[selector])?;
        if self.request(f.index, if info.extended { 2 } else { 1 }, &[])?[0] != selector {
            return Err(malformed("Report rate readback did not match"));
        }
        Ok(true)
    }
    fn lighting_info(
        &mut self,
        preferred_effect: impl Fn(u8) -> Option<u16>,
    ) -> Result<Option<(Feature, LightingState)>> {
        let (id, f) = if let Some(f) = self.feature(0x8071)? {
            (0x8071, f)
        } else if let Some(f) = self.feature(0x8070)? {
            (0x8070, f)
        } else {
            return Ok(None);
        };
        let rgb = id == 0x8071;
        let info = self.request(f.index, 0, if rgb { &[255, 255, 0] } else { &[] })?;
        let (count, readable) = if rgb {
            need(&info, 7)?;
            (info[2], false)
        } else {
            need(&info, 5)?;
            (info[0], word(&info, 3)? & 1 != 0)
        };
        if count > 16 {
            return Err(malformed("Too many lighting zones"));
        }
        let mut zones = Vec::new();
        for index in 0..count {
            let query = [index, 255, 0];
            let data = self.request(
                f.index,
                if rgb { 0 } else { 1 },
                if rgb { &query } else { &query[..1] },
            )?;
            need(&data, if rgb { 6 } else { 5 })?;
            if data[0] != index {
                return Err(malformed("Lighting returned a different zone"));
            }
            let offset = if rgb { 2 } else { 1 };
            let effect_count = data[offset + 2];
            if effect_count > 32 {
                return Err(malformed("Too many zone effects"));
            }
            let mut effects = Vec::new();
            for effect in 0..effect_count {
                let data = self.request(f.index, if rgb { 0 } else { 2 }, &[index, effect, 0])?;
                need(&data, 8)?;
                if data[0] != index || data[1] != effect {
                    return Err(malformed("Lighting effect identity mismatch"));
                }
                let id = word(&data, 2)?;
                effects.push(ZoneEffect { index: effect, id });
                if preferred_effect(index) == Some(id) {
                    break;
                }
            }
            zones.push(LightingZone {
                index,
                location: word(&data, offset)?,
                effects,
            });
        }
        Ok(Some((
            f,
            LightingState {
                feature_id: id,
                readable,
                zones,
            },
        )))
    }
    pub fn lighting(&mut self) -> Result<Option<LightingState>> {
        Ok(self.lighting_info(|_| None)?.map(|(_, state)| state))
    }
    pub fn set_lighting(&mut self, lighting: &Lighting) -> Result<bool> {
        self.set_lighting_zones(lighting, &BTreeMap::new())
    }

    pub fn set_lighting_zones(
        &mut self,
        lighting: &Lighting,
        zones: &BTreeMap<u8, ZoneLighting>,
    ) -> Result<bool> {
        self.set_lighting_guarded(lighting, zones, |_| Ok(()))
    }

    pub(crate) fn set_lighting_guarded(
        &mut self,
        lighting: &Lighting,
        zones: &BTreeMap<u8, ZoneLighting>,
        verify_connection: impl FnMut(&mut Self) -> Result<()>,
    ) -> Result<bool> {
        self.set_lighting_inner(lighting, zones, verify_connection, false)?
            .ok_or_else(|| unavailable("Zone lighting is not advertised"))
    }

    pub(crate) fn set_lighting_if_advertised(
        &mut self,
        lighting: &Lighting,
        zones: &BTreeMap<u8, ZoneLighting>,
        verify_connection: impl FnMut(&mut Self) -> Result<()>,
    ) -> Result<Option<bool>> {
        self.set_lighting_inner(lighting, zones, verify_connection, true)
    }

    fn set_lighting_inner(
        &mut self,
        shared: &Lighting,
        overrides: &BTreeMap<u8, ZoneLighting>,
        mut verify_connection: impl FnMut(&mut Self) -> Result<()>,
        allow_missing: bool,
    ) -> Result<Option<bool>> {
        let settings_for = |index: u8| overrides.get(&index).map_or(shared, |zone| &zone.lighting);
        let preferred = |index| settings_for(index).hidpp_effect_ids().first().copied();
        if overrides.is_empty() && preferred(0).is_none() && !allow_missing {
            return Err(unavailable(
                "This lighting effect has no implemented hardware encoder",
            ));
        }
        if !shared.parameters_valid()
            || overrides
                .iter()
                .any(|(index, zone)| *index >= 16 || !zone.lighting.parameters_valid())
        {
            return Err(malformed("Invalid lighting parameters"));
        }
        let Some((f, info)) = self.lighting_info(preferred)? else {
            return if allow_missing && overrides.is_empty() {
                Ok(None)
            } else {
                Err(unavailable("Zone lighting is not advertised"))
            };
        };
        if info.zones.is_empty() {
            return if allow_missing && overrides.is_empty() {
                Ok(None)
            } else {
                Err(unavailable("Device advertises no lighting zones"))
            };
        }
        for (index, saved) in overrides {
            if !info
                .zones
                .iter()
                .any(|zone| zone.index == *index && zone.location == saved.location)
            {
                return Err(unavailable(
                    "Saved lighting zone layout changed. Review the saved zone settings.",
                ));
            }
        }
        // Preflight every zone before the first write; an absent effect must not partially apply.
        let mut commands = Vec::new();
        for zone in &info.zones {
            let lighting = settings_for(zone.index);
            let effect_ids = lighting.hidpp_effect_ids();
            if effect_ids.is_empty() {
                return Err(unavailable(
                    "This lighting effect has no implemented hardware encoder",
                ));
            }
            let selected = zone.resolve_effect(effect_ids).ok_or_else(|| {
                if lighting.effect == LightingEffect::Cycle
                    && lighting.brightness > 0
                    && lighting.saturation.is_some_and(|value| value < 100)
                {
                    unavailable("Cycle saturation is not available on every lighting zone")
                } else {
                    unavailable("Selected effect is not available on every lighting zone")
                }
            })?;
            let mut params = vec![0; 13];
            params[0] = zone.index;
            params[1] = selected.index;
            let period = (lighting.period_ms as u16).to_be_bytes();
            match selected.id {
                1 => params[2..5].copy_from_slice(&lighting.dimmed_color()),
                3 => {
                    params[7..9].copy_from_slice(&period);
                    params[9] = lighting.brightness;
                }
                10 => {
                    params[2..5].copy_from_slice(&lighting.color);
                    params[5..7].copy_from_slice(&period);
                    params[8] = lighting.brightness;
                }
                SATURATED_CYCLE_EFFECT | WAVE_EFFECT => {
                    let saturation = u16::from(lighting.saturation.unwrap_or(100));
                    params[3] = ((saturation * 255 + 50) / 100) as u8;
                    params[8..10].copy_from_slice(&period);
                    params[10] = lighting.brightness;
                    if selected.id == WAVE_EFFECT {
                        params[11] = match lighting.wave_direction {
                            None => 0,
                            Some(LightingWaveDirection::Horizontal) => 1,
                            Some(LightingWaveDirection::Vertical) => 2,
                            Some(LightingWaveDirection::ReverseHorizontal) => 6,
                            Some(LightingWaveDirection::ReverseVertical) => 7,
                        };
                    }
                }
                _ => {}
            }
            // 8070 enum0 is RAM;8071 bit0 is RAM (bit1 would write EEPROM).
            params[12] = u8::from(info.feature_id == 0x8071);
            commands.push(params);
        }
        for params in &commands {
            verify_connection(self)?;
            self.request(
                f.index,
                if info.feature_id == 0x8071 { 1 } else { 3 },
                params,
            )?;
        }
        if info.readable {
            for params in &commands {
                let data = self.request(f.index, 14, &[params[0]])?;
                need(&data, 12)?;
                if data[..12] != params[..12] {
                    return Err(malformed("Lighting readback did not match"));
                }
            }
        }
        Ok(Some(info.readable))
    }
    pub fn onboard_mode(&mut self) -> Result<Option<u8>> {
        let Some(f) = self.feature(0x8100)? else {
            return Ok(None);
        };
        self.read_onboard_mode(f).map(Some)
    }

    fn read_onboard_mode(&mut self, feature: Feature) -> Result<u8> {
        let mode = self.request(feature.index, 2, &[])?[0];
        if !matches!(mode, 1 | 2) {
            return Err(malformed("Invalid onboard control mode"));
        }
        Ok(mode)
    }

    fn write_onboard_mode(&mut self, feature: Feature, expected: u8) -> Result<()> {
        self.request(feature.index, 1, &[expected])?;
        if self.read_onboard_mode(feature)? != expected {
            return Err(malformed("Control mode readback did not match"));
        }
        Ok(())
    }

    fn read_rgb_control(&mut self, feature: Feature) -> Result<[u8; 2]> {
        let data = self.request_echo(feature.index, 5, &[0])?;
        need(&data, 3)?;
        Ok([data[1], data[2]])
    }

    fn write_rgb_control(&mut self, feature: Feature, expected: [u8; 2]) -> Result<()> {
        self.request_echo(feature.index, 5, &[1, expected[0], expected[1]])?;
        if self.read_rgb_control(feature)? != expected {
            return Err(malformed("RGB control readback did not match"));
        }
        Ok(())
    }

    fn write_rgb_clusters(
        &mut self,
        feature: Feature,
        mut current: [u8; 2],
        clusters: u8,
    ) -> Result<()> {
        if current[0] & SOFTWARE_CLUSTERS != clusters {
            current[0] = (current[0] & !SOFTWARE_CLUSTERS) | clusters;
            self.write_rgb_control(feature, current)?;
        }
        Ok(())
    }

    fn read_legacy_lighting_control(&mut self, feature: Feature) -> Result<[u8; 2]> {
        let data = self.request(feature.index, 7, &[])?;
        need(&data, 2)?;
        if data[0] > 1 {
            return Err(malformed("Invalid legacy lighting control owner"));
        }
        Ok([data[0], u8::from(data[1] != 0)])
    }

    fn write_legacy_lighting_control(&mut self, feature: Feature, expected: [u8; 2]) -> Result<()> {
        self.request(feature.index, 8, &expected)?;
        if self.read_legacy_lighting_control(feature)? != expected {
            return Err(malformed("Legacy lighting control readback did not match"));
        }
        Ok(())
    }

    fn restore_host_mode(
        &mut self,
        change: ModeChange,
        verify_connection: &mut impl FnMut(&mut Self) -> Result<()>,
    ) -> Result<()> {
        match change {
            ModeChange::Onboard { before, .. } => {
                let feature = self
                    .feature(0x8100)?
                    .ok_or_else(|| unavailable("Onboard control is unavailable"))?;
                let current = self.read_onboard_mode(feature)?;
                verify_connection(self)?;
                if current != before {
                    self.write_onboard_mode(feature, before)?;
                }
            }
            ModeChange::Rgb { before, .. } => {
                let feature = self
                    .feature(0x8071)?
                    .ok_or_else(|| unavailable("RGB control is unavailable"))?;
                let current = self.read_rgb_control(feature)?;
                verify_connection(self)?;
                self.write_rgb_clusters(feature, current, before[0] & SOFTWARE_CLUSTERS)?;
            }
            ModeChange::Legacy { before, .. } => {
                let before = before.ok_or_else(|| {
                    unavailable("This device does not report its legacy lighting control mode")
                })?;
                let feature = self
                    .feature(0x8070)?
                    .ok_or_else(|| unavailable("Legacy lighting control is unavailable"))?;
                let current = self.read_legacy_lighting_control(feature)?;
                verify_connection(self)?;
                if current != before {
                    self.write_legacy_lighting_control(feature, before)?;
                }
            }
        }
        Ok(())
    }

    fn host_mode_plan(&mut self, enabled: bool) -> Result<Vec<ModeChange>> {
        let rgb = self.feature(0x8071)?;
        let legacy = if rgb.is_none() {
            self.feature(0x8070)?
        } else {
            None
        };
        if legacy.is_some_and(|feature| feature.version < 1) {
            return Err(unavailable(
                "This lighting version has no supported software takeover; no mode was changed",
            ));
        }
        let onboard = self.feature(0x8100)?;
        if onboard.is_none() && rgb.is_none() && legacy.is_none() {
            return Err(unavailable(
                "This device does not advertise onboard or software lighting control",
            ));
        }
        let mut changes = Vec::new();
        if let Some(feature) = onboard {
            let before = self.read_onboard_mode(feature)?;
            let after = if enabled { 2 } else { 1 };
            if before != after {
                changes.push(ModeChange::Onboard {
                    feature,
                    before,
                    after,
                });
            }
        }
        if let Some(feature) = rgb {
            let before = self.read_rgb_control(feature)?;
            if !changes.is_empty() || before[0] & SOFTWARE_CLUSTERS != u8::from(enabled) {
                changes.push(ModeChange::Rgb { feature, before });
            }
        } else if let Some(feature) = legacy {
            let before = match self.read_legacy_lighting_control(feature) {
                Ok(state) => Some(state),
                Err(Error::HidppRejected {
                    code: 0x07 | 0x09, ..
                }) => None,
                Err(error) => return Err(error),
            };
            if !changes.is_empty() || before.is_none_or(|state| state[0] != u8::from(enabled)) {
                changes.push(ModeChange::Legacy { feature, before });
            }
        }
        Ok(changes)
    }

    /// Change active control mode with readback, retaining the device's previous settings on failure where possible.
    pub fn set_host_mode(
        mut self,
        enabled: bool,
        rollback_deadline: Option<std::time::Instant>,
        software_ids: &mut LightingSoftwareIds,
        mut reopen: impl FnMut(u8, &mut LightingSoftwareIds) -> Result<Self>,
        mut verify_connection: impl FnMut(&mut Self) -> Result<()>,
    ) -> Result<bool> {
        let forward_id = self.software_id();
        let changes = match self.host_mode_plan(enabled) {
            Ok(changes) => changes,
            Err(error) => {
                if !self.is_healthy() {
                    software_ids.retire(forward_id);
                }
                return Err(error);
            }
        };
        if !changes.is_empty() && software_ids.available(Some(forward_id)).is_none() {
            return Err(unavailable(RECONNECT_LIGHTING_DEVICE));
        }
        let mut last_attempted = None;
        let forward = (|| {
            let mut verified = true;
            for (index, change) in changes.iter().copied().enumerate() {
                let mut before_setter = None;
                let result = (|| {
                    match change {
                        ModeChange::Onboard { feature, after, .. } => {
                            verify_connection(&mut self)?;
                            before_setter = Some(self.sent_commands());
                            self.write_onboard_mode(feature, after)
                        }
                        ModeChange::Rgb { feature, before } => {
                            // Onboard changes can refresh the lighting controls.
                            let current = if index == 0 {
                                before
                            } else {
                                self.read_rgb_control(feature)?
                            };
                            verify_connection(&mut self)?;
                            let clusters = u8::from(enabled);
                            if current[0] & SOFTWARE_CLUSTERS != clusters {
                                before_setter = Some(self.sent_commands());
                                self.write_rgb_clusters(feature, current, clusters)?;
                            }
                            Ok(())
                        }
                        ModeChange::Legacy { feature, before } => {
                            let expected = before.map(|state| [u8::from(enabled), state[1]]);
                            let current = if index > 0 && before.is_some() {
                                Some(self.read_legacy_lighting_control(feature)?)
                            } else {
                                before
                            };
                            verify_connection(&mut self)?;
                            before_setter = Some(self.sent_commands());
                            match expected {
                                Some(expected) if Some(expected) != current => {
                                    self.write_legacy_lighting_control(feature, expected)
                                }
                                Some(_) => Ok(()),
                                None => {
                                    self.request(feature.index, 8, &[u8::from(enabled)])?;
                                    verified = false;
                                    Ok(())
                                }
                            }
                        }
                    }
                })();
                if before_setter.is_some_and(|count| self.sent_commands() != count) {
                    last_attempted = Some(index);
                }
                result?;
            }
            if let Err(error) = verify_connection(&mut self) {
                if matches!(error, Error::HidDeviceChanged(_)) {
                    last_attempted = None;
                }
                return Err(unavailable(&format!(
                    "Could not confirm the control mode on the original device: {error}"
                )));
            }
            Ok(verified)
        })();
        let error = match forward {
            Ok(verified) => return Ok(verified),
            Err(error) => error,
        };
        if !self.is_healthy() {
            software_ids.retire(forward_id);
        }
        let Some(last_attempted) = last_attempted else {
            return Err(error);
        };
        self.set_operation_deadline(rollback_deadline);
        let mut recovery = Some(self);
        // Keep the command lock when the reply was complete. A failed
        // transport needs a new handle with a different software ID.
        let mut problems = Vec::new();
        // Changing onboard mode can reset the lighting controls even
        // before the forward lighting setter is reached.
        for (step, attempted) in changes.iter().copied().enumerate() {
            if step > last_attempted {
                match attempted {
                    ModeChange::Legacy { before: None, .. } => {
                        problems.push("Legacy lighting control could not be verified after restoring onboard mode".into());
                        break;
                    }
                    ModeChange::Onboard { .. } => break,
                    _ => {}
                }
            }
            if recovery
                .as_ref()
                .is_none_or(|client: &Self| !client.is_healthy())
            {
                if let Some(failed) = recovery.take() {
                    software_ids.retire(failed.software_id());
                }
                let Some(software_id) = software_ids.available(Some(forward_id)) else {
                    problems.push(RECONNECT_LIGHTING_DEVICE.into());
                    break;
                };
                match reopen(software_id, software_ids) {
                    Ok(client) => recovery = Some(client),
                    Err(error) => {
                        problems.push(error.to_string());
                        break;
                    }
                }
            }
            let mut connection_failed = false;
            let mut verify = |client: &mut Self| {
                let result = verify_connection(client);
                connection_failed = result.is_err();
                result
            };
            if let Err(error) = recovery
                .as_mut()
                .unwrap()
                .restore_host_mode(attempted, &mut verify)
            {
                problems.push(error.to_string());
            }
            if connection_failed {
                break;
            }
        }
        if problems.is_empty()
            && let Err(error) = verify_connection(recovery.as_mut().unwrap())
        {
            problems.push(error.to_string());
        }
        if let Some(client) = recovery.as_ref()
            && !client.is_healthy()
        {
            software_ids.retire(client.software_id());
        }
        Err(unavailable(&if problems.is_empty() {
            format!("Control change failed: {error}. Previous control restored.")
        } else {
            format!(
                "Control change failed: {error}. Could not confirm restoration: {}",
                problems.join(". ")
            )
        }))
    }
    /// A failed transaction gets a new handle before another independent feature is queried.
    pub fn state_with_reconnect(self, reopen: impl FnMut() -> Result<Self>) -> HidppState {
        let mut state = HidppState::default();
        if let Err(error) = self.read_state(&mut state, false, reopen) {
            state.diagnostics.push(format!("Reconnect: {error}"));
        }
        state
    }

    pub(crate) fn light_state_with_reconnect(
        self,
        reopen: impl FnMut() -> Result<Self>,
    ) -> HidppState {
        let mut state = HidppState::default();
        if let Err(error) = self.read_state(&mut state, true, reopen) {
            state.diagnostics.push(format!("Reconnect: {error}"));
        }
        state
    }

    pub(crate) fn state_confirmed(
        self,
        identity: Option<&str>,
        verify: impl FnMut(&mut Self) -> Result<()>,
    ) -> Result<HidppState> {
        self.state_confirmed_with_reply_status(identity, true, verify)
            .map_err(|(error, _)| error)
    }

    pub(crate) fn state_confirmed_with_reply_status(
        mut self,
        identity: Option<&str>,
        full_settings: bool,
        mut verify: impl FnMut(&mut Self) -> Result<()>,
    ) -> std::result::Result<HidppState, (Error, bool)> {
        let unconfirmed = || {
            unavailable(
                "Could not confirm settings after a failed HID++ request. Read the device again.",
            )
        };
        verify(&mut self).map_err(|error| (error, !self.is_healthy()))?;
        let mut state = HidppState {
            identity: identity.map(str::to_owned),
            ..Default::default()
        };
        // Profile activation needs the paired unit's type, not every setting.
        // Keep both forms of the observation on the verified session.
        let mut client = if full_settings {
            self.read_state(&mut state, false, || Err(unconfirmed()))
                .map_err(|error| (error, true))?
        } else {
            state.kind = self
                .device_kind()
                .map_err(|error| (error, !self.is_healthy()))?;
            if state.kind.as_deref().is_none_or(|kind| kind == "UNKNOWN") {
                state.dpi = self.dpi().map_err(|error| (error, !self.is_healthy()))?;
            }
            self
        };
        if !client.is_healthy() {
            return Err((unconfirmed(), true));
        }
        verify(&mut client).map_err(|error| (error, !client.is_healthy()))?;
        Ok(state)
    }

    fn read_state(
        mut self,
        state: &mut HidppState,
        light: bool,
        mut reopen: impl FnMut() -> Result<Self>,
    ) -> Result<Self> {
        macro_rules! read {
            ($field:ident,$method:ident,$label:literal) => {
                if !self.is_healthy() {
                    // Close the failed session before acquiring a new command lock.
                    drop(self);
                    self = reopen()?;
                }
                match self.$method() {
                    Ok(value) => state.$field = value,
                    Err(e) => state.diagnostics.push(format!("{}: {e}", $label)),
                }
            };
        }
        if light {
            read!(illumination, illumination, "Illumination");
            if state.identity.is_none() {
                read!(identity, identity, "Identity");
            }
            read!(name, device_name, "Name");
            read!(lighting, lighting, "RGB lighting");
            return Ok(self);
        }
        if state.identity.is_none() {
            read!(identity, identity, "Identity");
        }
        read!(kind, device_kind, "Type");
        read!(name, device_name, "Name");
        read!(battery, battery, "Battery");
        read!(dpi, dpi, "DPI");
        read!(report_rate, report_rate, "Report rate");
        read!(lighting, lighting, "Lighting");
        read!(onboard_mode, onboard_mode, "Onboard mode");
        if self.device == 0xff && !self.bluetooth && state.kind.as_deref() == Some("RECEIVER") {
            read!(pairing, receiver_pairing, "Receiver pairing information");
        }
        Ok(self)
    }
    pub fn apply_settings(
        self,
        device_id: &str,
        settings: &DeviceSettings,
        is_mouse: bool,
        reopen: impl FnMut() -> Result<Self>,
    ) -> Result<ApplyReport> {
        self.apply_settings_guarded(device_id, settings, is_mouse, reopen, |_| Ok(()))
    }

    pub(crate) fn apply_settings_guarded(
        mut self,
        device_id: &str,
        settings: &DeviceSettings,
        is_mouse: bool,
        mut reopen: impl FnMut() -> Result<Self>,
        mut verify_connection: impl FnMut(&mut Self) -> Result<()>,
    ) -> Result<ApplyReport> {
        const ONBOARD: &str = "Device is in onboard mode. Enable software control before Apply.";
        settings.validate()?;
        let mut report = ApplyReport {
            device_id: device_id.into(),
            ..Default::default()
        };
        if self.onboard_mode()? == Some(1) {
            report.unavailable.push(ONBOARD.into());
            return Ok(report);
        }
        if is_mouse {
            report.unavailable.push("DPI stage storage and physical button assignments are not programmed by this adapter.".into());
        }
        enum Setting {
            Dpi,
            ReportRate,
            Lighting,
        }
        let mut operations = vec![
            ("Report rate", Setting::ReportRate),
            ("Lighting", Setting::Lighting),
        ];
        if is_mouse {
            operations.insert(0, ("DPI", Setting::Dpi));
        }
        for (label, setting) in operations {
            if !self.is_healthy() {
                // A failed transaction invalidates its session. Resume only at the
                // next independent setting after checking the original connection.
                drop(self);
                let mut next = match reopen() {
                    Ok(client) => client,
                    Err(error) => {
                        report.errors.push(format!("Remaining settings: {error}"));
                        break;
                    }
                };
                match next.onboard_mode() {
                    Ok(Some(1)) => {
                        report.unavailable.push(ONBOARD.into());
                        break;
                    }
                    Ok(_) => self = next,
                    Err(error) => {
                        report
                            .errors
                            .push(format!("Could not recheck control mode: {error}"));
                        break;
                    }
                }
            }
            let mut connection_unverified = false;
            let mut verify = |client: &mut Self| {
                verify_connection(client).inspect_err(|_| connection_unverified = true)
            };
            let result = match setting {
                Setting::Dpi => {
                    let dpi = settings.dpi[settings.active_dpi];
                    self.set_dpi_if(dpi, |client, _| verify(client).map(|()| true))
                        .map(|_| format!("Active DPI {dpi} (readback verified)"))
                }
                Setting::ReportRate => {
                    let rate = settings.report_rate;
                    self.set_report_rate_if(rate, |client, _| verify(client).map(|()| true))
                        .map(|_| format!("Report rate {rate} Hz (readback verified)"))
                }
                Setting::Lighting => self
                    .set_lighting_guarded(&settings.lighting, &settings.lighting_zones, &mut verify)
                    .map(|verified| {
                        if verified {
                            "Lighting (RAM only, readback verified)"
                        } else {
                            "Lighting acknowledged (RAM only; no readback available)"
                        }
                        .into()
                    }),
            };
            match result.and_then(|message| verify(&mut self).map(|()| message)) {
                Ok(message) => report.applied.push(message),
                Err(error) => report.errors.push(format!("{label}: {error}")),
            }
            if connection_unverified {
                break;
            }
        }
        Ok(report)
    }
}
