use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use uuid::Uuid;

pub const PROFILE_SCHEMA: u32 = 18;
// Keep room for the second schema digit in profiles that were at the old limit.
pub const MAX_PROFILE_JSON: usize = 1024 * 1024 + 1;
pub(crate) const MAX_MACRO_STEPS: usize = 4096;

pub type Result<T> = std::result::Result<T, ModelError>;
#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub struct ModelError(pub String);

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Profile {
    pub schema_version: u32,
    pub id: Uuid,
    pub name: String,
    pub application: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub apply_on_activation: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub follow_playback_eq: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub follow_microphone: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub follow_camera: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub follow_wheel_range: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub follow_button_macros: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub follow_button_mappings: bool,
    pub persistent: bool,
    pub revision: u64,
    pub devices: BTreeMap<String, DeviceSettings>,
    pub bindings: BTreeMap<u16, Assignment>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub button_macros: BTreeMap<String, BTreeMap<u16, Uuid>>,
    /// A target equal to the control ID restores the device's default action.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub button_mappings: BTreeMap<String, BTreeMap<u16, u16>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub script: Option<Box<ProfileScript>>,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProfileScript {
    pub source: String,
    #[serde(default)]
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gaming_keyboard: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gaming_mouse: Option<String>,
}
impl Profile {
    pub(crate) fn disable_automatic_activation(&mut self) {
        self.apply_on_activation = false;
        self.follow_playback_eq = false;
        self.follow_microphone = false;
        self.follow_camera = false;
        self.follow_wheel_range = false;
        self.follow_button_macros = false;
        self.follow_button_mappings = false;
        if let Some(script) = self.script.as_mut() {
            script.enabled = false;
        }
    }

    pub fn new(name: &str) -> Result<Self> {
        validate_name(name.trim())?;
        Ok(Self {
            schema_version: PROFILE_SCHEMA,
            id: Uuid::new_v4(),
            name: name.trim().into(),
            application: None,
            apply_on_activation: false,
            follow_playback_eq: false,
            follow_microphone: false,
            follow_camera: false,
            follow_wheel_range: false,
            follow_button_macros: false,
            follow_button_mappings: false,
            persistent: false,
            revision: 0,
            devices: BTreeMap::new(),
            bindings: BTreeMap::new(),
            button_macros: BTreeMap::new(),
            button_mappings: BTreeMap::new(),
            script: None,
        })
    }
    pub fn validate(&self) -> Result<()> {
        validate_name(&self.name)?;
        require(
            matches!(self.schema_version, 1..=PROFILE_SCHEMA),
            "Unsupported profile schema",
        )?;
        require(!self.id.is_nil(), "Profile identity is missing")?;
        if let Some(script) = &self.script {
            require(
                crate::profile_script::valid_source(&script.source),
                "Profile script must contain Lua source of at most 64 KiB",
            )?;
            for device in [&script.gaming_keyboard, &script.gaming_mouse]
                .into_iter()
                .flatten()
            {
                require(
                    !device.trim().is_empty()
                        && device.len() <= 4096
                        && !device.chars().any(char::is_control),
                    "Invalid script input device identity",
                )?;
            }
        }
        if let Some(app) = &self.application {
            require(
                !app.trim().is_empty() && app.len() <= 4096 && !app.contains('\0'),
                "Invalid application path",
            )?;
        }
        let button_count: usize = self
            .button_macros
            .values()
            .map(BTreeMap::len)
            .chain(self.button_mappings.values().map(BTreeMap::len))
            .sum();
        require(
            self.devices.len() <= 256
                && self.button_macros.len() <= 256
                && self.button_mappings.len() <= 256
                && self.bindings.len() + button_count <= 768,
            "Profile exceeds supported size",
        )?;
        for (id, settings) in &self.devices {
            validate_device_identity(id)?;
            settings.validate()?;
        }
        for (code, assignment) in &self.bindings {
            validate_key(*code)?;
            assignment.validate()?;
        }
        for (device_id, bindings) in &self.button_macros {
            validate_device_identity(device_id)?;
            require(!bindings.is_empty(), "Device has no button bindings")?;
            for (&control_id, &macro_id) in bindings {
                require(valid_macro_button(control_id), "Invalid HID++ macro button")?;
                require(!macro_id.is_nil(), "Macro identity is missing")?;
            }
        }
        for (device_id, mappings) in &self.button_mappings {
            validate_device_identity(device_id)?;
            require(!mappings.is_empty(), "Device has no native button mappings")?;
            if self.follow_button_mappings
                && self.follow_button_macros
                && let Some(macros) = self.button_macros.get(device_id)
            {
                require(
                    !mappings.keys().any(|control| macros.contains_key(control)),
                    "A button cannot automatically apply a native mapping and arm a macro in the same profile",
                )?;
            }
            require(
                mappings.iter().all(|(&source, &target)| {
                    source != 0
                        && target != 0
                        && (!matches!(source, 0x50 | 0x51) || source == target)
                }),
                "Invalid native button mapping",
            )?;
        }
        Ok(())
    }

    pub(crate) fn references_macro(&self, id: Uuid) -> bool {
        self.bindings
            .values()
            .any(|binding| *binding == Assignment::Macro(id))
            || self
                .button_macros
                .values()
                .any(|bindings| bindings.values().any(|&macro_id| macro_id == id))
    }
}

fn validate_device_identity(id: &str) -> Result<()> {
    require(
        !id.is_empty() && id.len() <= 512 && !id.contains('\0'),
        "Invalid device identity",
    )
}

pub(crate) fn valid_macro_button(control_id: u16) -> bool {
    !matches!(control_id, 0 | 0x50 | 0x51)
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub enum Assignment {
    Key(u16),
    Chord(Vec<u16>),
    Macro(Uuid),
    Text(String),
    Launch { program: String, args: Vec<String> },
    Disabled,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum PlaybackLayout {
    #[default]
    Stereo,
    Surround51,
    Surround71,
}
impl PlaybackLayout {
    fn is_stereo(&self) -> bool {
        *self == Self::Stereo
    }
}

/// Canonical FL, FR, FC, LFE, RL, RR, SL, SR input levels.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct SurroundLevels(pub [u8; 8]);

impl Default for SurroundLevels {
    fn default() -> Self {
        Self([10; 8])
    }
}

impl SurroundLevels {
    pub fn valid(self) -> bool {
        self.0.iter().all(|level| *level <= 11)
    }

    fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum SurroundRoom {
    Entertainment = 0,
    #[default]
    Gaming = 1,
    Sports = 2,
}

impl SurroundRoom {
    pub fn from_selector(selector: u8) -> Option<Self> {
        match selector {
            0 => Some(Self::Entertainment),
            1 => Some(Self::Gaming),
            2 => Some(Self::Sports),
            _ => None,
        }
    }

    fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

/// Independent presentation for ordinary two-channel playback.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum StereoPresentation {
    #[default]
    Off = 0,
    Front = 1,
    Wide = 2,
    Traditional = 3,
}

impl StereoPresentation {
    pub fn from_selector(selector: u8) -> Option<Self> {
        match selector {
            0 => Some(Self::Off),
            1 => Some(Self::Front),
            2 => Some(Self::Wide),
            3 => Some(Self::Traditional),
            _ => None,
        }
    }

    fn is_off(&self) -> bool {
        *self == Self::Off
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct DeviceSettings {
    pub dpi: Vec<u16>,
    pub active_dpi: usize,
    pub report_rate: u16,
    pub lighting: Lighting,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub lighting_zones: BTreeMap<u8, ZoneLighting>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub signature_lighting: BTreeMap<SignatureLightingKind, SignatureLightingSettings>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub illumination: Option<IlluminationSettings>,
    pub headset: HeadsetSettings,
    pub eq: [f32; 10],
    #[serde(default, skip_serializing_if = "PlaybackLayout::is_stereo")]
    pub playback_layout: PlaybackLayout,
    #[serde(default, skip_serializing_if = "SurroundLevels::is_default")]
    pub surround_levels: SurroundLevels,
    #[serde(default, skip_serializing_if = "SurroundRoom::is_default")]
    pub surround_room: SurroundRoom,
    #[serde(default, skip_serializing_if = "StereoPresentation::is_off")]
    pub stereo_presentation: StereoPresentation,
    #[serde(default)]
    pub onboard_eq: Option<[i8; 5]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub onboard_parametric_eq: Option<OnboardParametricEq>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub onboard_parametric_slot: Option<u8>,
    #[serde(default)]
    pub camera: BTreeMap<u32, i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wheel_range: Option<u16>,
    #[serde(default)]
    pub voice: crate::dsp::VoiceConfig,
}
impl Default for DeviceSettings {
    fn default() -> Self {
        Self {
            dpi: vec![400, 800, 1600, 3200],
            active_dpi: 1,
            report_rate: 1000,
            lighting: Lighting::default(),
            lighting_zones: BTreeMap::new(),
            signature_lighting: BTreeMap::new(),
            illumination: None,
            headset: HeadsetSettings::default(),
            eq: [0.0; 10],
            playback_layout: PlaybackLayout::Stereo,
            surround_levels: SurroundLevels::default(),
            surround_room: SurroundRoom::default(),
            stereo_presentation: StereoPresentation::default(),
            onboard_eq: None,
            onboard_parametric_eq: None,
            onboard_parametric_slot: None,
            camera: BTreeMap::new(),
            wheel_range: None,
            voice: crate::dsp::VoiceConfig::default(),
        }
    }
}
impl DeviceSettings {
    pub fn validate(&self) -> Result<()> {
        require(
            self.wheel_range
                .is_none_or(|degrees| (40..=2700).contains(&degrees)),
            "Saved steering range must be between 40 and 2700 degrees",
        )?;
        require(
            crate::dsp::VoiceStream::new(&self.voice).is_ok(),
            "Invalid microphone processing configuration",
        )?;
        require(
            !self.dpi.is_empty()
                && self.dpi.len() <= 5
                && self.dpi.iter().all(|n| (50..=44000).contains(n)),
            "DPI must have 1–5 stages between 50 and 44000",
        )?;
        require(
            self.active_dpi < self.dpi.len(),
            "Selected DPI stage does not exist",
        )?;
        require(
            [125, 142, 166, 200, 250, 333, 500, 1000, 2000, 4000, 8000].contains(&self.report_rate),
            "Unsupported report rate",
        )?;
        require(
            self.eq
                .iter()
                .all(|v| v.is_finite() && (-12.0..=12.0).contains(v)),
            "EQ gain must be finite and between -12 and +12 dB",
        )?;
        require(
            self.surround_levels.valid(),
            "Surround speaker levels must be between 0 and 11",
        )?;
        require(
            self.headset.sidetone <= 100
                && self.headset.volume <= 100
                && self.headset.microphone_gain <= 100
                && self.headset.sleep_minutes <= 90,
            "Headset setting is out of range",
        )?;
        require(
            self.lighting.parameters_valid()
                && self
                    .lighting_zones
                    .iter()
                    .all(|(index, zone)| *index < 16 && zone.lighting.parameters_valid())
                && self
                    .signature_lighting
                    .values()
                    .all(|effect| effect.brightness <= 100),
            "Lighting zone, brightness, period or saturation is out of range",
        )?;
        require(
            self.onboard_eq
                .is_none_or(|gains| gains.into_iter().all(|gain| (-12..=12).contains(&gain))),
            "Onboard EQ gain must be between -12 and +12 dB",
        )?;
        require(
            self.onboard_parametric_eq.is_none_or(|eq| eq.valid())
                && self.onboard_parametric_slot.is_none_or(|slot| {
                    slot < 90 && self.onboard_parametric_eq.is_none_or(|eq| eq.slot == slot)
                })
                && (self.onboard_eq.is_none()
                    || self.onboard_parametric_eq.is_none()
                        && self.onboard_parametric_slot.is_none()),
            "Invalid or conflicting onboard parametric EQ settings",
        )?;
        require(
            self.camera.len() <= 128,
            "Camera profile contains too many controls",
        )
    }
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct IlluminationSettings {
    pub enabled: bool,
    pub brightness_lm: u16,
    pub temperature_kelvin: u16,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ZoneLighting {
    pub location: u16,
    pub lighting: Lighting,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Lighting {
    pub effect: LightingEffect,
    pub color: [u8; 3],
    pub brightness: u8,
    pub period_ms: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub saturation: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wave_direction: Option<LightingWaveDirection>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub secondary_color: Option<[u8; 3]>,
}
impl Lighting {
    pub(crate) fn parameters_valid(&self) -> bool {
        self.brightness <= 100
            && (100..=60000).contains(&self.period_ms)
            && self.saturation.is_none_or(|value| value <= 100)
    }

    pub(crate) fn dimmed_color(&self) -> [u8; 3] {
        self.dimmed_rgb(self.color)
    }

    pub(crate) fn dimmed_rgb(&self, color: [u8; 3]) -> [u8; 3] {
        let brightness = u16::from(self.brightness.min(100));
        color.map(|channel| ((u16::from(channel) * brightness + 50) / 100) as u8)
    }
}
impl Default for Lighting {
    fn default() -> Self {
        Self {
            effect: LightingEffect::Static,
            color: [0, 190, 224],
            brightness: 100,
            period_ms: 3000,
            saturation: None,
            wave_direction: None,
            secondary_color: None,
        }
    }
}
/// Independent effects played when the headset starts, shuts down or is inactive.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
pub enum SignatureLightingKind {
    Startup,
    Shutdown,
    Passive,
}

impl SignatureLightingKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Startup => "Startup",
            Self::Shutdown => "Shutdown",
            Self::Passive => "Passive",
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct SignatureLightingSettings {
    pub enabled: bool,
    pub color: [u8; 3],
    pub secondary_color: [u8; 3],
    pub brightness: u8,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum LightingWaveDirection {
    Horizontal,
    Vertical,
    ReverseHorizontal,
    ReverseVertical,
}

impl LightingWaveDirection {
    pub fn label(self) -> &'static str {
        match self {
            Self::Horizontal => "Horizontal",
            Self::Vertical => "Vertical",
            Self::ReverseHorizontal => "Reverse horizontal",
            Self::ReverseVertical => "Reverse vertical",
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum LightingEffect {
    Off,
    Static,
    Breathing,
    Cycle,
    Wave,
    Signature,
    Custom,
    Reactive,
    Audio,
    Screen,
}
/// Exact parameter steps exposed by the G522 hardware EQ.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct OnboardParametricBand {
    pub frequency_hz: u16,
    /// Signed gain in 0.05 dB steps.
    pub gain_steps: i16,
    /// Q in 1/32 increments.
    pub q_steps: u8,
}
impl OnboardParametricBand {
    pub fn valid(self) -> bool {
        (20..=20000).contains(&self.frequency_hz)
            && (-120..=120).contains(&self.gain_steps)
            && self.q_steps != 0
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct OnboardParametricEq {
    pub slot: u8,
    pub bands: [OnboardParametricBand; 10],
}
impl OnboardParametricEq {
    pub fn valid(self) -> bool {
        self.slot < 90 && self.bands.into_iter().all(OnboardParametricBand::valid)
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum HeadsetPromptFrequency {
    Disabled,
    Enabled,
    Partial,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum HeadsetPromptSound {
    Tones,
    EnglishVoice1,
    EnglishVoice2,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct HeadsetSettings {
    pub sidetone: u8,
    pub sleep_minutes: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub battery_saver: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mic_led: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt_frequency: Option<HeadsetPromptFrequency>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt_sound: Option<HeadsetPromptSound>,
    pub volume: u8,
    pub microphone_gain: u8,
    pub microphone_muted: bool,
}
impl Default for HeadsetSettings {
    fn default() -> Self {
        Self {
            sidetone: 0,
            sleep_minutes: 30,
            battery_saver: None,
            mic_led: None,
            prompt_frequency: None,
            prompt_sound: None,
            volume: 70,
            microphone_gain: 70,
            microphone_muted: false,
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct MacroDefinition {
    pub id: Uuid,
    #[serde(default)]
    pub revision: u64,
    pub name: String,
    pub mode: RepeatMode,
    pub steps: Vec<MacroStep>,
}
impl MacroDefinition {
    pub fn new(name: &str) -> Self {
        Self {
            id: Uuid::new_v4(),
            revision: 0,
            name: name.into(),
            mode: RepeatMode::Once,
            steps: vec![],
        }
    }
    pub fn validate(&self) -> Result<()> {
        validate_name(&self.name)?;
        require(!self.id.is_nil(), "Macro identity is missing")?;
        require(
            !self.steps.is_empty() && self.steps.len() <= MAX_MACRO_STEPS,
            "A macro requires 1–4096 steps",
        )?;
        if let RepeatMode::Count(count) = self.mode {
            require(
                (1..=1000).contains(&count),
                "Repeat count must be between 1 and 1000",
            )?;
        }
        let mut pressed = std::collections::BTreeSet::new();
        let mut total_delay = 0u64;
        for step in &self.steps {
            match step {
                MacroStep::KeyDown(code) => {
                    validate_key(*code)?;
                    require(pressed.insert(*code), "Key is already pressed")?;
                }
                MacroStep::KeyUp(code) => {
                    validate_key(*code)?;
                    require(
                        pressed.remove(code),
                        "Cannot release a key that was not pressed",
                    )?;
                }
                MacroStep::Delay(ms) => {
                    require(*ms <= 60000, "A delay cannot exceed 60 seconds")?;
                    total_delay += u64::from(*ms);
                }
                MacroStep::Text(text) => require(
                    text.len() <= 8192 && !text.contains('\0'),
                    "Invalid macro text",
                )?,
            }
        }
        require(
            total_delay <= 600000,
            "A macro cycle cannot exceed ten minutes",
        )
    }
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum RepeatMode {
    Once,
    Count(u16),
    WhileHeld,
    Toggle,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum MacroStep {
    KeyDown(u16),
    KeyUp(u16),
    Delay(u32),
    Text(String),
}

fn require(condition: bool, message: &str) -> Result<()> {
    if condition {
        Ok(())
    } else {
        Err(ModelError(message.into()))
    }
}
pub(crate) fn validate_name(name: &str) -> Result<()> {
    require(
        !name.trim().is_empty()
            && name.chars().count() <= 80
            && !name.chars().any(char::is_control),
        "Name must contain 1–80 printable characters",
    )
}
fn validate_key(code: u16) -> Result<()> {
    require((1..=767).contains(&code), "Invalid Linux input key code")
}
impl Assignment {
    pub fn validate(&self) -> Result<()> {
        match self {
            Self::Key(code) => validate_key(*code),
            Self::Chord(codes) => {
                require(
                    !codes.is_empty() && codes.len() <= 8,
                    "A chord needs 1–8 keys",
                )?;
                let mut unique = std::collections::BTreeSet::new();
                for code in codes {
                    validate_key(*code)?;
                    require(unique.insert(*code), "Duplicate key in chord")?;
                }
                Ok(())
            }
            Self::Macro(id) => require(!id.is_nil(), "Macro identity is missing"),
            Self::Text(text) => require(
                text.len() <= 8192 && !text.contains('\0'),
                "Invalid assignment text",
            ),
            Self::Launch { program, args } => require(
                !program.trim().is_empty()
                    && program.len() <= 4096
                    && !program.contains('\0')
                    && args.len() <= 64
                    && args.iter().all(|s| s.len() <= 8192 && !s.contains('\0')),
                "Invalid program or arguments",
            ),
            Self::Disabled => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn onboard_parametric_profile_validates_exact_steps_and_slot_range() {
        let mut settings = DeviceSettings::default();
        let band = OnboardParametricBand {
            frequency_hz: 20000,
            gain_steps: -120,
            q_steps: 255,
        };
        let eq = OnboardParametricEq {
            slot: 89,
            bands: [band; 10],
        };
        settings.onboard_parametric_eq = Some(eq);
        assert!(settings.validate().is_ok());
        settings.onboard_eq = Some([0; 5]);
        assert!(settings.validate().is_err());
        settings.onboard_eq = None;
        settings.onboard_parametric_slot = Some(88);
        assert!(settings.validate().is_err());
        settings.onboard_parametric_slot = Some(89);
        assert!(settings.validate().is_ok());
        settings.onboard_parametric_eq = None;
        assert!(settings.validate().is_ok());
        settings.onboard_parametric_slot = Some(90);
        assert!(settings.validate().is_err());
        settings.onboard_parametric_slot = None;
        settings.onboard_parametric_eq = Some(OnboardParametricEq { slot: 90, ..eq });
        assert!(settings.validate().is_err());
        let mut eq = eq;
        eq.bands[0].q_steps = 0;
        settings.onboard_parametric_eq = Some(eq);
        assert!(settings.validate().is_err());
    }

    #[test]
    fn headset_sleep_profile_accepts_g522_timer_range() {
        let mut settings = DeviceSettings::default();
        settings.headset.sleep_minutes = 90;
        assert!(settings.validate().is_ok());
        settings.headset.sleep_minutes = 91;
        assert!(settings.validate().is_err());
    }
}
