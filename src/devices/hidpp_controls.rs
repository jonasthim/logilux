//! Feature adapters shared across HID++2 devices; all setters require discovery.
use super::{
    ApplyReport,
    hidpp::{Feature, Hidpp, malformed},
    transport::Transport,
};
use crate::{
    error::{Error, Result},
    model::{DeviceSettings, Lighting, LightingEffect},
};
use serde::{Deserialize, Serialize};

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

const WAVE_EFFECT: u16 = 0x16;

impl LightingEffect {
    pub(crate) fn hidpp_id(self) -> Option<u16> {
        match self {
            Self::Off => Some(0),
            Self::Static => Some(1),
            Self::Cycle => Some(3),
            Self::Breathing => Some(10),
            Self::Wave => Some(WAVE_EFFECT),
            _ => None,
        }
    }
}

impl LightingZone {
    fn effect_index(&self, id: u16) -> Option<u8> {
        self.effects
            .iter()
            .find(|effect| effect.id == id)
            .map(|effect| effect.index)
    }
}

impl LightingState {
    pub fn supports_effect(&self, effect: LightingEffect) -> bool {
        effect.hidpp_id().is_some_and(|id| {
            !self.zones.is_empty()
                && self
                    .zones
                    .iter()
                    .all(|zone| zone.effect_index(id).is_some())
        })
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
    pub onboard_mode: Option<u8>,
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
    fn lighting_info(&mut self) -> Result<Option<(Feature, LightingState)>> {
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
                effects.push(ZoneEffect {
                    index: effect,
                    id: word(&data, 2)?,
                });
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
        Ok(self.lighting_info()?.map(|(_, state)| state))
    }
    pub fn set_lighting(&mut self, lighting: &Lighting) -> Result<bool> {
        self.set_lighting_guarded(lighting, |_| Ok(()))
    }

    pub(crate) fn set_lighting_guarded(
        &mut self,
        lighting: &Lighting,
        mut verify_connection: impl FnMut(&mut Self) -> Result<()>,
    ) -> Result<bool> {
        let (f, info) = self
            .lighting_info()?
            .ok_or_else(|| unavailable("Zone lighting is not advertised"))?;
        let effect = if lighting.brightness == 0 {
            LightingEffect::Off
        } else {
            lighting.effect
        };
        let id = effect.hidpp_id().ok_or_else(|| {
            unavailable("This lighting effect has no implemented hardware encoder")
        })?;
        if lighting.brightness > 100 || !(100..=60000).contains(&lighting.period_ms) {
            return Err(malformed("Invalid lighting parameters"));
        }
        if info.zones.is_empty() {
            return Err(unavailable("Device advertises no lighting zones"));
        }
        // Preflight every zone before the first write; an absent effect must not partially apply.
        let mut commands = Vec::new();
        for zone in &info.zones {
            let effect_index = zone.effect_index(id).ok_or_else(|| {
                unavailable("Selected effect is not available on every lighting zone")
            })?;
            let mut params = vec![0; 13];
            params[0] = zone.index;
            params[1] = effect_index;
            let period = (lighting.period_ms as u16).to_be_bytes();
            match id {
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
                WAVE_EFFECT => {
                    params[3] = 0xff; // Full saturation.
                    params[8..10].copy_from_slice(&period);
                    params[10] = lighting.brightness;
                    params[11] = 0; // Cycle direction.
                }
                _ => {}
            }
            // 8070 enum0 is RAM;8071 bit0 is RAM (bit1 would write EEPROM).
            params[12] = u8::from(info.feature_id == 0x8071);
            commands.push(params);
        }
        for params in commands {
            verify_connection(self)?;
            self.request(
                f.index,
                if info.feature_id == 0x8071 { 1 } else { 3 },
                &params,
            )?;
            if info.readable {
                let data = self.request(f.index, 14, &[params[0]])?;
                need(&data, 12)?;
                if data[..12] != params[..12] {
                    return Err(malformed("Lighting readback did not match"));
                }
            }
        }
        Ok(info.readable)
    }
    pub fn onboard_mode(&mut self) -> Result<Option<u8>> {
        let Some(f) = self.feature(0x8100)? else {
            return Ok(None);
        };
        let mode = self.request(f.index, 2, &[])?[0];
        if !matches!(mode, 1 | 2) {
            return Err(malformed("Invalid onboard control mode"));
        }
        Ok(Some(mode))
    }
    /// Explicit user action only; active control mode, not a flash/profile write.
    pub fn set_host_mode(&mut self, enabled: bool) -> Result<()> {
        let rgb = self.feature(0x8071)?;
        let legacy = if rgb.is_none() {
            self.feature(0x8070)?
        } else {
            None
        };
        if legacy.is_some_and(|f| f.version < 1) {
            return Err(unavailable(
                "This lighting version has no supported software takeover; no mode was changed",
            ));
        }
        if let Some(f) = self.feature(0x8100)? {
            let mode = if enabled { 2 } else { 1 };
            self.request(f.index, 1, &[mode])?;
            if self.request(f.index, 2, &[])?[0] != mode {
                return Err(malformed("Control mode readback did not match"));
            }
        }
        if let Some(f) = rgb {
            let wanted = if enabled { 1 } else { 0 };
            self.request(f.index, 5, &[1, wanted, 0])?;
            let readback = self.request(f.index, 5, &[0])?;
            need(&readback, 3)?;
            if readback[1] != wanted || readback[2] != 0 {
                // A responsive device may require a power manager we do not implement.
                self.request(f.index, 5, &[1, 0, 0])?;
                return Err(unavailable(
                    "Device did not accept cluster-only control; returned LED control to firmware",
                ));
            }
        } else if let Some(f) = legacy {
            self.request(f.index, 8, &[u8::from(enabled)])?;
        }
        Ok(())
    }
    /// A failed transaction gets a new handle before another independent feature is queried.
    pub fn state_with_reconnect(mut self, mut reopen: impl FnMut() -> Result<Self>) -> HidppState {
        let mut state = HidppState::default();
        macro_rules! read {
            ($field:ident,$method:ident,$label:literal) => {
                if !self.is_healthy() {
                    // Close the failed session before acquiring a new command lock.
                    drop(self);
                    match reopen() {
                        Ok(client) => self = client,
                        Err(e) => {
                            state.diagnostics.push(format!("Reconnect: {e}"));
                            return state;
                        }
                    }
                }
                match self.$method() {
                    Ok(value) => state.$field = value,
                    Err(e) => state.diagnostics.push(format!("{}: {e}", $label)),
                }
            };
        }
        read!(identity, identity, "Identity");
        read!(kind, device_kind, "Type");
        read!(name, device_name, "Name");
        read!(battery, battery, "Battery");
        read!(dpi, dpi, "DPI");
        read!(report_rate, report_rate, "Report rate");
        read!(lighting, lighting, "Lighting");
        read!(onboard_mode, onboard_mode, "Onboard mode");
        state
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
                    .set_lighting_guarded(&settings.lighting, &mut verify)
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
