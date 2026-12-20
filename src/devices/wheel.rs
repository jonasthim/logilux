//! Observe and adjust settings exported by the bound Linux wheel driver.

mod accessory;
pub use accessory::{
    AccessoryChange, AccessoryControl, AccessoryMode, AccessoryState, HandbrakeCurve, ModeReading,
};
pub mod axes;
mod firmware;
mod lighting;
mod pedal_curve;
pub(crate) use firmware::{firmware_candidate, firmware_versions};
pub use lighting::{LightingSlot, LightingSlotChange, SlotEdit, SlotName, SlotPattern};
pub use pedal_curve::{
    Deadzone, PedalAxis, PedalCurve, PedalCurveChange, PedalCurveEdit, Sensitivity,
};

use super::{Connections, Device, observation::Hid};
use crate::error::{Error, Result};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{self, Read, Write},
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Settings {
    pub range_degrees: u16,
    pub pedal_mode: Option<PedalMode>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub range_control: Option<RangeControl>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pedal_control: Option<PedalControl>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub centering_spring: Option<CenteringSpring>,
    #[serde(default)]
    pub tuning: TuningSettings,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<WheelProfile>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub calibration: Option<[u64; 6]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub combined_pedal_access: Option<[u64; 6]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lighting_effect: Option<LightingEffect>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lighting_slot: Option<LightingSlot>,
    #[serde(default)]
    pub pedal_curve_access: [Option<[u64; 6]>; 3],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accessory_access: Option<[u64; 6]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub firmware_access: Option<[u64; 6]>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct RangeControl {
    pub connection: [u64; 6],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile_slot: Option<u8>,
    pub min_degrees: u16,
    pub max_degrees: u16,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct RangeChange {
    pub connection: [u64; 6],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_slot: Option<u8>,
    pub expected_degrees: u16,
    pub degrees: u16,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PedalMode {
    Separate,
    AcceleratorBrake,
    AcceleratorClutch,
}

impl PedalMode {
    fn from_driver(value: u16) -> Option<Self> {
        match value {
            0 => Some(Self::Separate),
            1 => Some(Self::AcceleratorBrake),
            2 => Some(Self::AcceleratorClutch),
            _ => None,
        }
    }

    fn driver_value(self) -> u16 {
        match self {
            Self::Separate => 0,
            Self::AcceleratorBrake => 1,
            Self::AcceleratorClutch => 2,
        }
    }

    #[cfg(feature = "desktop")]
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Separate => "Separate pedal axes",
            Self::AcceleratorBrake => "Combine accelerator and brake",
            Self::AcceleratorClutch => "Combine accelerator and clutch",
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct PedalControl {
    pub connection: [u64; 6],
    pub accelerator_clutch: bool,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct PedalChange {
    pub connection: [u64; 6],
    pub expected_mode: PedalMode,
    pub mode: PedalMode,
}

/// Live setting from the direct-drive wheel's combined-pedal feature.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct CombinedPedals {
    pub connection: [u64; 6],
    pub mode: PedalMode,
    pub writable: bool,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct CenteringSpring {
    pub strength: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub connection: Option<[u64; 6]>,
}

impl CenteringSpring {
    #[cfg(feature = "desktop")]
    pub(crate) fn percent(strength: u16) -> u8 {
        if strength == 0 {
            return 0;
        }
        let max = u32::from(u16::MAX);
        ((u32::from(strength) * 100 + max / 2) / max).max(1) as u8
    }

    #[cfg(feature = "desktop")]
    pub(crate) fn strength_for_percent(self, percent: u8) -> u16 {
        let percent = percent.min(100);
        if percent == Self::percent(self.strength) {
            return self.strength;
        }
        ((u32::from(percent) * u32::from(u16::MAX) + 50) / 100) as u16
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct CenteringSpringChange {
    pub connection: [u64; 6],
    pub expected_strength: u16,
    pub strength: u16,
}

#[derive(Clone, Copy, Debug, Hash, Deserialize, Eq, PartialEq, Ord, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TuningKind {
    ForceFeedback,
    Damping,
    TrueForce,
    Sensitivity,
    FilterAutomatic,
    FilterLevel,
    BrakeForce,
    LedBrightness,
}

impl TuningKind {
    pub(crate) const ALL: [Self; 8] = [
        Self::ForceFeedback,
        Self::Damping,
        Self::TrueForce,
        Self::Sensitivity,
        Self::FilterAutomatic,
        Self::FilterLevel,
        Self::BrakeForce,
        Self::LedBrightness,
    ];

    fn stored_in_onboard_slot(self) -> bool {
        matches!(
            self,
            Self::ForceFeedback
                | Self::Damping
                | Self::TrueForce
                | Self::FilterAutomatic
                | Self::FilterLevel
                | Self::BrakeForce
                | Self::LedBrightness
        )
    }

    fn minimum(self) -> u16 {
        match self {
            Self::FilterLevel => 1,
            _ => 0,
        }
    }

    #[cfg(feature = "desktop")]
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::ForceFeedback => "Force feedback strength",
            Self::Damping => "Damping",
            Self::TrueForce => "TRUEFORCE intensity",
            Self::Sensitivity => "Steering sensitivity",
            Self::FilterAutomatic => "Automatic filter",
            Self::FilterLevel => "Force feedback filter",
            Self::BrakeForce => "Brake force",
            Self::LedBrightness => "LED brightness",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct TuningSettings {
    pub force_feedback: Option<TuningControl>,
    pub damping: Option<TuningControl>,
    pub true_force: Option<TuningControl>,
    pub sensitivity: Option<TuningControl>,
    pub filter_automatic: Option<TuningControl>,
    pub filter_level: Option<TuningControl>,
    pub brake_force: Option<TuningControl>,
    pub led_brightness: Option<TuningControl>,
    pub onboard_filter: Option<FilterPair>,
}

impl TuningSettings {
    pub(crate) fn get(self, kind: TuningKind) -> Option<TuningControl> {
        match kind {
            TuningKind::ForceFeedback => self.force_feedback,
            TuningKind::Damping => self.damping,
            TuningKind::TrueForce => self.true_force,
            TuningKind::Sensitivity => self.sensitivity,
            TuningKind::FilterAutomatic => self.filter_automatic,
            TuningKind::FilterLevel => self.filter_level,
            TuningKind::BrakeForce => self.brake_force,
            TuningKind::LedBrightness => self.led_brightness,
        }
    }

    fn set(&mut self, kind: TuningKind, control: Option<TuningControl>) {
        *match kind {
            TuningKind::ForceFeedback => &mut self.force_feedback,
            TuningKind::Damping => &mut self.damping,
            TuningKind::TrueForce => &mut self.true_force,
            TuningKind::Sensitivity => &mut self.sensitivity,
            TuningKind::FilterAutomatic => &mut self.filter_automatic,
            TuningKind::FilterLevel => &mut self.filter_level,
            TuningKind::BrakeForce => &mut self.brake_force,
            TuningKind::LedBrightness => &mut self.led_brightness,
        } = control;
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct TuningControl {
    pub value: u16,
    pub maximum: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile_slot: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub connection: Option<[u64; 6]>,
}

impl TuningControl {
    #[cfg(feature = "desktop")]
    pub(crate) fn percent(self, value: u16) -> u8 {
        if self.maximum == u16::MAX {
            return CenteringSpring::percent(value);
        }
        value.min(100) as u8
    }

    #[cfg(feature = "desktop")]
    pub(crate) fn value_for_percent(self, percent: u8) -> u16 {
        if self.maximum == u16::MAX {
            return CenteringSpring {
                strength: self.value,
                connection: self.connection,
            }
            .strength_for_percent(percent);
        }
        u16::from(percent.min(100))
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct TuningChange {
    pub kind: TuningKind,
    pub connection: [u64; 6],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_slot: Option<u8>,
    pub expected_value: u16,
    pub value: u16,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
pub struct FilterPair {
    pub slot: u8,
    pub level_connection: [u64; 6],
    pub auto_connection: [u64; 6],
    pub level: u16,
    pub automatic: bool,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct FilterPairChange {
    pub expected: FilterPair,
    pub level: u16,
    pub automatic: bool,
}

impl FilterPairChange {
    pub(crate) fn matches_before(self, settings: Settings) -> bool {
        settings.tuning.onboard_filter == Some(self.expected)
    }

    pub(crate) fn matches_after(self, settings: Settings) -> bool {
        settings.tuning.onboard_filter
            == Some(FilterPair {
                level: self.level,
                automatic: self.automatic,
                ..self.expected
            })
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct WheelProfile {
    pub slot: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub connection: Option<[u64; 6]>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ProfileChange {
    pub connection: [u64; 6],
    pub expected_slot: u8,
    pub slot: u8,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ProfileName {
    pub slot: u8,
    pub name: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ProfileNames {
    pub names: Vec<ProfileName>,
    pub control: Option<ProfileNameControl>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ProfileNameControl {
    pub connection: [u64; 6],
    pub max_bytes: u8,
    pub uppercase: bool,
}

impl ProfileNameControl {
    pub(crate) fn normalized(self, name: &str) -> Option<String> {
        if name.is_empty()
            || name == "?"
            || name.trim() != name
            || name.len() > usize::from(self.max_bytes)
            || !name
                .bytes()
                .all(|byte| byte.is_ascii_graphic() || byte == b' ')
        {
            return None;
        }
        Some(if self.uppercase {
            name.to_ascii_uppercase()
        } else {
            name.into()
        })
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ProfileNameChange {
    pub connection: [u64; 6],
    pub slot: u8,
    pub expected_name: String,
    pub name: String,
}

/// The effect and custom slot reported by the RS50 LIGHTSYNC driver.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
pub struct LightingEffect {
    pub effect: u8,
    pub active_slot: Option<u8>,
    pub profile_slot: Option<u8>,
    pub effect_connection: Option<[u64; 6]>,
    pub slot_connection: Option<[u64; 6]>,
}

impl LightingEffect {
    pub(crate) fn connection_for(self, effect: u8) -> Option<[u64; 6]> {
        match effect {
            1..=4 => self.effect_connection,
            5 => self.slot_connection,
            6..=9 if self.profile_slot.is_none() && self.active_slot.is_some() => {
                self.effect_connection
            }
            _ => None,
        }
    }

    #[cfg(feature = "desktop")]
    pub(crate) fn label(self) -> String {
        if self.effect == 5 && self.active_slot.is_none() {
            "Custom mode (slot unknown)".into()
        } else {
            Self::effect_label(self.effect)
        }
    }

    #[cfg(feature = "desktop")]
    pub(crate) fn effect_label(effect: u8) -> String {
        match effect {
            1 => "Inside to out".into(),
            2 => "Outside to in".into(),
            3 => "Right to left".into(),
            4 => "Left to right".into(),
            5..=9 => format!("Custom {}", effect - 4),
            _ => "Unknown effect".into(),
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct LightingEffectChange {
    pub expected: LightingEffect,
    pub effect: u8,
}

impl LightingEffectChange {
    fn matches_before(self, settings: Settings) -> bool {
        settings.lighting_effect == Some(self.expected)
    }

    fn matches_after(self, settings: Settings) -> bool {
        let active_slot = if self.effect >= 5 {
            Some(self.effect - 5)
        } else {
            self.expected.active_slot
        };
        settings.lighting_effect
            == Some(LightingEffect {
                effect: self.effect,
                active_slot,
                ..self.expected
            })
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum Adjustment {
    Range(RangeChange),
    Pedals(PedalChange),
    CenteringSpring(CenteringSpringChange),
    Tuning(TuningChange),
    Profile(ProfileChange),
    FilterPair(FilterPairChange),
    LightingEffect(LightingEffectChange),
    LightingSlot(Box<LightingSlotChange>),
}

impl Adjustment {
    fn values(&self) -> (u16, u16) {
        match self {
            Self::Range(change) => (change.expected_degrees, change.degrees),
            Self::Pedals(change) => (
                change.expected_mode.driver_value(),
                change.mode.driver_value(),
            ),
            Self::CenteringSpring(change) => (change.expected_strength, change.strength),
            Self::Tuning(change) => (change.expected_value, change.value),
            Self::Profile(change) => (u16::from(change.expected_slot), u16::from(change.slot)),
            Self::FilterPair(_) | Self::LightingEffect(_) | Self::LightingSlot(_) => {
                unreachable!("dedicated adjustment has separate state")
            }
        }
    }

    fn connection(&self) -> [u64; 6] {
        match self {
            Self::Range(change) => change.connection,
            Self::Pedals(change) => change.connection,
            Self::CenteringSpring(change) => change.connection,
            Self::Tuning(change) => change.connection,
            Self::Profile(change) => change.connection,
            Self::FilterPair(_) | Self::LightingEffect(_) | Self::LightingSlot(_) => {
                unreachable!("dedicated adjustment has separate connections")
            }
        }
    }

    fn expected_onboard_slot(&self) -> Option<u8> {
        match self {
            Self::Range(change) => change.expected_slot,
            Self::Tuning(change) => change.expected_slot,
            _ => None,
        }
    }

    fn reading(&self, settings: Settings) -> Option<u16> {
        let (connection, value) = match self {
            Self::Range(change) => {
                let control = settings.range_control?;
                if control.profile_slot != change.expected_slot {
                    return None;
                }
                (control.connection, settings.range_degrees)
            }
            Self::Pedals(_) => (
                settings.pedal_control?.connection,
                settings.pedal_mode?.driver_value(),
            ),
            Self::CenteringSpring(_) => {
                let spring = settings.centering_spring?;
                (spring.connection?, spring.strength)
            }
            Self::Tuning(change) => {
                let control = settings.tuning.get(change.kind)?;
                if control.profile_slot != change.expected_slot {
                    return None;
                }
                (control.connection?, control.value)
            }
            Self::FilterPair(_) | Self::LightingEffect(_) | Self::LightingSlot(_) => return None,
            Self::Profile(_) => {
                let profile = settings.profile?;
                (profile.connection?, u16::from(profile.slot))
            }
        };
        (connection == self.connection()).then_some(value)
    }

    pub(crate) fn matches_before(&self, settings: Settings) -> bool {
        match self {
            Self::FilterPair(change) => change.matches_before(settings),
            Self::LightingEffect(change) => change.matches_before(settings),
            Self::LightingSlot(change) => change.matches_before(settings),
            _ => self.reading(settings) == Some(self.values().0),
        }
    }

    pub(crate) fn matches_after(&self, settings: Settings) -> bool {
        match self {
            Self::FilterPair(change) => change.matches_after(settings),
            Self::LightingEffect(change) => change.matches_after(settings),
            Self::LightingSlot(change) => change.matches_after(settings),
            _ => self.reading(settings) == Some(self.values().1),
        }
    }
}

const PEDAL_ATTRIBUTE: &str = "combine_pedals";
const COMBINED_PEDAL_ATTRIBUTE: &str = "wheel_combined_pedals";
const CENTERING_ATTRIBUTE: &str = "autocenter";
const PROFILE_ATTRIBUTE: &str = "wheel_profile";
const PROFILE_NAMES_ATTRIBUTE: &str = "wheel_profile_names";
const CALIBRATION_ATTRIBUTE: &str = "wheel_calibrate_here";
const LED_EFFECT_ATTRIBUTE: &str = "wheel_led_effect";
const LED_SLOT_ATTRIBUTE: &str = "wheel_led_slot";

struct Driver {
    binding: &'static str,
    range_attribute: &'static str,
    bounds: std::ops::RangeInclusive<u16>,
    pedal_modes: bool,
    centering_spring: bool,
    requires_desktop: bool,
    native_rs50: bool,
    rs50_lightsync: bool,
}

impl Driver {
    const LG4FF: Self = Self {
        binding: "logitech",
        range_attribute: "range",
        bounds: 40..=900,
        pedal_modes: true,
        centering_spring: true,
        requires_desktop: false,
        native_rs50: false,
        rs50_lightsync: false,
    };
    const HIDPP: Self = Self {
        binding: "logitech-hidpp-device",
        range_attribute: "range",
        bounds: 180..=900,
        pedal_modes: false,
        centering_spring: false,
        requires_desktop: false,
        native_rs50: false,
        rs50_lightsync: false,
    };
    const DIRECT_DRIVE: Self = Self {
        binding: "logitech-dd",
        range_attribute: "wheel_range",
        bounds: 90..=2700,
        pedal_modes: false,
        centering_spring: true,
        requires_desktop: true,
        native_rs50: false,
        rs50_lightsync: false,
    };
    const DIRECT_DRIVE_NATIVE_RS50: Self = Self {
        native_rs50: true,
        rs50_lightsync: true,
        ..Self::DIRECT_DRIVE
    };
    const DIRECT_DRIVE_COMPAT_RS50: Self = Self {
        rs50_lightsync: true,
        ..Self::DIRECT_DRIVE
    };
    const TRUEFORCE_PLAYSTATION: Self = Self {
        binding: "logitech-dd",
        ..Self::LG4FF
    };
    const TRUEFORCE_XBOX: Self = Self {
        binding: "logitech-dd",
        ..Self::HIDPP
    };
    const TRUEFORCE_XBOX_DD_ENGINE: Self = Self {
        bounds: 180..=900,
        centering_spring: false,
        requires_desktop: false,
        ..Self::DIRECT_DRIVE
    };

    fn for_device(device: &Device) -> &'static [Self] {
        match device.usb_id.as_str() {
            "046d:c24f" => &[Self::LG4FF],
            "046d:c262" => &[Self::HIDPP],
            "046d:c266" => &[Self::LG4FF, Self::TRUEFORCE_PLAYSTATION],
            "046d:c26e" => &[
                Self::HIDPP,
                Self::TRUEFORCE_XBOX,
                Self::TRUEFORCE_XBOX_DD_ENGINE,
            ],
            "046d:c276" if device.model_id == "rs50_base_drive" => {
                &[Self::DIRECT_DRIVE_NATIVE_RS50]
            }
            "046d:c268" | "046d:c272" if device.model_id == "rs50_base_drive" => {
                &[Self::DIRECT_DRIVE_COMPAT_RS50]
            }
            "046d:c268" | "046d:c272" | "046d:c276"
                if matches!(
                    device.model_id.as_str(),
                    "pro_racing_wheel" | "rs50_base_drive"
                ) =>
            {
                &[Self::DIRECT_DRIVE]
            }
            _ => &[],
        }
    }
}

pub(crate) fn supported(device: &Device) -> bool {
    !Driver::for_device(device).is_empty()
}

pub(crate) fn plan_saved_range(
    sysfs: &Path,
    devices: &[Device],
    connections: &Connections,
    device_id: &str,
    degrees: u16,
    fallback: Option<u16>,
) -> Result<RangeChange> {
    let device = devices
        .iter()
        .find(|device| device.id == device_id)
        .ok_or_else(stale_wheel)?;
    let mut candidates = observations(sysfs, device, connections);
    let (_, current) = candidates.next().ok_or_else(stale_wheel)?;
    let control = current
        .range_control
        .filter(|_| candidates.next().is_none())
        .ok_or_else(|| Error::Unavailable("Wheel range is read-only or ambiguous.".into()))?;
    if control.profile_slot.is_some() {
        return Err(Error::Unavailable(
            "Application profile range requires desktop mode.".into(),
        ));
    }
    let allowed = control.min_degrees..=control.max_degrees;
    if !allowed.contains(&degrees) || fallback.is_some_and(|degrees| !allowed.contains(&degrees)) {
        return Err(Error::Unavailable(format!(
            "The saved range and any fallback must be within {}–{} degrees for this wheel.",
            control.min_degrees, control.max_degrees
        )));
    }
    Ok(RangeChange {
        connection: control.connection,
        expected_slot: None,
        expected_degrees: current.range_degrees,
        degrees,
    })
}

pub(crate) fn readbacks(
    sysfs: &Path,
    devices: &[Device],
    connections: &Connections,
) -> BTreeMap<String, Settings> {
    devices
        .iter()
        .filter_map(|device| {
            let mut readings = observations(sysfs, device, connections);
            let (_, mut settings) = readings.next()?;
            for (_, other) in readings {
                if other.range_degrees != settings.range_degrees
                    || other.pedal_mode != settings.pedal_mode
                {
                    return None;
                }
                settings.range_control = None;
                settings.pedal_control = None;
                settings.tuning.onboard_filter = None;
                settings.calibration = None;
                settings.combined_pedal_access = None;
                settings.lighting_slot = None;
                settings.pedal_curve_access = [None; 3];
                settings.accessory_access = None;
                settings.lighting_effect = settings
                    .lighting_effect
                    .zip(other.lighting_effect)
                    .filter(|(first, second)| {
                        first.effect == second.effect
                            && first.active_slot == second.active_slot
                            && first.profile_slot == second.profile_slot
                    })
                    .map(|(first, _)| LightingEffect {
                        effect_connection: None,
                        slot_connection: None,
                        ..first
                    });
                settings.profile = settings
                    .profile
                    .zip(other.profile)
                    .filter(|(first, second)| first.slot == second.slot)
                    .map(|(first, _)| WheelProfile {
                        connection: None,
                        ..first
                    });
                settings.centering_spring = settings
                    .centering_spring
                    .zip(other.centering_spring)
                    .filter(|(first, second)| first.strength == second.strength)
                    .map(|(first, _)| CenteringSpring {
                        connection: None,
                        ..first
                    });
                for kind in TuningKind::ALL {
                    let control = settings
                        .tuning
                        .get(kind)
                        .zip(other.tuning.get(kind))
                        .filter(|(first, second)| {
                            first.value == second.value
                                && first.maximum == second.maximum
                                && first.profile_slot == second.profile_slot
                        })
                        .map(|(first, _)| TuningControl {
                            connection: None,
                            ..first
                        });
                    settings.tuning.set(kind, control);
                }
            }
            settings.firmware_access = firmware::firmware_access(sysfs, device, connections);
            Some((device.id.clone(), settings))
        })
        .collect()
}

fn observations<'a>(
    sysfs: &'a Path,
    device: &'a Device,
    connections: &'a Connections,
) -> impl Iterator<Item = (BoundWheel<'a>, Settings)> {
    bound_wheels(sysfs, device, connections).filter_map(|wheel| {
        let settings = wheel.read()?;
        Some((wheel, settings))
    })
}

fn bound_wheels<'a>(
    sysfs: &'a Path,
    device: &'a Device,
    connections: &'a Connections,
) -> impl Iterator<Item = BoundWheel<'a>> {
    let drivers = Driver::for_device(device);
    connections
        .physical_interfaces(&device.id)
        .flat_map(move |(node, observed)| {
            drivers
                .iter()
                .filter_map(move |driver| BoundWheel::new(sysfs, node, observed, driver))
        })
}

struct BoundWheel<'a> {
    sysfs: &'a Path,
    observed: &'a Hid,
    driver: &'a Driver,
    endpoint: PathBuf,
    binding: PathBuf,
}

impl<'a> BoundWheel<'a> {
    fn new(sysfs: &'a Path, node: &Path, observed: &'a Hid, driver: &'a Driver) -> Option<Self> {
        observed.usb_path()?;
        if !observed
            .text
            .lines()
            .any(|line| line.starts_with("HID_ID=0003:") || line.starts_with("HID_ID=00000003:"))
        {
            return None;
        }
        Some(Self {
            sysfs,
            observed,
            driver,
            endpoint: sysfs
                .join("class/hidraw")
                .join(node.file_name()?)
                .join("device"),
            binding: sysfs
                .canonicalize()
                .ok()?
                .join("bus/hid/drivers")
                .join(driver.binding),
        })
    }

    fn current(&self) -> bool {
        fs::canonicalize(self.observed.path().join("driver"))
            .as_deref()
            .ok()
            == Some(self.binding.as_path())
            && Hid::read(self.sysfs, &self.endpoint).as_ref() == Some(self.observed)
    }

    fn range_path(&self) -> PathBuf {
        self.observed.path().join(self.driver.range_attribute)
    }

    fn connection(&self, file: &File) -> Option<[u64; 6]> {
        let [hid_dev, hid_ino, usb_dev, usb_ino] = self.observed.usb_identity()?;
        let meta = file.metadata().ok()?;
        Some([hid_dev, hid_ino, usb_dev, usb_ino, meta.dev(), meta.ino()])
    }

    fn writable_connection(&self, path: &Path, reader: &File) -> Option<[u64; 6]> {
        let connection = self.connection(reader)?;
        let writer = attribute(path, true).ok()?;
        (self.connection(&writer) == Some(connection)).then_some(connection)
    }

    fn pedals(&self) -> Option<(PedalMode, Option<PedalControl>)> {
        if !self.driver.pedal_modes {
            return None;
        }
        let path = self.observed.path().join(PEDAL_ATTRIBUTE);
        let reader = attribute(&path, false).ok()?;
        let mode = PedalMode::from_driver(decimal(&reader)?)?;
        let control = self.writable_connection(&path, &reader).map(|connection| {
            // The stock LG4FF driver clamps 2 to 1. new-lg4ff exports these
            // additional controls on the same interface as combine_pedals.
            let extended = self.driver.binding == Driver::TRUEFORCE_PLAYSTATION.binding
                || ["spring_level", "damper_level"]
                    .iter()
                    .all(|name| attribute(&self.observed.path().join(name), false).is_ok());
            PedalControl {
                connection,
                accelerator_clutch: extended,
            }
        });
        Some((mode, control))
    }

    fn desktop_allowed(&self, profile: Option<WheelProfile>) -> bool {
        if !self.driver.requires_desktop {
            return true;
        }
        if let Some(profile) = profile {
            return profile.slot == 0;
        }
        // Older direct-drive drivers can expose only the mode attribute. If
        // a slot attribute exists but its reading conflicts, do not write.
        matches!(fs::symlink_metadata(self.observed.path().join(PROFILE_ATTRIBUTE)), Err(error) if error.kind() == io::ErrorKind::NotFound)
            && attribute(&self.observed.path().join("wheel_mode"), false)
                .ok()
                .and_then(|file| text_value(&file))
                .is_some_and(|mode| mode == "desktop")
    }

    fn centering_spring(&self, desktop_allowed: bool) -> Option<CenteringSpring> {
        if !self.driver.centering_spring {
            return None;
        }
        let path = self.observed.path().join(CENTERING_ATTRIBUTE);
        let reader = attribute(&path, false).ok()?;
        let strength = decimal(&reader)?;
        let connection = desktop_allowed
            .then(|| self.writable_connection(&path, &reader))
            .flatten();
        Some(CenteringSpring {
            strength,
            connection,
        })
    }

    fn tuning_attribute(&self, kind: TuningKind) -> Option<(PathBuf, u16)> {
        let root = self.observed.path();
        let direct_drive =
            self.driver.binding == "logitech-dd" && self.driver.range_attribute == "wheel_range";
        let (attribute_name, maximum) = match kind {
            TuningKind::ForceFeedback
                if direct_drive && root.join("wheel_strength").try_exists().ok()? =>
            {
                ("wheel_strength", 100)
            }
            TuningKind::ForceFeedback
                if matches!(self.driver.binding, "logitech" | "logitech-dd") =>
            {
                ("gain", u16::MAX)
            }
            // The experimental G923 Xbox engine also exports wheel_range,
            // but its hardware uses the classic gain feature. The additional
            // percentage settings are documented for the direct-drive bases.
            TuningKind::Damping if self.driver.requires_desktop => ("wheel_damping", 100),
            TuningKind::TrueForce if self.driver.requires_desktop => ("wheel_trueforce", 100),
            // The compatibility firmware exposes the cached sysfs value but
            // rejects the response-curve setter. Only native RS50 is supported.
            TuningKind::Sensitivity if self.driver.native_rs50 => ("wheel_sensitivity", 100),
            // Compatibility firmware has an explicit level setter but no
            // observable automatic-mode setting.
            TuningKind::FilterAutomatic if self.driver.native_rs50 => ("wheel_ffb_filter_auto", 1),
            TuningKind::FilterLevel if self.driver.requires_desktop => ("wheel_ffb_filter", 15),
            // Compatibility firmware reports a cached brake-force value but
            // rejects the setter. The native RS50 exposes the onboard control.
            TuningKind::BrakeForce if self.driver.native_rs50 => ("wheel_brake_force", 100),
            TuningKind::LedBrightness if self.driver.requires_desktop => {
                ("wheel_led_brightness", 100)
            }
            _ => return None,
        };
        Some((root.join(attribute_name), maximum))
    }

    fn tuning_control(
        &self,
        kind: TuningKind,
        desktop_allowed: bool,
        profile: Option<WheelProfile>,
    ) -> Option<TuningControl> {
        let (path, maximum) = self.tuning_attribute(kind)?;
        if kind == TuningKind::BrakeForce && profile.is_none() {
            return None;
        }
        let profile_slot =
            if self.driver.native_rs50 && kind.stored_in_onboard_slot() && maximum != u16::MAX {
                profile
                    .filter(|profile| profile.slot > 0)
                    .map(|profile| profile.slot)
            } else {
                None
            };
        let reader = attribute(&path, false).ok()?;
        let value = decimal(&reader).filter(|value| (kind.minimum()..=maximum).contains(value))?;
        // Independent native onboard settings use an explicit slot selection.
        // Filter level and automatic mode share a setter payload with a cached
        // sibling field, so onboard edits require an explicit paired operation.
        let writable = if profile_slot.is_some() {
            !matches!(kind, TuningKind::FilterLevel | TuningKind::FilterAutomatic)
                && profile.is_some_and(|profile| profile.connection.is_some())
                && self.profile() == profile
        } else if kind == TuningKind::BrakeForce {
            false
        } else {
            desktop_allowed
                && (maximum == u16::MAX
                    || attribute(&self.observed.path().join("wheel_mode"), false)
                        .ok()
                        .and_then(|file| text_value(&file))
                        .is_some_and(|mode| mode == "desktop"))
        };
        let connection = writable
            .then(|| self.writable_connection(&path, &reader))
            .flatten();
        Some(TuningControl {
            value,
            maximum,
            connection,
            profile_slot,
        })
    }

    fn lighting_effect(&self, profile: Option<WheelProfile>) -> Option<LightingEffect> {
        if !self.driver.rs50_lightsync {
            return None;
        }
        let root = self.observed.path();
        let effect_path = root.join(LED_EFFECT_ATTRIBUTE);
        let slot_path = root.join(LED_SLOT_ATTRIBUTE);
        let reader = attribute(&effect_path, false).ok()?;
        let raw_effect = decimal(&reader).filter(|effect| (1..=9).contains(effect))? as u8;
        let slot_reader = attribute(&slot_path, false).ok();
        let active_slot = slot_reader
            .as_ref()
            .and_then(decimal)
            .filter(|slot| *slot < 5)
            .map(|slot| slot as u8);
        let effect = if raw_effect == 5 {
            // Effect 5 is the driver's alias for the selected custom slot.
            5 + active_slot.unwrap_or(0)
        } else if raw_effect >= 6 && active_slot.is_some_and(|slot| slot != raw_effect - 5) {
            // A broadcast can update the effect and slot cache separately.
            return None;
        } else {
            raw_effect
        };
        let profile_slot = profile
            .filter(|profile| profile.slot > 0)
            .map(|profile| profile.slot);
        let desktop = self.desktop_allowed(profile);
        let onboard = self.driver.native_rs50
            && profile_slot.is_some()
            && profile.is_some_and(|profile| profile.connection.is_some());
        let effect_connection = (desktop || onboard)
            .then(|| self.writable_connection(&effect_path, &reader))
            .flatten();
        // Selecting a custom slot uploads its existing RGB configuration. That
        // is the driver's desktop LIGHTSYNC workflow, separate from onboard
        // effect/brightness authoring.
        let slot_connection = if desktop && active_slot.is_some() {
            slot_reader
                .as_ref()
                .and_then(|reader| self.writable_connection(&slot_path, reader))
        } else {
            None
        };
        if self.profile() != profile {
            return None;
        }
        Some(LightingEffect {
            effect,
            active_slot,
            profile_slot,
            effect_connection,
            slot_connection,
        })
    }

    fn onboard_filter(&self, profile: WheelProfile, tuning: TuningSettings) -> Option<FilterPair> {
        if !self.driver.native_rs50 || profile.slot == 0 || profile.connection.is_none() {
            return None;
        }
        let level = tuning.filter_level?;
        let automatic = tuning.filter_automatic?;
        let (level_path, _) = self.tuning_attribute(TuningKind::FilterLevel)?;
        let (auto_path, _) = self.tuning_attribute(TuningKind::FilterAutomatic)?;
        let level_reader = attribute(&level_path, false).ok()?;
        let auto_reader = attribute(&auto_path, false).ok()?;
        if level.profile_slot != Some(profile.slot)
            || automatic.profile_slot != Some(profile.slot)
            || decimal(&level_reader) != Some(level.value)
            || decimal(&auto_reader) != Some(automatic.value)
        {
            return None;
        }
        Some(FilterPair {
            slot: profile.slot,
            level_connection: self.writable_connection(&level_path, &level_reader)?,
            auto_connection: self.writable_connection(&auto_path, &auto_reader)?,
            level: level.value,
            automatic: automatic.value == 1,
        })
    }

    fn combined_pedal_access(&self, profile: Option<WheelProfile>) -> Option<[u64; 6]> {
        if !self.driver.requires_desktop || !self.desktop_allowed(profile) {
            return None;
        }
        // Opening the attribute checks its identity without issuing the live
        // HID++ GET. Inventory and input polling must not send that command.
        let reader = attribute(&self.observed.path().join(COMBINED_PEDAL_ATTRIBUTE), false).ok()?;
        self.connection(&reader)
    }

    fn calibration(&self) -> Option<[u64; 6]> {
        if !self.driver.requires_desktop {
            return None;
        }
        let writer = attribute(&self.observed.path().join(CALIBRATION_ATTRIBUTE), true).ok()?;
        self.connection(&writer)
    }

    fn profile(&self) -> Option<WheelProfile> {
        if !self.driver.requires_desktop {
            return None;
        }
        let path = self.observed.path().join(PROFILE_ATTRIBUTE);
        let reader = attribute(&path, false).ok()?;
        let slot = decimal(&reader).filter(|slot| *slot <= 5)? as u8;
        let mode = attribute(&self.observed.path().join("wheel_mode"), false)
            .ok()
            .and_then(|file| text_value(&file))?;
        if mode != if slot == 0 { "desktop" } else { "onboard" } {
            return None;
        }
        Some(WheelProfile {
            slot,
            connection: self.writable_connection(&path, &reader),
        })
    }

    fn select_onboard_slot(&self, profile: WheelProfile, deadline: Instant) -> Result<()> {
        // Profile-dependent sysfs values are cached by the driver. Its
        // setters target the active slot, so explicitly select the intended
        // slot for every onboard adjustment even if the cached slot matches.
        let connection = profile.connection.ok_or_else(stale_wheel)?;
        let mut writer = attribute(&self.observed.path().join(PROFILE_ATTRIBUTE), true)?;
        if self.connection(&writer) != Some(connection)
            || self.profile() != Some(profile)
            || !self.current()
            || Instant::now() >= deadline
        {
            return Err(stale_wheel());
        }
        let value = format!("{}\n", profile.slot);
        if writer.write(value.as_bytes())? != value.len()
            || self.profile() != Some(profile)
            || !self.current()
        {
            return Err(Error::Unavailable(
                "The driver did not confirm the requested slot. Refresh wheel before retrying."
                    .into(),
            ));
        }
        Ok(())
    }

    fn read(&self) -> Option<Settings> {
        if !self.current() {
            return None;
        }
        let profile = self.profile();
        let path = self.range_path();
        let range = attribute(&path, false).ok()?;
        let range_degrees =
            decimal(&range).filter(|degrees| self.driver.bounds.contains(degrees))?;
        let pedals = self.pedals();
        let desktop_allowed = self.desktop_allowed(profile);
        let profile_slot = if self.driver.native_rs50 {
            profile
                .filter(|profile| profile.slot > 0)
                .map(|profile| profile.slot)
        } else {
            None
        };
        let range_control = (desktop_allowed
            || (profile_slot.is_some()
                && profile.is_some_and(|profile| profile.connection.is_some())))
        .then(|| self.writable_connection(&path, &range))
        .flatten()
        .map(|connection| RangeControl {
            connection,
            profile_slot,
            min_degrees: *self.driver.bounds.start(),
            max_degrees: *self.driver.bounds.end(),
        });
        let centering_spring = self.centering_spring(desktop_allowed);
        let mut tuning = TuningSettings::default();
        for kind in TuningKind::ALL {
            tuning.set(kind, self.tuning_control(kind, desktop_allowed, profile));
        }
        tuning.onboard_filter = profile.and_then(|profile| self.onboard_filter(profile, tuning));
        if self.driver.requires_desktop && self.profile() != profile {
            return None;
        }
        let lighting_effect = self.lighting_effect(profile);
        let lighting_slot = lighting_effect.and_then(|effect| self.lighting_slot(profile, effect));
        self.current().then_some(Settings {
            range_degrees,
            pedal_mode: pedals.map(|(mode, _)| mode),
            range_control,
            pedal_control: pedals.and_then(|(_, control)| control),
            centering_spring,
            tuning,
            profile,
            calibration: self.calibration(),
            combined_pedal_access: self.combined_pedal_access(profile),
            lighting_effect,
            lighting_slot,
            pedal_curve_access: self.pedal_curve_access(profile),
            accessory_access: self.accessory_access(),
            firmware_access: self.firmware_access(),
        })
    }
}

fn attribute(path: &Path, write: bool) -> io::Result<File> {
    let file = fs::OpenOptions::new()
        .read(!write)
        .write(write)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC)
        .open(path)?;
    if !file.metadata()?.is_file() {
        return Err(io::Error::other("Unexpected wheel attribute type"));
    }
    Ok(file)
}

fn text_value(file: &File) -> Option<String> {
    let mut value = String::new();
    file.take(17).read_to_string(&mut value).ok()?;
    (value.len() <= 16).then(|| value.trim().to_owned())
}

fn decimal(file: &File) -> Option<u16> {
    let value = text_value(file)?;
    value
        .bytes()
        .all(|byte| byte.is_ascii_digit())
        .then(|| value.parse().ok())
        .flatten()
}

fn stale_wheel() -> Error {
    Error::Unavailable("The wheel or its settings changed. Refresh wheel before applying.".into())
}

fn apply_with_progress(
    sysfs: &Path,
    device_id: &str,
    change: Adjustment,
    deadline: Instant,
    writing: impl FnOnce(),
) -> Result<Settings> {
    let (devices, connections) = super::discover_with_connections(sysfs);
    let device = devices
        .iter()
        .find(|device| device.id == device_id)
        .ok_or_else(stale_wheel)?;
    let mut settings = apply_current_wheel(sysfs, device, &connections, change, deadline, writing)?;
    settings.firmware_access = firmware::firmware_access(sysfs, device, &connections);
    Ok(settings)
}

fn apply_current_wheel(
    sysfs: &Path,
    device: &Device,
    connections: &Connections,
    change: Adjustment,
    deadline: Instant,
    writing: impl FnOnce(),
) -> Result<Settings> {
    let mut candidates = observations(sysfs, device, connections);
    let (wheel, before) = candidates.next().ok_or_else(stale_wheel)?;
    if candidates.next().is_some() {
        return Err(Error::Unavailable(
            "More than one interface reports wheel settings.".into(),
        ));
    }
    if !change.matches_before(before) {
        return Err(stale_wheel());
    }
    if let Adjustment::FilterPair(change) = change {
        return apply_filter_pair(&wheel, before, change, deadline, writing, File::write);
    }
    if let Adjustment::LightingEffect(change) = change {
        return apply_lighting_effect(&wheel, before, change, deadline, writing, File::write);
    }
    if let Adjustment::LightingSlot(change) = change {
        return lighting::apply_lighting_slot(
            &wheel,
            before,
            *change,
            deadline,
            writing,
            File::write,
        );
    }
    let path = match change {
        Adjustment::Range(change) => {
            if !wheel.driver.bounds.contains(&change.degrees) {
                return Err(Error::Protocol(format!(
                    "Choose a range from {} to {} degrees.",
                    wheel.driver.bounds.start(),
                    wheel.driver.bounds.end()
                )));
            }
            wheel.range_path()
        }
        Adjustment::Pedals(change) => {
            if change.mode == PedalMode::AcceleratorClutch
                && !before
                    .pedal_control
                    .is_some_and(|control| control.accelerator_clutch)
            {
                return Err(Error::Unavailable(
                    "This driver has no verified accelerator and clutch mode.".into(),
                ));
            }
            wheel.observed.path().join(PEDAL_ATTRIBUTE)
        }
        Adjustment::CenteringSpring(_) => wheel.observed.path().join(CENTERING_ATTRIBUTE),
        Adjustment::Profile(change) => {
            if change.slot > 5 {
                return Err(Error::Protocol(
                    "Choose desktop mode or an onboard wheel slot from 1 to 5.".into(),
                ));
            }
            wheel.observed.path().join(PROFILE_ATTRIBUTE)
        }
        Adjustment::FilterPair(_) | Adjustment::LightingEffect(_) | Adjustment::LightingSlot(_) => {
            unreachable!("dedicated adjustment handled above")
        }
        Adjustment::Tuning(change) => {
            let (path, maximum) = wheel
                .tuning_attribute(change.kind)
                .ok_or_else(stale_wheel)?;
            let minimum = change.kind.minimum();
            if !(minimum..=maximum).contains(&change.value) {
                return Err(Error::Protocol(format!(
                    "Choose a wheel tuning value from {minimum} to {maximum}."
                )));
            }
            path
        }
    };
    let (expected, requested) = change.values();
    if requested == expected {
        return Ok(before);
    }

    let mut file = attribute(&path, true)?;
    if wheel.connection(&file) != Some(change.connection())
        || wheel.read() != Some(before)
        || Instant::now() >= deadline
    {
        return Err(stale_wheel());
    }
    let value = format!("{requested}\n");
    // Mark the write phase before rechecking the deadline so a timed-out
    // caller can distinguish a rejected plan from a possibly started write.
    writing();
    if let Some(slot) = change.expected_onboard_slot() {
        let profile = before
            .profile
            .filter(|profile| profile.slot == slot)
            .ok_or_else(stale_wheel)?;
        wheel.select_onboard_slot(profile, deadline)?;
        if wheel.connection(&file) != Some(change.connection())
            || wheel.connection(&attribute(&path, true)?) != Some(change.connection())
            || wheel.profile() != Some(profile)
            || !wheel.current()
        {
            return Err(stale_wheel());
        }
    }
    if Instant::now() >= deadline {
        return Err(Error::Timeout);
    }
    let actual = file.write(value.as_bytes()).map_err(|error| {
        Error::Unavailable(format!(
            "Wheel adjustment failed. Refresh wheel before retrying. {error}"
        ))
    })?;
    if actual != value.len() {
        return Err(Error::Unavailable(
            "Wheel adjustment is uncertain. Refresh wheel before retrying.".into(),
        ));
    }
    let after = wheel.read().ok_or_else(stale_wheel)?;
    if !change.matches_after(after) {
        return Err(Error::Unavailable(
            "The driver returned a different wheel setting. Refresh wheel before retrying.".into(),
        ));
    }
    Ok(after)
}

fn apply_lighting_effect(
    wheel: &BoundWheel<'_>,
    before: Settings,
    change: LightingEffectChange,
    deadline: Instant,
    writing: impl FnOnce(),
    write: impl FnOnce(&mut File, &[u8]) -> io::Result<usize>,
) -> Result<Settings> {
    let connection = change
        .expected
        .connection_for(change.effect)
        .ok_or_else(|| {
            Error::Unavailable("This effect is not editable in the reported wheel mode.".into())
        })?;
    if change.matches_after(before) {
        return Ok(before);
    }
    // The effect setter selects Custom 2–5 directly without uploading RGB.
    // Raw effect 5 aliases the active slot, so Custom 1 uses the slot selector.
    let select_first_custom = change.effect == 5;
    let path = wheel.observed.path().join(if select_first_custom {
        LED_SLOT_ATTRIBUTE
    } else {
        LED_EFFECT_ATTRIBUTE
    });
    let mut writer = attribute(&path, true)?;
    if wheel.connection(&writer) != Some(connection)
        || wheel.read() != Some(before)
        || Instant::now() >= deadline
    {
        return Err(stale_wheel());
    }
    writing();
    if let Some(slot) = change.expected.profile_slot {
        let profile = before
            .profile
            .filter(|profile| profile.slot == slot)
            .ok_or_else(stale_wheel)?;
        wheel.select_onboard_slot(profile, deadline)?;
        if wheel.connection(&writer) != Some(connection) || wheel.profile() != Some(profile) {
            return Err(stale_wheel());
        }
    }
    if !wheel.current()
        || wheel.connection(&attribute(&path, true)?) != Some(connection)
        || wheel.profile() != before.profile
        || Instant::now() >= deadline
    {
        return Err(stale_wheel());
    }
    let value = format!(
        "{}\n",
        if select_first_custom {
            0
        } else {
            change.effect
        }
    );
    let uncertain = || {
        Error::Unavailable(
            "The wheel lighting may have changed. Refresh wheel before retrying.".into(),
        )
    };
    if write(&mut writer, value.as_bytes()).map_err(|_| uncertain())? != value.len() {
        return Err(uncertain());
    }
    // Slot selection may update the effect cache in a later notification.
    // Check bounded readback rather than sending another command.
    let confirm_deadline = deadline.min(Instant::now() + Duration::from_millis(500));
    loop {
        let after = wheel.read().ok_or_else(uncertain)?;
        if change.matches_after(after) {
            return Ok(after);
        }
        if after.profile != before.profile || Instant::now() >= confirm_deadline || !wheel.current()
        {
            return Err(uncertain());
        }
        std::thread::sleep(
            Duration::from_millis(25)
                .min(confirm_deadline.saturating_duration_since(Instant::now())),
        );
    }
}

fn apply_filter_pair(
    wheel: &BoundWheel<'_>,
    before: Settings,
    change: FilterPairChange,
    deadline: Instant,
    writing: impl FnOnce(),
    mut write: impl FnMut(&mut File, &[u8]) -> io::Result<usize>,
) -> Result<Settings> {
    if !(1..=15).contains(&change.level) {
        return Err(Error::Protocol(
            "Choose a filter level from 1 to 15.".into(),
        ));
    }
    if change.matches_after(before) {
        return Ok(before);
    }
    let expected = change.expected;
    let profile = before
        .profile
        .filter(|profile| profile.slot == expected.slot)
        .ok_or_else(stale_wheel)?;
    let (level_path, _) = wheel
        .tuning_attribute(TuningKind::FilterLevel)
        .ok_or_else(stale_wheel)?;
    let (auto_path, _) = wheel
        .tuning_attribute(TuningKind::FilterAutomatic)
        .ok_or_else(stale_wheel)?;
    let mut level_writer = attribute(&level_path, true)?;
    let mut auto_writer = attribute(&auto_path, true)?;
    let current = || {
        wheel.current()
            && wheel.profile() == Some(profile)
            && attribute(&level_path, false)
                .ok()
                .is_some_and(|file| wheel.connection(&file) == Some(expected.level_connection))
            && attribute(&auto_path, false)
                .ok()
                .is_some_and(|file| wheel.connection(&file) == Some(expected.auto_connection))
    };
    // Open both writers and verify the exact baseline before selecting the slot.
    if wheel.connection(&level_writer) != Some(expected.level_connection)
        || wheel.connection(&auto_writer) != Some(expected.auto_connection)
        || wheel.read() != Some(before)
        || Instant::now() >= deadline
    {
        return Err(stale_wheel());
    }
    let uncertain = || {
        Error::Unavailable(
            "The wheel filter update may be partial. Refresh wheel before retrying.".into(),
        )
    };
    writing();
    wheel.select_onboard_slot(profile, deadline)?;
    if !current() || Instant::now() >= deadline {
        return Err(uncertain());
    }
    // The automatic setter leaves the explicit-level bit clear. Set it first,
    // then send the requested explicit level together with the updated auto bit.
    let auto_value = format!("{}\n", u16::from(change.automatic));
    if write(&mut auto_writer, auto_value.as_bytes()).map_err(|_| uncertain())? != auto_value.len()
    {
        return Err(uncertain());
    }
    if !current()
        || decimal(&attribute(&auto_path, false).map_err(|_| uncertain())?)
            != Some(u16::from(change.automatic))
        || Instant::now() >= deadline
    {
        return Err(uncertain());
    }
    let level_value = format!("{}\n", change.level);
    if write(&mut level_writer, level_value.as_bytes()).map_err(|_| uncertain())?
        != level_value.len()
    {
        return Err(uncertain());
    }
    let after = wheel.read().ok_or_else(uncertain)?;
    if !change.matches_after(after) {
        return Err(uncertain());
    }
    Ok(after)
}

fn read_combined_pedals(
    wheel: &BoundWheel<'_>,
    profile: Option<WheelProfile>,
    connection: [u64; 6],
    deadline: Instant,
) -> Result<CombinedPedals> {
    let path = wheel.observed.path().join(COMBINED_PEDAL_ATTRIBUTE);
    let reader = attribute(&path, false)?;
    if wheel.connection(&reader) != Some(connection)
        || wheel.combined_pedal_access(profile) != Some(connection)
        || wheel.profile() != profile
        || !wheel.current()
        || Instant::now() >= deadline
    {
        return Err(stale_wheel());
    }
    let mode = match decimal(&reader) {
        Some(0) => PedalMode::Separate,
        Some(1) => PedalMode::AcceleratorBrake,
        _ => {
            return Err(Error::Unavailable(
                "The driver did not report a combined pedal mode.".into(),
            ));
        }
    };
    let writable = wheel.writable_connection(&path, &reader) == Some(connection);
    if wheel.combined_pedal_access(profile) != Some(connection)
        || wheel.profile() != profile
        || !wheel.current()
        || Instant::now() >= deadline
    {
        return Err(stale_wheel());
    }
    Ok(CombinedPedals {
        connection,
        mode,
        writable,
    })
}

fn combined_pedals(
    sysfs: &Path,
    device_id: &str,
    connection: [u64; 6],
    change: Option<PedalChange>,
    deadline: Instant,
) -> Result<CombinedPedals> {
    combined_pedals_with_write(sysfs, device_id, connection, change, deadline, File::write)
}

fn combined_pedals_with_write(
    sysfs: &Path,
    device_id: &str,
    connection: [u64; 6],
    change: Option<PedalChange>,
    deadline: Instant,
    write: impl FnOnce(&mut File, &[u8]) -> io::Result<usize>,
) -> Result<CombinedPedals> {
    let (devices, connections) = super::discover_with_connections(sysfs);
    let device = devices
        .iter()
        .find(|device| device.id == device_id)
        .ok_or_else(stale_wheel)?;
    let mut candidates = observations(sysfs, device, &connections);
    let (wheel, settings) = candidates.next().ok_or_else(stale_wheel)?;
    if candidates.next().is_some() || settings.combined_pedal_access != Some(connection) {
        return Err(stale_wheel());
    }
    let profile = settings.profile;
    let before = read_combined_pedals(&wheel, profile, connection, deadline)?;
    let Some(change) = change else {
        return Ok(before);
    };
    if change.connection != connection || change.expected_mode != before.mode || !before.writable {
        return Err(stale_wheel());
    }
    if change.mode == PedalMode::AcceleratorClutch {
        return Err(Error::Protocol(
            "This wheel combines accelerator and brake only.".into(),
        ));
    }
    if change.mode == before.mode {
        return Ok(before);
    }
    let mut writer = attribute(&wheel.observed.path().join(COMBINED_PEDAL_ATTRIBUTE), true)?;
    if wheel.connection(&writer) != Some(connection)
        || wheel.combined_pedal_access(profile) != Some(connection)
        || wheel.profile() != profile
        || !wheel.current()
        || Instant::now() >= deadline
    {
        return Err(stale_wheel());
    }
    let uncertain = || {
        Error::Unavailable(
            "The combined pedal mode may have changed. Refresh pedal mode before retrying.".into(),
        )
    };
    let value = format!("{}\n", change.mode.driver_value());
    if write(&mut writer, value.as_bytes()).map_err(|_| uncertain())? != value.len() {
        return Err(uncertain());
    }
    let after =
        read_combined_pedals(&wheel, profile, connection, deadline).map_err(|_| uncertain())?;
    if after.mode != change.mode {
        return Err(uncertain());
    }
    Ok(after)
}

fn calibrate_here(
    sysfs: &Path,
    device_id: &str,
    connection: [u64; 6],
    deadline: Instant,
) -> Result<()> {
    let (devices, connections) = super::discover_with_connections(sysfs);
    let device = devices
        .iter()
        .find(|device| device.id == device_id)
        .ok_or_else(stale_wheel)?;
    let mut candidates = observations(sysfs, device, &connections);
    let (wheel, settings) = candidates.next().ok_or_else(stale_wheel)?;
    if candidates.next().is_some() || settings.calibration != Some(connection) {
        return Err(stale_wheel());
    }
    let mut writer = attribute(&wheel.observed.path().join(CALIBRATION_ATTRIBUTE), true)?;
    if wheel.connection(&writer) != Some(connection)
        || wheel.calibration() != Some(connection)
        || !wheel.current()
        || Instant::now() >= deadline
    {
        return Err(stale_wheel());
    }
    // The driver reads the physical encoder and writes its value as the new
    // centre. Its action has no independent centre-value readback.
    let uncertain = || {
        Error::Unavailable(
            "The wheel calibration may have changed. Check the physical centre before retrying."
                .into(),
        )
    };
    if writer.write(b"1\n").map_err(|error| {
        Error::Unavailable(format!(
            "Wheel calibration failed. Check the physical centre before retrying. {error}"
        ))
    })? != 2
        || !wheel.current()
        || wheel.calibration() != Some(connection)
    {
        return Err(uncertain());
    }
    Ok(())
}

fn parse_profile_names(text: &str) -> Result<Vec<ProfileName>> {
    let mut seen = [false; 6];
    let mut names = Vec::new();
    for line in text.lines() {
        let (slot, name) = line
            .split_once(':')
            .ok_or_else(|| Error::Protocol("Malformed wheel profile name list".into()))?;
        let slot = slot
            .parse::<u8>()
            .ok()
            .filter(|slot| (1..=5).contains(slot))
            .ok_or_else(|| Error::Protocol("Invalid wheel profile slot".into()))?;
        if std::mem::replace(&mut seen[usize::from(slot)], true) {
            return Err(Error::Protocol("Duplicate wheel profile slot".into()));
        }
        let name = name.strip_prefix(' ').unwrap_or(name);
        if name == "?" {
            continue;
        }
        if name.is_empty() || name.len() > 16 || name.chars().any(char::is_control) {
            return Err(Error::Protocol("Invalid wheel profile name".into()));
        }
        names.push(ProfileName {
            slot,
            name: name.into(),
        });
    }
    Ok(names)
}

fn read_profile_names_on_wheel(
    wheel: &BoundWheel<'_>,
    rs50: bool,
    deadline: Instant,
) -> Result<ProfileNames> {
    if !wheel.current() || Instant::now() >= deadline {
        return Err(stale_wheel());
    }
    let path = wheel.observed.path().join(PROFILE_NAMES_ATTRIBUTE);
    let file = attribute(&path, false)?;
    let connection = wheel.connection(&file).ok_or_else(stale_wheel)?;
    let writable = wheel.writable_connection(&path, &file);
    let mut text = String::new();
    file.take(513).read_to_string(&mut text)?;
    if text.len() > 512
        || wheel.connection(&attribute(&path, false)?) != Some(connection)
        || !wheel.current()
        || Instant::now() >= deadline
    {
        return Err(stale_wheel());
    }
    Ok(ProfileNames {
        names: parse_profile_names(&text)?,
        control: writable.map(|connection| ProfileNameControl {
            connection,
            max_bytes: if rs50 { 9 } else { 14 },
            uppercase: rs50,
        }),
    })
}

fn profile_names(
    sysfs: &Path,
    device_id: &str,
    change: Option<ProfileNameChange>,
    deadline: Instant,
) -> Result<ProfileNames> {
    let (devices, connections) = super::discover_with_connections(sysfs);
    let device = devices
        .iter()
        .find(|device| device.id == device_id)
        .ok_or_else(stale_wheel)?;
    let mut candidates = observations(sysfs, device, &connections);
    let (wheel, settings) = candidates.next().ok_or_else(stale_wheel)?;
    if candidates.next().is_some() || settings.profile.is_none() || Instant::now() >= deadline {
        return Err(stale_wheel());
    }
    let rs50 = device.model_id == "rs50_base_drive";
    let before = read_profile_names_on_wheel(&wheel, rs50, deadline)?;
    let Some(change) = change else {
        return Ok(before);
    };
    let control = before
        .control
        .filter(|control| control.connection == change.connection)
        .ok_or_else(stale_wheel)?;
    let requested = control.normalized(&change.name).ok_or_else(|| {
        Error::Protocol(format!(
            "Choose a printable profile name from 1 to {} bytes.",
            control.max_bytes
        ))
    })?;
    if !before
        .names
        .iter()
        .any(|name| name.slot == change.slot && name.name == change.expected_name)
    {
        return Err(stale_wheel());
    }
    if change.expected_name == requested {
        return Ok(before);
    }
    let path = wheel.observed.path().join(PROFILE_NAMES_ATTRIBUTE);
    let mut writer = attribute(&path, true)?;
    if wheel.connection(&writer) != Some(control.connection)
        || !wheel.current()
        || Instant::now() >= deadline
    {
        return Err(stale_wheel());
    }
    // The slot number is part of the driver write. Selecting or altering
    // the currently active slot is unnecessary when renaming another slot.
    let value = format!("{}: {requested}\n", change.slot);
    let uncertain = || {
        Error::Unavailable(
            "Wheel profile rename could not be confirmed. Refresh profile names before retrying."
                .into(),
        )
    };
    let written = writer.write(value.as_bytes()).map_err(|error| {
        Error::Unavailable(format!(
            "Wheel profile rename failed. Refresh profile names before retrying. {error}"
        ))
    })?;
    if written != value.len() {
        return Err(uncertain());
    }
    let after = read_profile_names_on_wheel(&wheel, rs50, deadline).map_err(|_| uncertain())?;
    if after.control != Some(control)
        || !after
            .names
            .iter()
            .any(|name| name.slot == change.slot && name.name == requested)
    {
        return Err(uncertain());
    }
    Ok(after)
}

#[derive(Clone, Copy)]
pub(crate) enum ReadKind {
    Pedal {
        axis: PedalAxis,
        connection: [u64; 6],
    },
    Accessory {
        connection: [u64; 6],
    },
}

pub(crate) enum ReadResult {
    Pedal {
        axis: PedalAxis,
        state: Option<PedalCurve>,
    },
    Accessory(AccessoryState),
}

#[derive(Default)]
pub(crate) struct AdjustmentWorker(crate::device_operation::Worker);

impl AdjustmentWorker {
    pub fn request(
        &mut self,
        sysfs: PathBuf,
        device_id: String,
        change: Adjustment,
    ) -> Result<Settings> {
        self.request_until(
            sysfs,
            device_id,
            change,
            Instant::now() + Duration::from_secs(2),
        )
        .0
    }

    pub fn request_until(
        &mut self,
        sysfs: PathBuf,
        device_id: String,
        change: Adjustment,
        deadline: Instant,
    ) -> (Result<Settings>, bool) {
        let budget = deadline.saturating_duration_since(Instant::now());
        if budget.is_zero() {
            return (Err(Error::Timeout), false);
        }
        let started = Arc::new(AtomicBool::new(false));
        let writing = Arc::clone(&started);
        let result = self.0.exchange(
            "wheel-adjustment",
            "Waiting for the previous wheel adjustment. Refresh wheel when it finishes.",
            "The wheel adjustment is still pending. Refresh wheel before retrying.",
            budget,
            move |worker_deadline| {
                apply_with_progress(
                    &sysfs,
                    &device_id,
                    change,
                    deadline.min(worker_deadline),
                    || writing.store(true, Ordering::SeqCst),
                )
            },
        );
        (result, started.load(Ordering::SeqCst))
    }

    pub fn combined_pedals(
        &mut self,
        sysfs: PathBuf,
        device_id: String,
        connection: [u64; 6],
        change: Option<PedalChange>,
        client_deadline: Option<Instant>,
    ) -> Result<CombinedPedals> {
        let now = Instant::now();
        let deadline = now + Duration::from_secs(if change.is_some() { 6 } else { 3 });
        let deadline = client_deadline.map_or(deadline, |client| client.min(deadline));
        let budget = deadline.saturating_duration_since(now);
        if budget.is_zero() {
            return Err(Error::Timeout);
        }
        self.0.exchange(
            "wheel-combined-pedals",
            "Wait for the previous wheel operation before reading pedal mode.",
            "The pedal mode operation is still pending. Refresh before retrying.",
            budget,
            move |worker_deadline| {
                combined_pedals(
                    &sysfs,
                    &device_id,
                    connection,
                    change,
                    deadline.min(worker_deadline),
                )
            },
        )
    }

    pub fn pedal_curve(
        &mut self,
        sysfs: PathBuf,
        device_id: String,
        axis: PedalAxis,
        connection: [u64; 6],
        change: Option<PedalCurveChange>,
        client_deadline: Option<Instant>,
    ) -> Result<Option<PedalCurve>> {
        let now = Instant::now();
        let deadline = now + Duration::from_secs(if change.is_some() { 12 } else { 6 });
        let deadline = client_deadline.map_or(deadline, |client| client.min(deadline));
        let budget = deadline.saturating_duration_since(now);
        if budget.is_zero() {
            return Err(Error::Timeout);
        }
        self.0.exchange(
            "wheel-pedal-curve",
            "Wait for the previous wheel operation before editing pedal response.",
            if change.is_some() {
                "Pedal response may have changed. Wait for the operation to finish, then choose Refresh wheel before retrying."
            } else {
                "The pedal response read is still pending. Choose Refresh wheel when it finishes."
            },
            budget,
            move |worker_deadline| {
                pedal_curve::pedal_curve(
                    &sysfs,
                    &device_id,
                    axis,
                    connection,
                    change,
                    deadline.min(worker_deadline),
                )
            },
        )
    }

    pub fn accessory(
        &mut self,
        sysfs: PathBuf,
        device_id: String,
        connection: [u64; 6],
        change: Option<AccessoryChange>,
        client_deadline: Option<Instant>,
    ) -> Result<AccessoryState> {
        let now = Instant::now();
        let deadline = now + Duration::from_secs(if change.is_some() { 24 } else { 16 });
        let deadline = client_deadline.map_or(deadline, |client| client.min(deadline));
        let budget = deadline.saturating_duration_since(now);
        if budget.is_zero() {
            return Err(Error::Timeout);
        }
        self.0.exchange(
            "wheel-accessory",
            "Wait for the previous wheel operation before editing an accessory.",
            if change.is_some() {
                "The accessory setting may have changed. Wait for the operation to finish, then choose Refresh wheel before retrying."
            } else {
                "The accessory read is still pending. Choose Refresh wheel when it finishes."
            },
            budget,
            move |worker_deadline| {
                accessory::accessory(
                    &sysfs,
                    &device_id,
                    connection,
                    change,
                    deadline.min(worker_deadline),
                )
            },
        )
    }

    pub fn start_read(
        &mut self,
        sysfs: PathBuf,
        device_id: String,
        kind: ReadKind,
        client_deadline: Option<Instant>,
    ) -> Result<(std::sync::mpsc::Receiver<Result<ReadResult>>, Instant)> {
        let now = Instant::now();
        let duration = match kind {
            ReadKind::Pedal { .. } => Duration::from_secs(6),
            ReadKind::Accessory { .. } => Duration::from_secs(16),
        };
        let deadline = now + duration;
        let deadline = client_deadline.map_or(deadline, |client| client.min(deadline));
        let budget = deadline.saturating_duration_since(now);
        if budget.is_zero() {
            return Err(Error::Timeout);
        }
        self.0.start(
            "wheel-driver-read",
            "Wait for the previous wheel operation before reading settings.",
            budget,
            move |worker_deadline| {
                let deadline = deadline.min(worker_deadline);
                match kind {
                    ReadKind::Pedal { axis, connection } => {
                        let state = pedal_curve::pedal_curve(
                            &sysfs, &device_id, axis, connection, None, deadline,
                        )?;
                        Ok(ReadResult::Pedal { axis, state })
                    }
                    ReadKind::Accessory { connection } => {
                        accessory::accessory(&sysfs, &device_id, connection, None, deadline)
                            .map(ReadResult::Accessory)
                    }
                }
            },
        )
    }

    pub fn calibrate(
        &mut self,
        sysfs: PathBuf,
        device_id: String,
        connection: [u64; 6],
        client_deadline: Option<Instant>,
    ) -> Result<()> {
        let now = Instant::now();
        let deadline = now + Duration::from_secs(6);
        let deadline = client_deadline.map_or(deadline, |client| client.min(deadline));
        let budget = deadline.saturating_duration_since(now);
        if budget.is_zero() {
            return Err(Error::Timeout);
        }
        self.0.exchange(
            "wheel-calibration",
            "Wait for the previous wheel operation before calibrating.",
            "Wheel calibration is still pending. Check the physical centre before retrying.",
            budget,
            move |worker_deadline| {
                calibrate_here(
                    &sysfs,
                    &device_id,
                    connection,
                    deadline.min(worker_deadline),
                )
            },
        )
    }

    pub fn profile_names(
        &mut self,
        sysfs: PathBuf,
        device_id: String,
        change: Option<ProfileNameChange>,
        client_deadline: Option<Instant>,
    ) -> Result<ProfileNames> {
        let rename = change.is_some();
        let now = Instant::now();
        let deadline = now + Duration::from_secs(if rename { 6 } else { 3 });
        let deadline = client_deadline.map_or(deadline, |client| client.min(deadline));
        let budget = deadline.saturating_duration_since(now);
        if budget.is_zero() {
            return Err(Error::Timeout);
        }
        self.0.exchange(
            "wheel-profile-names",
            "Wait for the previous wheel operation before reading profile names.",
            if rename {
                "Wheel profile rename is still pending. Refresh names before retrying."
            } else {
                "Wheel profile names are still pending. Refresh when the driver responds."
            },
            budget,
            move |worker_deadline| {
                profile_names(&sysfs, &device_id, change, deadline.min(worker_deadline))
            },
        )
    }

    #[cfg(test)]
    pub(crate) fn hold_test_read(
        &mut self,
        released: std::sync::mpsc::Receiver<()>,
    ) -> std::sync::mpsc::Receiver<Result<ReadResult>> {
        self.0
            .start(
                "held-test-read",
                "busy",
                Duration::from_secs(6),
                move |_| {
                    released.recv().unwrap();
                    Ok(ReadResult::Pedal {
                        axis: PedalAxis::Brake,
                        state: None,
                    })
                },
            )
            .unwrap()
            .0
    }

    pub fn finish_read(&mut self) {
        self.0.finish_result();
    }

    pub fn abandon_read(&mut self) {
        self.0.abandon_result();
    }

    pub fn active(&self) -> bool {
        self.0.active()
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::{os::unix::fs::symlink, path::PathBuf};

    fn apply(
        sysfs: &Path,
        device_id: &str,
        change: Adjustment,
        deadline: Instant,
    ) -> Result<Settings> {
        apply_with_progress(sysfs, device_id, change, deadline, || {})
    }

    pub(crate) fn interface(
        sysfs: &Path,
        node: &str,
        port: &str,
        product: &str,
        driver: &str,
    ) -> PathBuf {
        let usb = sysfs.join("devices").join(port);
        let hid = usb.join(node);
        let endpoint = sysfs.join("class/hidraw").join(node);
        let driver = sysfs.join("bus/hid/drivers").join(driver);
        for path in [&hid, &endpoint, &driver] {
            fs::create_dir_all(path).unwrap();
        }
        fs::write(usb.join("idVendor"), "046d\n").unwrap();
        fs::write(usb.join("idProduct"), product).unwrap();
        fs::write(
            hid.join("uevent"),
            format!("HID_ID=0003:0000046D:0000{product}\nHID_UNIQ=same-serial\n"),
        )
        .unwrap();
        symlink(driver, hid.join("driver")).unwrap();
        symlink(&hid, endpoint.join("device")).unwrap();
        hid
    }

    fn discover(sysfs: &Path) -> (Vec<Device>, BTreeMap<String, Settings>) {
        let (devices, connections) = super::super::discover_with_connections(sysfs);
        let settings = readbacks(sysfs, &devices, &connections);
        (devices, settings)
    }

    #[test]
    fn wheel_tuning_uses_documented_driver_attributes_and_scales() {
        let root = tempfile::tempdir().unwrap();
        let sysfs = root.path();
        let g29 = interface(sysfs, "hidraw1", "1-1", "C24F", "logitech");
        let g920 = interface(sysfs, "hidraw2", "1-2", "C262", "logitech-hidpp-device");
        let pro = interface(sysfs, "hidraw3", "1-3", "C272", "logitech-dd");
        fs::write(
            pro.parent().unwrap().join("product"),
            "Logitech PRO Racing Wheel",
        )
        .unwrap();
        let rs50 = interface(sysfs, "hidraw4", "1-4", "C276", "logitech-dd");
        let compat = interface(sysfs, "hidraw5", "1-5", "C272", "logitech-dd");
        for path in [&rs50, &compat] {
            fs::write(
                path.parent().unwrap().join("product"),
                "RS50 Base for PlayStation/PC",
            )
            .unwrap();
            fs::write(path.join("wheel_range"), "540\n").unwrap();
            fs::write(path.join("wheel_mode"), "desktop\n").unwrap();
            fs::write(path.join("wheel_sensitivity"), "50\n").unwrap();
        }
        for path in [&g29, &g920] {
            fs::write(path.join("range"), "540\n").unwrap();
            fs::write(path.join("gain"), "32768\n").unwrap();
        }
        fs::write(pro.join("wheel_range"), "540\n").unwrap();
        fs::write(pro.join("wheel_mode"), "desktop\n").unwrap();
        for (attribute, value) in [
            ("wheel_strength", 60),
            ("wheel_damping", 20),
            ("wheel_trueforce", 30),
            ("wheel_sensitivity", 50),
            ("gain", 39321),
        ] {
            fs::write(pro.join(attribute), format!("{value}\n")).unwrap();
        }
        let (devices, settings) = discover(sysfs);
        let at = |port: &str| &devices.iter().find(|d| d.id.ends_with(port)).unwrap().id;
        let gain = settings[at("/1-1")].tuning.force_feedback.unwrap();
        assert_eq!((gain.value, gain.maximum), (32768, u16::MAX));
        assert_eq!(settings[at("/1-2")].tuning, TuningSettings::default());
        assert!(settings[at("/1-1")].tuning.damping.is_none());
        let gain_change = Adjustment::Tuning(TuningChange {
            kind: TuningKind::ForceFeedback,
            connection: gain.connection.unwrap(),
            expected_slot: None,
            expected_value: gain.value,
            value: 49151,
        });
        apply(
            sysfs,
            at("/1-1"),
            gain_change.clone(),
            Instant::now() + Duration::from_secs(2),
        )
        .unwrap();
        assert_eq!(fs::read_to_string(g29.join("gain")).unwrap(), "49151\n");
        assert!(
            apply(
                sysfs,
                at("/1-1"),
                gain_change,
                Instant::now() + Duration::from_secs(2)
            )
            .is_err()
        );

        let pro_id = at("/1-3");
        for (kind, initial, requested, attribute) in [
            (TuningKind::ForceFeedback, 60, 75, "wheel_strength"),
            (TuningKind::Damping, 20, 35, "wheel_damping"),
            (TuningKind::TrueForce, 30, 45, "wheel_trueforce"),
        ] {
            let control = settings[pro_id].tuning.get(kind).unwrap();
            assert_eq!((control.value, control.maximum), (initial, 100));
            let change = TuningChange {
                kind,
                connection: control.connection.unwrap(),
                expected_slot: None,
                expected_value: initial,
                value: requested,
            };
            assert!(
                apply(
                    sysfs,
                    pro_id,
                    Adjustment::Tuning(TuningChange {
                        value: 101,
                        ..change
                    }),
                    Instant::now() + Duration::from_secs(2)
                )
                .is_err()
            );
            let after = apply(
                sysfs,
                pro_id,
                Adjustment::Tuning(change),
                Instant::now() + Duration::from_secs(2),
            )
            .unwrap();
            assert_eq!(after.tuning.get(kind).unwrap().value, requested);
            assert_eq!(
                fs::read_to_string(pro.join(attribute)).unwrap(),
                format!("{requested}\n")
            );
        }
        // The driver publishes a cached value even for unsupported compat
        // response-curve writes. Only the native RS50 may expose sensitivity.
        assert!(settings[pro_id].tuning.sensitivity.is_none());
        assert!(settings[at("/1-5")].tuning.sensitivity.is_none());
        let sensitivity = settings[at("/1-4")].tuning.sensitivity.unwrap();
        let after = apply(
            sysfs,
            at("/1-4"),
            Adjustment::Tuning(TuningChange {
                kind: TuningKind::Sensitivity,
                connection: sensitivity.connection.unwrap(),
                expected_slot: None,
                expected_value: 50,
                value: 65,
            }),
            Instant::now() + Duration::from_secs(2),
        )
        .unwrap();
        assert_eq!(after.tuning.sensitivity.unwrap().value, 65);
        assert_eq!(
            fs::read_to_string(rs50.join("wheel_sensitivity")).unwrap(),
            "65\n"
        );
        assert_eq!(
            fs::read_to_string(pro.join("wheel_sensitivity")).unwrap(),
            "50\n"
        );
        assert_eq!(
            fs::read_to_string(compat.join("wheel_sensitivity")).unwrap(),
            "50\n"
        );
        // Prefer the percentage strength attribute over its raw gain alias.
        assert_eq!(fs::read_to_string(pro.join("gain")).unwrap(), "39321\n");
        fs::remove_file(pro.join("wheel_strength")).unwrap();
        assert_eq!(
            discover(sysfs).1[pro_id]
                .tuning
                .force_feedback
                .unwrap()
                .maximum,
            u16::MAX
        );
    }

    #[test]
    fn native_onboard_range_and_tuning_require_the_observed_slot() {
        let root = tempfile::tempdir().unwrap();
        let sysfs = root.path();
        let native = interface(sysfs, "hidraw1", "1-1", "C276", "logitech-dd");
        let compatibility = interface(sysfs, "hidraw2", "1-2", "C272", "logitech-dd");
        for path in [&native, &compatibility] {
            fs::write(
                path.parent().unwrap().join("product"),
                "RS50 Base for PlayStation/PC",
            )
            .unwrap();
            for (file, value) in [
                ("wheel_range", "540"),
                ("wheel_mode", "onboard"),
                ("wheel_profile", "3"),
                ("wheel_strength", "60"),
                ("wheel_damping", "20"),
                ("wheel_trueforce", "30"),
                ("wheel_ffb_filter", "7"),
                ("wheel_ffb_filter_auto", "0"),
                ("wheel_sensitivity", "50"),
            ] {
                fs::write(path.join(file), format!("{value}\n")).unwrap();
            }
        }
        let (devices, settings) = discover(sysfs);
        let id = &devices
            .iter()
            .find(|device| device.id.ends_with("/1-1"))
            .unwrap()
            .id;
        let compat_id = &devices
            .iter()
            .find(|device| device.id.ends_with("/1-2"))
            .unwrap()
            .id;
        let observed = settings[id];
        let range = observed.range_control.unwrap();
        assert_eq!(range.profile_slot, Some(3));
        assert!(settings[compat_id].range_control.is_none());
        let (_, connections) = super::super::discover_with_connections(sysfs);
        assert!(plan_saved_range(sysfs, &devices, &connections, id, 720, None).is_err());
        let change = RangeChange {
            connection: range.connection,
            expected_slot: Some(3),
            expected_degrees: 540,
            degrees: 720,
        };
        let deadline = || Instant::now() + Duration::from_secs(2);
        assert!(
            apply(
                sysfs,
                id,
                Adjustment::Range(RangeChange {
                    expected_slot: None,
                    ..change
                }),
                deadline()
            )
            .is_err()
        );
        fs::write(native.join("wheel_profile"), "4\n").unwrap();
        assert!(apply(sysfs, id, Adjustment::Range(change), deadline()).is_err());
        assert_eq!(
            fs::read_to_string(native.join("wheel_range")).unwrap(),
            "540\n"
        );
        fs::write(native.join("wheel_profile"), "3\n").unwrap();
        let after = apply(sysfs, id, Adjustment::Range(change), deadline()).unwrap();
        assert_eq!(after.range_degrees, 720);
        assert_eq!(after.range_control.unwrap().profile_slot, Some(3));
        let mut current = after;
        for (kind, value, file) in [
            (TuningKind::ForceFeedback, 75, "wheel_strength"),
            (TuningKind::Damping, 35, "wheel_damping"),
            (TuningKind::TrueForce, 45, "wheel_trueforce"),
        ] {
            let control = current.tuning.get(kind).unwrap();
            assert_eq!(control.profile_slot, Some(3));
            if let Some(compat) = settings[compat_id].tuning.get(kind) {
                assert!(compat.connection.is_none());
            }
            let change = TuningChange {
                kind,
                connection: control.connection.unwrap(),
                expected_slot: Some(3),
                expected_value: control.value,
                value,
            };
            assert!(
                apply(
                    sysfs,
                    id,
                    Adjustment::Tuning(TuningChange {
                        expected_slot: None,
                        ..change
                    }),
                    deadline()
                )
                .is_err()
            );
            current = apply(sysfs, id, Adjustment::Tuning(change), deadline()).unwrap();
            assert_eq!(current.tuning.get(kind).unwrap().value, value);
            assert_eq!(
                fs::read_to_string(native.join(file)).unwrap(),
                format!("{value}\n")
            );
        }
        for kind in [TuningKind::FilterLevel, TuningKind::FilterAutomatic] {
            let control = current.tuning.get(kind).unwrap();
            assert_eq!(control.profile_slot, Some(3));
            assert!(control.connection.is_none());
        }
        assert!(current.tuning.sensitivity.unwrap().connection.is_none());
        let pair = current.tuning.onboard_filter.unwrap();
        assert_eq!((pair.slot, pair.level, pair.automatic), (3, 7, false));
        assert!(settings[compat_id].tuning.onboard_filter.is_none());
        let filter_change = FilterPairChange {
            expected: pair,
            level: 11,
            automatic: true,
        };
        let adjust_pair = |change| apply(sysfs, id, Adjustment::FilterPair(change), deadline());
        assert!(
            adjust_pair(FilterPairChange {
                level: 16,
                ..filter_change
            })
            .is_err()
        );
        fs::write(native.join("wheel_profile"), "4\n").unwrap();
        assert!(adjust_pair(filter_change).is_err());
        fs::write(native.join("wheel_profile"), "3\n").unwrap();
        fs::write(native.join("wheel_ffb_filter_auto"), "1\n").unwrap();
        assert!(adjust_pair(filter_change).is_err());
        fs::write(native.join("wheel_ffb_filter_auto"), "0\n").unwrap();
        assert!(
            adjust_pair(FilterPairChange {
                expected: FilterPair {
                    auto_connection: [0; 6],
                    ..pair
                },
                ..filter_change
            })
            .is_err()
        );
        assert_eq!(
            fs::read_to_string(native.join("wheel_ffb_filter")).unwrap(),
            "7\n"
        );
        assert_eq!(
            fs::read_to_string(native.join("wheel_ffb_filter_auto")).unwrap(),
            "0\n"
        );
        let updated = adjust_pair(filter_change).unwrap();
        assert!(filter_change.matches_after(updated));
        assert_eq!(
            fs::read_to_string(native.join("wheel_ffb_filter")).unwrap(),
            "11\n"
        );
        assert_eq!(
            fs::read_to_string(native.join("wheel_ffb_filter_auto")).unwrap(),
            "1\n"
        );
        assert!(!filter_change.matches_before(updated));
        assert!(adjust_pair(filter_change).is_err());
        // Both independently exposed controls must remain read-only onboard.
        assert!(updated.tuning.filter_level.unwrap().connection.is_none());
        assert!(
            updated
                .tuning
                .filter_automatic
                .unwrap()
                .connection
                .is_none()
        );
        assert_eq!(
            fs::read_to_string(compatibility.join("wheel_ffb_filter")).unwrap(),
            "7\n"
        );
        fs::write(native.join("wheel_profile"), "0\n").unwrap();
        // A contradictory slot/mode pair is never an editable desktop state.
        assert!(discover(sysfs).1[id].range_control.is_none());
        fs::write(native.join("wheel_mode"), "desktop\n").unwrap();
        let desktop = discover(sysfs).1[id];
        assert_eq!(desktop.range_control.unwrap().profile_slot, None);
        assert!(desktop.tuning.onboard_filter.is_none());
        assert!(desktop.tuning.sensitivity.unwrap().connection.is_some());
        assert!(plan_saved_range(sysfs, &devices, &connections, id, 540, None).is_ok());
    }

    #[test]
    fn wheel_lighting_distinguishes_rs50_effects_and_direct_drive_brightness() {
        let root = tempfile::tempdir().unwrap();
        let sysfs = root.path();
        let native = interface(sysfs, "hidraw1", "1-1", "C276", "logitech-dd");
        let compat = interface(sysfs, "hidraw2", "1-2", "C272", "logitech-dd");
        let pro = interface(sysfs, "hidraw3", "1-3", "C268", "logitech-dd");
        let compat_pc = interface(sysfs, "hidraw4", "1-4", "C268", "logitech-dd");
        let older = interface(sysfs, "hidraw5", "1-5", "C24F", "logitech");
        for path in [&native, &compat, &compat_pc, &pro] {
            fs::write(
                path.parent().unwrap().join("product"),
                if path == &pro {
                    "Logitech PRO Racing Wheel"
                } else {
                    "RS50 Base for PlayStation/PC"
                },
            )
            .unwrap();
            for (file, value) in [
                ("wheel_range", "540"),
                ("wheel_mode", "desktop"),
                ("wheel_profile", "0"),
                ("wheel_led_brightness", "70"),
                (LED_EFFECT_ATTRIBUTE, "3"),
                (LED_SLOT_ATTRIBUTE, "2"),
            ] {
                fs::write(path.join(file), format!("{value}\n")).unwrap();
            }
        }
        fs::write(older.join("range"), "540\n").unwrap();
        fs::write(older.join("wheel_led_brightness"), "70\n").unwrap();
        fs::write(older.join(LED_EFFECT_ATTRIBUTE), "3\n").unwrap();
        let (devices, settings) = discover(sysfs);
        let id = |port: &str| {
            &devices
                .iter()
                .find(|device| device.id.ends_with(port))
                .unwrap()
                .id
        };
        let native_id = id("/1-1");
        let compat_id = id("/1-2");
        let pro_id = id("/1-3");
        let compat_pc_id = id("/1-4");
        let older_id = id("/1-5");
        for device_id in [native_id, compat_id, compat_pc_id, pro_id] {
            let brightness = settings[device_id].tuning.led_brightness.unwrap();
            assert_eq!(brightness.value, 70);
            assert!(brightness.connection.is_some());
        }
        for device_id in [native_id, compat_id, compat_pc_id] {
            let effect = settings[device_id].lighting_effect.unwrap();
            assert_eq!(effect.effect, 3);
            assert_eq!(effect.active_slot, Some(2));
            assert!(effect.effect_connection.is_some() && effect.slot_connection.is_some());
        }
        assert!(settings[pro_id].lighting_effect.is_none());
        assert!(settings[older_id].lighting_effect.is_none());
        assert!(settings[older_id].tuning.led_brightness.is_none());
        let deadline = || Instant::now() + Duration::from_secs(2);
        let brightness = settings[native_id].tuning.led_brightness.unwrap();
        let change = TuningChange {
            kind: TuningKind::LedBrightness,
            connection: brightness.connection.unwrap(),
            expected_slot: None,
            expected_value: 70,
            value: 45,
        };
        assert!(
            apply(
                sysfs,
                native_id,
                Adjustment::Tuning(TuningChange {
                    value: 101,
                    ..change
                }),
                deadline()
            )
            .is_err()
        );
        let updated = apply(sysfs, native_id, Adjustment::Tuning(change), deadline()).unwrap();
        assert_eq!(updated.tuning.led_brightness.unwrap().value, 45);
        assert_eq!(
            fs::read_to_string(native.join(LED_EFFECT_ATTRIBUTE)).unwrap(),
            "3\n"
        );
        assert_eq!(
            fs::read_to_string(compat.join("wheel_led_brightness")).unwrap(),
            "70\n"
        );
        let effect_change = LightingEffectChange {
            expected: updated.lighting_effect.unwrap(),
            effect: 4,
        };
        let updated = apply(
            sysfs,
            native_id,
            Adjustment::LightingEffect(effect_change),
            deadline(),
        )
        .unwrap();
        assert_eq!(updated.lighting_effect.unwrap().effect, 4);
        assert_eq!(updated.tuning.led_brightness.unwrap().value, 45);
        assert_eq!(
            fs::read_to_string(native.join(LED_SLOT_ATTRIBUTE)).unwrap(),
            "2\n"
        );
        fs::write(native.join("wheel_profile"), "3\n").unwrap();
        fs::write(native.join("wheel_mode"), "onboard\n").unwrap();
        fs::write(compat.join("wheel_profile"), "3\n").unwrap();
        fs::write(compat.join("wheel_mode"), "onboard\n").unwrap();
        let onboard = discover(sysfs).1;
        let brightness = onboard[native_id].tuning.led_brightness.unwrap();
        assert_eq!(brightness.profile_slot, Some(3));
        assert!(
            onboard[compat_id]
                .tuning
                .led_brightness
                .unwrap()
                .connection
                .is_none()
        );
        assert!(
            onboard[compat_id]
                .lighting_effect
                .unwrap()
                .effect_connection
                .is_none()
        );
        let effect = onboard[native_id].lighting_effect.unwrap();
        assert_eq!(effect.profile_slot, Some(3));
        assert!(effect.effect_connection.is_some());
        assert!(effect.slot_connection.is_none());
        assert!(
            apply(
                sysfs,
                native_id,
                Adjustment::LightingEffect(LightingEffectChange {
                    expected: effect,
                    effect: 6
                }),
                deadline()
            )
            .is_err()
        );
        let change = TuningChange {
            connection: brightness.connection.unwrap(),
            expected_slot: Some(3),
            expected_value: 45,
            value: 25,
            ..change
        };
        fs::write(native.join("wheel_profile"), "4\n").unwrap();
        assert!(apply(sysfs, native_id, Adjustment::Tuning(change), deadline()).is_err());
        assert!(
            apply(
                sysfs,
                native_id,
                Adjustment::LightingEffect(LightingEffectChange {
                    expected: effect,
                    effect: 1
                }),
                deadline()
            )
            .is_err()
        );
        fs::write(native.join("wheel_profile"), "3\n").unwrap();
        let updated = apply(sysfs, native_id, Adjustment::Tuning(change), deadline()).unwrap();
        assert_eq!(updated.tuning.led_brightness.unwrap().value, 25);
        let changed_effect = apply(
            sysfs,
            native_id,
            Adjustment::LightingEffect(LightingEffectChange {
                expected: updated.lighting_effect.unwrap(),
                effect: 1,
            }),
            deadline(),
        )
        .unwrap();
        assert_eq!(changed_effect.lighting_effect.unwrap().effect, 1);
        assert_eq!(
            changed_effect.lighting_effect.unwrap().profile_slot,
            Some(3)
        );
    }

    #[test]
    fn lighting_custom_effect_selects_the_exact_driver_slot_and_checks_readback() {
        let root = tempfile::tempdir().unwrap();
        let sysfs = root.path();
        let wheel = interface(sysfs, "hidraw1", "1-1", "C276", "logitech-dd");
        fs::write(
            wheel.parent().unwrap().join("product"),
            "RS50 Base for PlayStation/PC",
        )
        .unwrap();
        for (file, value) in [
            ("wheel_range", "540"),
            ("wheel_mode", "desktop"),
            ("wheel_profile", "0"),
            (LED_EFFECT_ATTRIBUTE, "5"),
            (LED_SLOT_ATTRIBUTE, "2"),
        ] {
            fs::write(wheel.join(file), format!("{value}\n")).unwrap();
        }
        let (devices, connections) = super::super::discover_with_connections(sysfs);
        let (selected, before) = observations(sysfs, &devices[0], &connections)
            .next()
            .unwrap();
        let expected = before.lighting_effect.unwrap();
        // The driver's effect 5 denotes the selected custom slot, not always Custom 1.
        assert_eq!(expected.effect, 7);
        let change = LightingEffectChange {
            expected,
            effect: 5,
        };
        let deadline = || Instant::now() + Duration::from_secs(2);
        let updated = apply_lighting_effect(
            &selected,
            before,
            change,
            deadline(),
            || {},
            |file, bytes| {
                assert_eq!(selected.connection(file), expected.slot_connection);
                assert_eq!(bytes, b"0\n");
                file.write(bytes)
            },
        )
        .unwrap();
        assert_eq!(updated.lighting_effect.unwrap().effect, 5);
        assert_eq!(updated.lighting_effect.unwrap().active_slot, Some(0));
        let change = LightingEffectChange {
            expected: updated.lighting_effect.unwrap(),
            effect: 9,
        };
        let result = apply_lighting_effect(
            &selected,
            updated,
            change,
            deadline(),
            || {},
            |file, bytes| {
                assert_eq!(selected.connection(file), change.expected.effect_connection);
                assert_eq!(bytes, b"9\n");
                let written = file.write(bytes)?;
                // The direct effect setter updates the active slot from the
                // effect number. No user-space RGB write is required.
                fs::write(wheel.join(LED_SLOT_ATTRIBUTE), "4\n")?;
                Ok(written)
            },
        )
        .unwrap();
        assert!(change.matches_after(result));
        let no_confirmation = LightingEffectChange {
            expected: result.lighting_effect.unwrap(),
            effect: 2,
        };
        let result = apply_lighting_effect(
            &selected,
            result,
            no_confirmation,
            deadline(),
            || {},
            |_, bytes| Ok(bytes.len()),
        );
        assert!(
            result
                .unwrap_err()
                .to_string()
                .contains("may have changed. Refresh wheel")
        );
        let stale = discover(sysfs).1[&devices[0].id].lighting_effect.unwrap();
        fs::rename(wheel.join(LED_SLOT_ATTRIBUTE), wheel.join("old-led-slot")).unwrap();
        fs::write(wheel.join(LED_SLOT_ATTRIBUTE), "4\n").unwrap();
        assert!(
            apply(
                sysfs,
                &devices[0].id,
                Adjustment::LightingEffect(LightingEffectChange {
                    expected: stale,
                    effect: 6
                }),
                deadline()
            )
            .is_err()
        );
        assert_eq!(
            fs::read_to_string(wheel.join(LED_SLOT_ATTRIBUTE)).unwrap(),
            "4\n"
        );
        let other = interface(sysfs, "hidraw2", "1-1", "C276", "logitech-dd");
        for (file, value) in [
            ("wheel_range", "540"),
            ("wheel_mode", "desktop"),
            ("wheel_profile", "0"),
            (LED_EFFECT_ATTRIBUTE, "9"),
            (LED_SLOT_ATTRIBUTE, "4"),
        ] {
            fs::write(other.join(file), format!("{value}\n")).unwrap();
        }
        let ambiguous = discover(sysfs).1[&devices[0].id].lighting_effect.unwrap();
        assert!(ambiguous.effect_connection.is_none() && ambiguous.slot_connection.is_none());
    }

    #[test]
    fn direct_drive_combined_pedals_require_a_live_desktop_baseline_and_exact_attribute() {
        let root = tempfile::tempdir().unwrap();
        let sysfs = root.path();
        let native = interface(sysfs, "hidraw1", "1-1", "C276", "logitech-dd");
        let other = interface(sysfs, "hidraw2", "1-2", "C272", "logitech-dd");
        let old = interface(sysfs, "hidraw3", "1-3", "C24F", "logitech");
        fs::write(
            native.parent().unwrap().join("product"),
            "RS50 Base for PlayStation/PC",
        )
        .unwrap();
        fs::write(
            other.parent().unwrap().join("product"),
            "Logitech PRO Racing Wheel",
        )
        .unwrap();
        for path in [&native, &other] {
            fs::write(path.join("wheel_range"), "540\n").unwrap();
            fs::write(path.join("wheel_mode"), "desktop\n").unwrap();
            fs::write(path.join("wheel_profile"), "0\n").unwrap();
            fs::write(path.join(COMBINED_PEDAL_ATTRIBUTE), "0\n").unwrap();
        }
        fs::write(old.join("range"), "540\n").unwrap();
        fs::write(old.join(COMBINED_PEDAL_ATTRIBUTE), "0\n").unwrap();
        let (devices, settings) = discover(sysfs);
        let id = &devices
            .iter()
            .find(|device| device.id.ends_with("/1-1"))
            .unwrap()
            .id;
        let other_id = &devices
            .iter()
            .find(|device| device.id.ends_with("/1-2"))
            .unwrap()
            .id;
        let old_id = &devices
            .iter()
            .find(|device| device.id.ends_with("/1-3"))
            .unwrap()
            .id;
        let proof = settings[id].combined_pedal_access.unwrap();
        assert!(settings[old_id].combined_pedal_access.is_none());
        assert!(settings[id].pedal_mode.is_none());
        let deadline = || Instant::now() + Duration::from_secs(2);
        let change = PedalChange {
            connection: proof,
            expected_mode: PedalMode::Separate,
            mode: PedalMode::AcceleratorBrake,
        };
        let path = native.join(COMBINED_PEDAL_ATTRIBUTE);
        assert!(combined_pedals(sysfs, other_id, proof, Some(change), deadline()).is_err());
        assert!(combined_pedals(sysfs, id, proof, Some(change), Instant::now()).is_err());
        for invalid in ["2\n", "bad\n", "-1\n"] {
            fs::write(&path, invalid).unwrap();
            assert_eq!(discover(sysfs).1[id].combined_pedal_access, Some(proof));
            assert!(combined_pedals(sysfs, id, proof, None, deadline()).is_err());
        }
        fs::write(&path, "0\n").unwrap();
        let before = combined_pedals(sysfs, id, proof, None, deadline()).unwrap();
        assert_eq!(before.mode, PedalMode::Separate);
        assert!(before.writable);
        assert!(
            combined_pedals(
                sysfs,
                id,
                proof,
                Some(PedalChange {
                    mode: PedalMode::AcceleratorClutch,
                    ..change
                }),
                deadline()
            )
            .is_err()
        );
        fs::write(native.join("wheel_profile"), "3\n").unwrap();
        fs::write(native.join("wheel_mode"), "onboard\n").unwrap();
        assert!(discover(sysfs).1[id].combined_pedal_access.is_none());
        assert!(combined_pedals(sysfs, id, proof, Some(change), deadline()).is_err());
        fs::write(native.join("wheel_profile"), "0\n").unwrap();
        fs::write(native.join("wheel_mode"), "desktop\n").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "0\n");
        let mut worker = AdjustmentWorker::default();
        let after = worker
            .combined_pedals(
                sysfs.to_owned(),
                id.clone(),
                proof,
                Some(change),
                Some(deadline()),
            )
            .unwrap();
        assert_eq!(after.mode, PedalMode::AcceleratorBrake);
        assert_eq!(fs::read_to_string(&path).unwrap(), "1\n");
        assert_eq!(
            fs::read_to_string(other.join(COMBINED_PEDAL_ATTRIBUTE)).unwrap(),
            "0\n"
        );
        assert!(combined_pedals(sysfs, id, proof, Some(change), deadline()).is_err());
        fs::rename(&path, native.join("former-pedals")).unwrap();
        fs::write(&path, "1\n").unwrap();
        let reverse = PedalChange {
            connection: proof,
            expected_mode: PedalMode::AcceleratorBrake,
            mode: PedalMode::Separate,
        };
        assert!(combined_pedals(sysfs, id, proof, Some(reverse), deadline()).is_err());
        let new_proof = discover(sysfs).1[id].combined_pedal_access.unwrap();
        let duplicate = interface(sysfs, "hidraw4", "1-1", "C276", "logitech-dd");
        fs::write(duplicate.join("wheel_range"), "540\n").unwrap();
        fs::write(duplicate.join("wheel_mode"), "desktop\n").unwrap();
        fs::write(duplicate.join(COMBINED_PEDAL_ATTRIBUTE), "1\n").unwrap();
        assert!(discover(sysfs).1[id].combined_pedal_access.is_none());
        assert!(
            combined_pedals(
                sysfs,
                id,
                new_proof,
                Some(PedalChange {
                    connection: new_proof,
                    ..reverse
                }),
                deadline()
            )
            .is_err()
        );
        assert_eq!(fs::read_to_string(&path).unwrap(), "1\n");
    }

    #[test]
    fn combined_pedal_write_requires_matching_live_readback() {
        let root = tempfile::tempdir().unwrap();
        let sysfs = root.path();
        let wheel = interface(sysfs, "hidraw1", "1-1", "C276", "logitech-dd");
        fs::write(
            wheel.parent().unwrap().join("product"),
            "RS50 Base for PlayStation/PC",
        )
        .unwrap();
        fs::write(wheel.join("wheel_range"), "540\n").unwrap();
        fs::write(wheel.join("wheel_mode"), "desktop\n").unwrap();
        fs::write(wheel.join("wheel_profile"), "0\n").unwrap();
        let path = wheel.join(COMBINED_PEDAL_ATTRIBUTE);
        fs::write(&path, "0\n").unwrap();
        let (devices, settings) = discover(sysfs);
        let id = &devices[0].id;
        let connection = settings[id].combined_pedal_access.unwrap();
        let change = PedalChange {
            connection,
            expected_mode: PedalMode::Separate,
            mode: PedalMode::AcceleratorBrake,
        };
        let deadline = || Instant::now() + Duration::from_secs(2);
        let ignored = combined_pedals_with_write(
            sysfs,
            id,
            connection,
            Some(change),
            deadline(),
            |_, bytes| {
                assert_eq!(bytes, b"1\n");
                // A driver can accept a command without returning the desired mode.
                Ok(bytes.len())
            },
        );
        assert!(
            ignored
                .unwrap_err()
                .to_string()
                .contains("may have changed. Refresh pedal mode")
        );
        assert_eq!(fs::read_to_string(&path).unwrap(), "0\n");
        let short =
            combined_pedals_with_write(sysfs, id, connection, Some(change), deadline(), |_, _| {
                Ok(1)
            });
        assert!(
            short
                .unwrap_err()
                .to_string()
                .contains("may have changed. Refresh pedal mode")
        );
        let changed_mode = combined_pedals_with_write(
            sysfs,
            id,
            connection,
            Some(change),
            deadline(),
            |file, bytes| {
                let written = file.write(bytes)?;
                fs::write(wheel.join("wheel_profile"), "3\n")?;
                fs::write(wheel.join("wheel_mode"), "onboard\n")?;
                Ok(written)
            },
        );
        assert!(
            changed_mode
                .unwrap_err()
                .to_string()
                .contains("may have changed. Refresh pedal mode")
        );
        assert_eq!(fs::read_to_string(&path).unwrap(), "1\n");
    }

    #[test]
    fn calibration_targets_a_single_writable_direct_drive_interface() {
        let root = tempfile::tempdir().unwrap();
        let sysfs = root.path();
        let wheel = interface(sysfs, "hidraw1", "1-1", "C276", "logitech-dd");
        let other = interface(sysfs, "hidraw2", "1-2", "C272", "logitech-dd");
        let old = interface(sysfs, "hidraw3", "1-3", "C24F", "logitech");
        fs::write(
            wheel.parent().unwrap().join("product"),
            "RS50 Base for PlayStation/PC",
        )
        .unwrap();
        fs::write(
            other.parent().unwrap().join("product"),
            "Logitech PRO Racing Wheel",
        )
        .unwrap();
        for path in [&wheel, &other] {
            fs::write(path.join("wheel_range"), "540\n").unwrap();
            fs::write(path.join("wheel_mode"), "desktop\n").unwrap();
            fs::write(path.join(CALIBRATION_ATTRIBUTE), "0\n").unwrap();
        }
        fs::write(old.join("range"), "540\n").unwrap();
        fs::write(old.join(CALIBRATION_ATTRIBUTE), "0\n").unwrap();
        let (devices, settings) = discover(sysfs);
        let id = &devices
            .iter()
            .find(|device| device.id.ends_with("/1-1"))
            .unwrap()
            .id;
        let other_id = &devices
            .iter()
            .find(|device| device.id.ends_with("/1-2"))
            .unwrap()
            .id;
        let old_id = &devices
            .iter()
            .find(|device| device.id.ends_with("/1-3"))
            .unwrap()
            .id;
        let connection = settings[id].calibration.unwrap();
        assert!(settings[other_id].calibration.is_some());
        assert!(settings[old_id].calibration.is_none());
        let deadline = || Instant::now() + Duration::from_secs(2);
        assert!(calibrate_here(sysfs, other_id, connection, deadline()).is_err());
        assert!(calibrate_here(sysfs, id, connection, Instant::now()).is_err());
        let path = wheel.join(CALIBRATION_ATTRIBUTE);
        assert_eq!(fs::read_to_string(&path).unwrap(), "0\n");
        let mut worker = AdjustmentWorker::default();
        worker
            .calibrate(sysfs.to_owned(), id.clone(), connection, Some(deadline()))
            .unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "1\n");
        assert_eq!(
            fs::read_to_string(other.join(CALIBRATION_ATTRIBUTE)).unwrap(),
            "0\n"
        );
        fs::rename(&path, wheel.join("old-calibration")).unwrap();
        fs::write(&path, "0\n").unwrap();
        assert!(calibrate_here(sysfs, id, connection, deadline()).is_err());
        let fresh = discover(sysfs).1[id].calibration.unwrap();
        assert_ne!(fresh, connection);
        let duplicate = interface(sysfs, "hidraw4", "1-1", "C276", "logitech-dd");
        fs::write(duplicate.join("wheel_range"), "540\n").unwrap();
        fs::write(duplicate.join("wheel_mode"), "desktop\n").unwrap();
        fs::write(duplicate.join(CALIBRATION_ATTRIBUTE), "0\n").unwrap();
        assert!(discover(sysfs).1[id].calibration.is_none());
        assert!(calibrate_here(sysfs, id, fresh, deadline()).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "0\n");
        assert_eq!(
            fs::read_to_string(duplicate.join(CALIBRATION_ATTRIBUTE)).unwrap(),
            "0\n"
        );
    }

    #[test]
    fn filter_pair_writes_in_order_and_reports_partial_updates() {
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        enum Outcome {
            Success,
            AutoCacheMismatch,
            SlotChanged,
            LevelFailed,
            LevelCacheMismatch,
        }
        for outcome in [
            Outcome::Success,
            Outcome::AutoCacheMismatch,
            Outcome::SlotChanged,
            Outcome::LevelFailed,
            Outcome::LevelCacheMismatch,
        ] {
            let root = tempfile::tempdir().unwrap();
            let sysfs = root.path();
            let wheel = interface(sysfs, "hidraw1", "1-1", "C276", "logitech-dd");
            fs::write(
                wheel.parent().unwrap().join("product"),
                "RS50 Base for PlayStation/PC",
            )
            .unwrap();
            for (file, value) in [
                ("wheel_range", "540"),
                ("wheel_mode", "onboard"),
                ("wheel_profile", "3"),
                ("wheel_ffb_filter", "7"),
                ("wheel_ffb_filter_auto", "0"),
            ] {
                fs::write(wheel.join(file), format!("{value}\n")).unwrap();
            }
            let profile = wheel.join(PROFILE_ATTRIBUTE);
            let automatic = wheel.join("wheel_ffb_filter_auto");
            let level = wheel.join("wheel_ffb_filter");
            let old_time = std::time::UNIX_EPOCH + Duration::from_secs(1);
            File::open(&profile)
                .unwrap()
                .set_times(fs::FileTimes::new().set_modified(old_time))
                .unwrap();
            let (devices, connections) = super::super::discover_with_connections(sysfs);
            let (selected, before) = observations(sysfs, &devices[0], &connections)
                .next()
                .unwrap();
            let expected = before.tuning.onboard_filter.unwrap();
            let change = FilterPairChange {
                expected,
                level: 11,
                automatic: true,
            };
            let mut calls = Vec::new();
            let result = apply_filter_pair(
                &selected,
                before,
                change,
                Instant::now() + Duration::from_secs(2),
                || {},
                |file, bytes| {
                    // The slot must have been explicitly selected before either setter,
                    // including when the cached slot was already the expected slot.
                    assert!(fs::metadata(&profile).unwrap().modified().unwrap() > old_time);
                    assert_eq!(fs::read_to_string(&profile).unwrap(), "3\n");
                    calls.push(bytes.to_vec());
                    if calls.len() == 1 {
                        assert_eq!(selected.connection(file), Some(expected.auto_connection));
                        assert_eq!(bytes, b"1\n");
                        let written = file.write(bytes)?;
                        if outcome == Outcome::AutoCacheMismatch {
                            fs::write(&automatic, "0\n").unwrap();
                        } else if outcome == Outcome::SlotChanged {
                            fs::write(&profile, "4\n").unwrap();
                        }
                        Ok(written)
                    } else {
                        assert_eq!(selected.connection(file), Some(expected.level_connection));
                        assert_eq!(bytes, b"11\n");
                        assert_eq!(fs::read_to_string(&automatic).unwrap(), "1\n");
                        if outcome == Outcome::LevelFailed {
                            return Err(io::Error::other("generated level write failure"));
                        }
                        let written = file.write(bytes)?;
                        if outcome == Outcome::LevelCacheMismatch {
                            fs::write(&level, "9\n").unwrap();
                        }
                        Ok(written)
                    }
                },
            );
            if outcome == Outcome::Success {
                assert!(change.matches_after(result.unwrap()));
                assert_eq!(fs::read_to_string(&level).unwrap(), "11\n");
            } else {
                assert!(
                    result
                        .unwrap_err()
                        .to_string()
                        .contains("may be partial. Refresh wheel"),
                    "{outcome:?}"
                );
            }
            match outcome {
                Outcome::AutoCacheMismatch | Outcome::SlotChanged => {
                    assert_eq!(calls, [b"1\n".to_vec()]);
                    assert_eq!(fs::read_to_string(&level).unwrap(), "7\n");
                }
                Outcome::LevelFailed => {
                    assert_eq!(calls, [b"1\n".to_vec(), b"11\n".to_vec()]);
                    assert_eq!(fs::read_to_string(&level).unwrap(), "7\n");
                    assert_eq!(fs::read_to_string(&automatic).unwrap(), "1\n");
                }
                Outcome::Success | Outcome::LevelCacheMismatch => {
                    assert_eq!(calls, [b"1\n".to_vec(), b"11\n".to_vec()]);
                }
            }
        }
    }

    #[test]
    fn onboard_filter_does_not_expose_a_writable_pair_across_ambiguous_interfaces() {
        let root = tempfile::tempdir().unwrap();
        let sysfs = root.path();
        let first = interface(sysfs, "hidraw1", "1-1", "C276", "logitech-dd");
        fs::write(
            first.parent().unwrap().join("product"),
            "RS50 Base for PlayStation/PC",
        )
        .unwrap();
        let populate = |path: &Path| {
            for (file, value) in [
                ("wheel_range", "540"),
                ("wheel_mode", "onboard"),
                ("wheel_profile", "3"),
                ("wheel_ffb_filter", "7"),
                ("wheel_ffb_filter_auto", "0"),
            ] {
                fs::write(path.join(file), format!("{value}\n")).unwrap();
            }
        };
        populate(&first);
        let (devices, settings) = discover(sysfs);
        let id = &devices[0].id;
        let expected = settings[id].tuning.onboard_filter.unwrap();
        let other = interface(sysfs, "hidraw2", "1-1", "C276", "logitech-dd");
        populate(&other);
        let ambiguous = discover(sysfs).1[id].tuning;
        assert!(ambiguous.onboard_filter.is_none());
        assert_eq!(ambiguous.filter_level.unwrap().value, 7);
        assert!(ambiguous.filter_level.unwrap().connection.is_none());
        assert!(
            apply(
                sysfs,
                id,
                Adjustment::FilterPair(FilterPairChange {
                    expected,
                    level: 11,
                    automatic: true,
                }),
                Instant::now() + Duration::from_secs(2)
            )
            .is_err()
        );
        for path in [&first, &other] {
            assert_eq!(
                fs::read_to_string(path.join("wheel_ffb_filter")).unwrap(),
                "7\n"
            );
            assert_eq!(
                fs::read_to_string(path.join("wheel_ffb_filter_auto")).unwrap(),
                "0\n"
            );
        }
        fs::write(other.join("wheel_ffb_filter"), "8\n").unwrap();
        let conflict = discover(sysfs).1[id].tuning;
        assert!(conflict.onboard_filter.is_none());
        assert!(conflict.filter_level.is_none());
    }

    #[test]
    fn brake_force_is_bound_to_the_native_rs50_onboard_slot() {
        let root = tempfile::tempdir().unwrap();
        let sysfs = root.path();
        let native = interface(sysfs, "hidraw1", "1-1", "C276", "logitech-dd");
        let compatibility = interface(sysfs, "hidraw2", "1-2", "C272", "logitech-dd");
        for path in [&native, &compatibility] {
            fs::write(
                path.parent().unwrap().join("product"),
                "RS50 Base for PlayStation/PC",
            )
            .unwrap();
            fs::write(path.join("wheel_range"), "540\n").unwrap();
            fs::write(path.join("wheel_mode"), "onboard\n").unwrap();
            fs::write(path.join("wheel_profile"), "3\n").unwrap();
            fs::write(path.join("wheel_brake_force"), "60\n").unwrap();
        }
        let (devices, settings) = discover(sysfs);
        let id = &devices
            .iter()
            .find(|device| device.id.ends_with("/1-1"))
            .unwrap()
            .id;
        let compat_id = &devices
            .iter()
            .find(|device| device.id.ends_with("/1-2"))
            .unwrap()
            .id;
        assert!(settings[compat_id].tuning.brake_force.is_none());
        let control = settings[id].tuning.brake_force.unwrap();
        assert_eq!(control.profile_slot, Some(3));
        let change = TuningChange {
            kind: TuningKind::BrakeForce,
            connection: control.connection.unwrap(),
            expected_slot: Some(3),
            expected_value: 60,
            value: 75,
        };
        let deadline = || Instant::now() + Duration::from_secs(2);
        let apply_now = |change| apply(sysfs, id, Adjustment::Tuning(change), deadline());
        for invalid in [
            TuningChange {
                value: 101,
                ..change
            },
            TuningChange {
                expected_slot: None,
                ..change
            },
            TuningChange {
                expected_slot: Some(4),
                ..change
            },
        ] {
            assert!(apply_now(invalid).is_err());
        }
        let path = native.join("wheel_brake_force");
        // A hardware profile switch is observable even when both slots have the same baseline.
        fs::write(native.join("wheel_profile"), "4\n").unwrap();
        assert!(apply_now(change).is_err());
        fs::write(native.join("wheel_profile"), "3\n").unwrap();
        assert!(
            apply_with_progress(sysfs, id, Adjustment::Tuning(change), deadline(), || {
                fs::write(native.join("wheel_profile"), "4\n").unwrap();
            })
            .is_err()
        );
        assert_eq!(fs::read_to_string(&path).unwrap(), "60\n");
        fs::write(native.join("wheel_profile"), "3\n").unwrap();
        let profile_path = native.join("wheel_profile");
        File::options()
            .write(true)
            .open(&profile_path)
            .unwrap()
            .set_modified(std::time::UNIX_EPOCH)
            .unwrap();
        let after = apply_now(change).unwrap().tuning.brake_force.unwrap();
        assert_ne!(
            fs::metadata(profile_path).unwrap().modified().unwrap(),
            std::time::UNIX_EPOCH
        );
        assert_eq!((after.value, after.profile_slot), (75, Some(3)));
        fs::write(native.join("wheel_profile"), "4\n").unwrap();
        assert!(!Adjustment::Tuning(change).matches_after(discover(sysfs).1[id]));
        fs::write(native.join("wheel_profile"), "0\n").unwrap();
        fs::write(native.join("wheel_mode"), "desktop\n").unwrap();
        let cached = discover(sysfs).1[id].tuning.brake_force.unwrap();
        assert_eq!(cached.profile_slot, None);
        assert!(cached.connection.is_none());
        assert!(
            apply_now(TuningChange {
                expected_value: 75,
                value: 80,
                ..change
            })
            .is_err()
        );
        fs::write(native.join("wheel_profile"), "3\n").unwrap();
        assert!(discover(sysfs).1[id].tuning.brake_force.is_none());
        fs::write(native.join("wheel_mode"), "onboard\n").unwrap();
        fs::rename(&path, native.join("old_brake_force")).unwrap();
        fs::write(&path, "75\n").unwrap();
        assert!(
            apply_now(TuningChange {
                expected_value: 75,
                value: 80,
                ..change
            })
            .is_err()
        );
        assert_eq!(fs::read_to_string(&path).unwrap(), "75\n");
    }

    #[test]
    fn wheel_profile_selection_verifies_mode_and_identity() {
        let root = tempfile::tempdir().unwrap();
        let sysfs = root.path();
        let native = interface(sysfs, "hidraw1", "1-1", "C276", "logitech-dd");
        fs::write(
            native.parent().unwrap().join("product"),
            "RS50 Base for PlayStation/PC",
        )
        .unwrap();
        fs::write(native.join("wheel_range"), "540\n").unwrap();
        fs::write(native.join("wheel_mode"), "desktop\n").unwrap();
        fs::write(native.join("wheel_profile"), "0\n").unwrap();
        fs::write(native.join("wheel_strength"), "60\n").unwrap();
        fs::write(
            native.join("wheel_profile_names"),
            "1: Road\n2: ?\n3: Race\n4: Rally\n5: Drift\n",
        )
        .unwrap();
        let (devices, settings) = discover(sysfs);
        let id = &devices[0].id;
        let profile = settings[id].profile.unwrap();
        assert_eq!(profile.slot, 0);
        assert_eq!(
            profile_names(sysfs, id, None, Instant::now() + Duration::from_secs(2))
                .unwrap()
                .names,
            vec![
                ProfileName {
                    slot: 1,
                    name: "Road".into()
                },
                ProfileName {
                    slot: 3,
                    name: "Race".into()
                },
                ProfileName {
                    slot: 4,
                    name: "Rally".into()
                },
                ProfileName {
                    slot: 5,
                    name: "Drift".into()
                },
            ]
        );
        let select = |expected_slot, slot| {
            Adjustment::Profile(ProfileChange {
                connection: profile.connection.unwrap(),
                expected_slot,
                slot,
            })
        };
        let deadline = || Instant::now() + Duration::from_secs(2);
        assert!(apply(sysfs, id, select(0, 6), deadline()).is_err());
        assert_eq!(
            fs::read_to_string(native.join("wheel_profile")).unwrap(),
            "0\n"
        );
        let after = apply_with_progress(sysfs, id, select(0, 3), deadline(), || {
            fs::write(native.join("wheel_mode"), "onboard\n").unwrap();
        })
        .unwrap();
        assert_eq!(after.profile.unwrap().slot, 3);
        assert!(after.profile.unwrap().connection.is_some());
        assert_eq!(after.range_control.unwrap().profile_slot, Some(3));
        assert_eq!(after.tuning.force_feedback.unwrap().profile_slot, Some(3));
        let after = apply_with_progress(sysfs, id, select(3, 0), deadline(), || {
            fs::write(native.join("wheel_mode"), "desktop\n").unwrap();
        })
        .unwrap();
        assert_eq!(after.profile.unwrap().slot, 0);
        assert!(after.range_control.is_some());
        // A slot value alone cannot confirm a successful mode change.
        assert!(apply(sysfs, id, select(0, 2), deadline()).is_err());
        assert!(discover(sysfs).1[id].profile.is_none());
        fs::write(native.join("wheel_profile"), "0\n").unwrap();
        fs::rename(
            native.join("wheel_profile"),
            native.join("old_wheel_profile"),
        )
        .unwrap();
        fs::write(native.join("wheel_profile"), "0\n").unwrap();
        assert!(apply(sysfs, id, select(0, 3), deadline()).is_err());
        assert_eq!(
            fs::read_to_string(native.join("wheel_profile")).unwrap(),
            "0\n"
        );
    }

    #[test]
    fn profile_rename_targets_the_documented_slot_and_checks_live_name() {
        let root = tempfile::tempdir().unwrap();
        let sysfs = root.path();
        let native = interface(sysfs, "hidraw1", "1-1", "C276", "logitech-dd");
        fs::write(
            native.parent().unwrap().join("product"),
            "RS50 Base for PlayStation/PC",
        )
        .unwrap();
        fs::write(native.join("wheel_range"), "540\n").unwrap();
        fs::write(native.join("wheel_mode"), "onboard\n").unwrap();
        fs::write(native.join("wheel_profile"), "3\n").unwrap();
        let path = native.join("wheel_profile_names");
        fs::write(&path, "1: ROAD\n3: RACE\n").unwrap();
        let id = discover(sysfs).0.remove(0).id;
        let deadline = || Instant::now() + Duration::from_secs(2);
        let before = profile_names(sysfs, &id, None, deadline()).unwrap();
        let control = before.control.unwrap();
        assert_eq!(control.max_bytes, 9);
        assert!(control.uppercase);
        let rename = |slot, expected: &str, name: &str| ProfileNameChange {
            connection: control.connection,
            slot,
            expected_name: expected.into(),
            name: name.into(),
        };
        for change in [
            rename(1, "ROAD", "TOO LONG 10"),
            rename(1, "ROAD", "NO\n"),
            rename(1, "ROAD", "?"),
            rename(1, "ROAD", "ÅBC"),
            rename(1, "STALE", "DUNE"),
            rename(2, "ROAD", "DUNE"),
            rename(0, "ROAD", "DUNE"),
        ] {
            assert!(profile_names(sysfs, &id, Some(change), deadline()).is_err());
        }
        assert_eq!(fs::read_to_string(&path).unwrap(), "1: ROAD\n3: RACE\n");
        let mut worker = AdjustmentWorker::default();
        assert!(matches!(
            worker.profile_names(
                sysfs.into(),
                id.clone(),
                Some(rename(1, "ROAD", "DUNE")),
                Some(Instant::now())
            ),
            Err(Error::Timeout)
        ));
        assert_eq!(fs::read_to_string(&path).unwrap(), "1: ROAD\n3: RACE\n");
        // The generated regular file represents two fixed-size driver lines.
        // Renaming the first line with an equal-length value preserves the other.
        let after = profile_names(sysfs, &id, Some(rename(1, "ROAD", "dune")), deadline()).unwrap();
        assert_eq!(after.names[0].name, "DUNE");
        assert_eq!(after.names[1].name, "RACE");
        assert_eq!(
            fs::read_to_string(native.join("wheel_profile")).unwrap(),
            "3\n"
        );
        assert_eq!(
            fs::read_to_string(native.join("wheel_mode")).unwrap(),
            "onboard\n"
        );
        assert!(profile_names(sysfs, &id, Some(rename(1, "ROAD", "DUST")), deadline()).is_err());
        fs::rename(&path, native.join("old_names")).unwrap();
        fs::write(&path, "1: DUNE\n3: RACE\n").unwrap();
        assert!(profile_names(sysfs, &id, Some(rename(1, "DUNE", "DUST")), deadline()).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "1: DUNE\n3: RACE\n");
    }

    #[test]
    fn rejects_malformed_wheel_profile_name_lists() {
        for text in [
            "1: A\n1: B\n",
            "0: A\n",
            "6: A\n",
            "1 A\n",
            "1: \n",
            "1: Very long profile name\n",
            "1: A\tB\n",
        ] {
            assert!(parse_profile_names(text).is_err(), "accepted {text:?}");
        }
        assert!(parse_profile_names("1: ?\n2: ?\n").unwrap().is_empty());
    }

    #[test]
    fn filter_level_and_automatic_mode_are_independent_and_model_scoped() {
        let root = tempfile::tempdir().unwrap();
        let sysfs = root.path();
        let native = interface(sysfs, "hidraw1", "1-1", "C276", "logitech-dd");
        let compat = interface(sysfs, "hidraw2", "1-2", "C272", "logitech-dd");
        for path in [&native, &compat] {
            fs::write(
                path.parent().unwrap().join("product"),
                "RS50 Base for PlayStation/PC",
            )
            .unwrap();
            fs::write(path.join("wheel_range"), "540\n").unwrap();
            fs::write(path.join("wheel_mode"), "desktop\n").unwrap();
            fs::write(path.join("wheel_ffb_filter"), "7\n").unwrap();
            fs::write(path.join("wheel_ffb_filter_auto"), "0\n").unwrap();
        }
        let (devices, settings) = discover(sysfs);
        let at = |port: &str| &devices.iter().find(|d| d.id.ends_with(port)).unwrap().id;
        let native_id = at("/1-1");
        let compat_id = at("/1-2");
        let mut current = settings[native_id];
        let adjustment = |settings: Settings, kind: TuningKind, value| {
            let control = settings.tuning.get(kind).unwrap();
            Adjustment::Tuning(TuningChange {
                kind,
                connection: control.connection.unwrap(),
                expected_slot: None,
                expected_value: control.value,
                value,
            })
        };
        let apply_now =
            |id, change| apply(sysfs, id, change, Instant::now() + Duration::from_secs(2));
        for invalid in [0, 16] {
            assert!(
                apply_now(
                    native_id,
                    adjustment(current, TuningKind::FilterLevel, invalid)
                )
                .is_err()
            );
        }
        assert!(
            apply_now(
                native_id,
                adjustment(current, TuningKind::FilterAutomatic, 2)
            )
            .is_err()
        );
        assert_eq!(
            fs::read_to_string(native.join("wheel_ffb_filter")).unwrap(),
            "7\n"
        );
        current = apply_now(native_id, adjustment(current, TuningKind::FilterLevel, 11)).unwrap();
        assert_eq!(current.tuning.filter_automatic.unwrap().value, 0);
        current = apply_now(
            native_id,
            adjustment(current, TuningKind::FilterAutomatic, 1),
        )
        .unwrap();
        assert_eq!(current.tuning.filter_level.unwrap().value, 11);
        current = apply_now(native_id, adjustment(current, TuningKind::FilterLevel, 15)).unwrap();
        assert_eq!(current.tuning.filter_automatic.unwrap().value, 1);
        assert_eq!(
            fs::read_to_string(native.join("wheel_ffb_filter_auto")).unwrap(),
            "1\n"
        );
        assert_eq!(
            fs::read_to_string(native.join("wheel_ffb_filter")).unwrap(),
            "15\n"
        );
        let compatible = settings[compat_id];
        assert!(compatible.tuning.filter_automatic.is_none());
        let after = apply_now(
            compat_id,
            adjustment(compatible, TuningKind::FilterLevel, 11),
        )
        .unwrap();
        assert_eq!(after.tuning.filter_level.unwrap().value, 11);
        assert_eq!(
            fs::read_to_string(compat.join("wheel_ffb_filter_auto")).unwrap(),
            "0\n"
        );
        fs::write(native.join("wheel_mode"), "onboard\n").unwrap();
        let onboard = discover(sysfs).1[native_id];
        assert!(onboard.tuning.filter_level.unwrap().connection.is_none());
        assert!(
            onboard
                .tuning
                .filter_automatic
                .unwrap()
                .connection
                .is_none()
        );
        assert!(
            apply_now(
                native_id,
                adjustment(current, TuningKind::FilterAutomatic, 0)
            )
            .is_err()
        );
        fs::write(native.join("wheel_mode"), "desktop\n").unwrap();
        fs::write(native.join("wheel_ffb_filter"), "0\n").unwrap();
        fs::write(native.join("wheel_ffb_filter_auto"), "2\n").unwrap();
        let invalid = discover(sysfs).1[native_id];
        assert!(invalid.tuning.filter_level.is_none() && invalid.tuning.filter_automatic.is_none());
    }

    #[test]
    fn wheel_tuning_refuses_onboard_mode_replaced_attributes_and_ambiguous_interfaces() {
        let root = tempfile::tempdir().unwrap();
        let sysfs = root.path();
        let pro = interface(sysfs, "hidraw1", "1-1", "C272", "logitech-dd");
        fs::write(
            pro.parent().unwrap().join("product"),
            "Logitech PRO Racing Wheel",
        )
        .unwrap();
        fs::write(pro.join("wheel_range"), "540\n").unwrap();
        fs::write(pro.join("wheel_mode"), "desktop\n").unwrap();
        let path = pro.join("wheel_damping");
        fs::write(&path, "20\n").unwrap();
        let (devices, settings) = discover(sysfs);
        let id = &devices[0].id;
        let control = settings[id].tuning.damping.unwrap();
        let change = Adjustment::Tuning(TuningChange {
            kind: TuningKind::Damping,
            connection: control.connection.unwrap(),
            expected_slot: None,
            expected_value: 20,
            value: 35,
        });
        let apply_now = || {
            apply(
                sysfs,
                id,
                change.clone(),
                Instant::now() + Duration::from_secs(2),
            )
        };
        fs::write(pro.join("wheel_mode"), "onboard\n").unwrap();
        assert!(
            discover(sysfs).1[id]
                .tuning
                .damping
                .unwrap()
                .connection
                .is_none()
        );
        assert!(apply_now().is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "20\n");
        fs::write(pro.join("wheel_mode"), "desktop\n").unwrap();
        fs::rename(&path, pro.join("old_damping")).unwrap();
        fs::write(&path, "20\n").unwrap();
        assert!(apply_now().is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "20\n");
        let extra = interface(sysfs, "hidraw2", "1-1", "C272", "logitech-dd");
        fs::write(extra.join("wheel_range"), "540\n").unwrap();
        fs::write(extra.join("wheel_mode"), "desktop\n").unwrap();
        fs::write(extra.join("wheel_damping"), "20\n").unwrap();
        assert!(
            discover(sysfs).1[id]
                .tuning
                .damping
                .unwrap()
                .connection
                .is_none()
        );
        fs::write(extra.join("wheel_damping"), "30\n").unwrap();
        assert!(discover(sysfs).1[id].tuning.damping.is_none());
    }

    #[test]
    fn applies_centering_spring_only_to_the_observed_attribute_and_live_baseline() {
        let root = tempfile::tempdir().unwrap();
        let sysfs = root.path();
        let wheel = interface(sysfs, "hidraw1", "1-1", "C266", "logitech-dd");
        fs::write(wheel.join("range"), "540\n").unwrap();
        let attr = wheel.join(CENTERING_ATTRIBUTE);
        fs::write(&attr, "16384\n").unwrap();
        let (devices, settings) = discover(sysfs);
        let id = &devices[0].id;
        let spring = settings[id].centering_spring.unwrap();
        let change = Adjustment::CenteringSpring(CenteringSpringChange {
            connection: spring.connection.unwrap(),
            expected_strength: spring.strength,
            strength: 32768,
        });
        let apply_now = || {
            apply(
                sysfs,
                id,
                change.clone(),
                Instant::now() + Duration::from_secs(2),
            )
        };

        fs::write(&attr, "20000\n").unwrap();
        assert!(apply_now().is_err());
        assert_eq!(fs::read_to_string(&attr).unwrap(), "20000\n");

        fs::write(&attr, "16384\n").unwrap();
        let after = apply_now().unwrap();
        assert_eq!(after.centering_spring.unwrap().strength, 32768);
        assert_eq!(after.range_degrees, 540);

        // A replacement attribute with the same reported value cannot reuse
        // the connection proof issued for the original file.
        fs::rename(&attr, wheel.join("former-autocenter")).unwrap();
        fs::write(&attr, "16384\n").unwrap();
        assert!(apply_now().is_err());
        assert_eq!(fs::read_to_string(&attr).unwrap(), "16384\n");
    }

    #[test]
    fn centering_spring_follows_the_supported_driver_and_existing_wheel_mode() {
        let root = tempfile::tempdir().unwrap();
        let sysfs = root.path();
        let g29 = interface(sysfs, "hidraw1", "1-1", "C24F", "logitech");
        let g920 = interface(sysfs, "hidraw2", "1-2", "C262", "logitech-hidpp-device");
        let xbox = interface(sysfs, "hidraw3", "1-3", "C26E", "logitech-dd");
        let pro = interface(sysfs, "hidraw4", "1-4", "C272", "logitech-dd");
        fs::write(
            pro.parent().unwrap().join("product"),
            "Logitech PRO Racing Wheel",
        )
        .unwrap();
        for path in [&g29, &g920, &xbox] {
            fs::write(path.join("range"), "540\n").unwrap();
            fs::write(path.join(CENTERING_ATTRIBUTE), "16384\n").unwrap();
        }
        fs::write(pro.join("wheel_range"), "540\n").unwrap();
        fs::write(pro.join(CENTERING_ATTRIBUTE), "16384\n").unwrap();
        fs::write(pro.join("wheel_mode"), "desktop\n").unwrap();
        let (devices, settings) = discover(sysfs);
        let at = |port: &str| &devices.iter().find(|d| d.id.ends_with(port)).unwrap().id;
        assert!(
            settings[at("/1-1")]
                .centering_spring
                .unwrap()
                .connection
                .is_some()
        );
        assert!(settings[at("/1-2")].centering_spring.is_none());
        assert!(settings[at("/1-3")].centering_spring.is_none());
        let pro_id = at("/1-4");
        let spring = settings[pro_id].centering_spring.unwrap();
        let change = Adjustment::CenteringSpring(CenteringSpringChange {
            connection: spring.connection.unwrap(),
            expected_strength: spring.strength,
            strength: 32768,
        });
        fs::write(pro.join("wheel_mode"), "onboard\n").unwrap();
        assert!(
            discover(sysfs).1[pro_id]
                .centering_spring
                .unwrap()
                .connection
                .is_none()
        );
        assert!(
            apply(
                sysfs,
                pro_id,
                change,
                Instant::now() + Duration::from_secs(2)
            )
            .is_err()
        );
        assert_eq!(
            fs::read_to_string(pro.join(CENTERING_ATTRIBUTE)).unwrap(),
            "16384\n"
        );

        let extra = interface(sysfs, "hidraw5", "1-1", "C24F", "logitech");
        fs::write(extra.join("range"), "540\n").unwrap();
        fs::write(extra.join(CENTERING_ATTRIBUTE), "16384\n").unwrap();
        assert!(
            discover(sysfs).1[at("/1-1")]
                .centering_spring
                .unwrap()
                .connection
                .is_none()
        );
        fs::write(extra.join(CENTERING_ATTRIBUTE), "32768\n").unwrap();
        assert!(discover(sysfs).1[at("/1-1")].centering_spring.is_none());
    }

    #[cfg(feature = "desktop")]
    #[test]
    fn centering_spring_percent_preserves_the_observed_strength_and_always_allows_off() {
        let spring = CenteringSpring {
            strength: 32790,
            connection: None,
        };
        assert_eq!(CenteringSpring::percent(spring.strength), 50);
        assert_eq!(spring.strength_for_percent(50), 32790);
        assert_eq!(spring.strength_for_percent(100), u16::MAX);
        assert_eq!(spring.strength_for_percent(0), 0);
        assert_eq!(CenteringSpring::percent(1), 1);
    }

    #[test]
    fn reads_only_matching_wheels_and_their_own_interfaces() {
        let root = tempfile::tempdir().unwrap();
        let sysfs = root.path();
        interface(sysfs, "hidraw1", "1-1", "C24F", "hid-generic");
        let g29 = interface(sysfs, "hidraw2", "1-1", "C24F", "logitech");
        let other_g29 = interface(sysfs, "hidraw3", "1-2", "C24F", "logitech");
        let g920 = interface(sysfs, "hidraw4", "1-3", "C262", "logitech-hidpp-device");
        let xbox_g923 = interface(sysfs, "hidraw5", "1-4", "C26E", "logitech-hidpp-device");
        let playstation_g923 = interface(sysfs, "hidraw6", "1-5", "C266", "logitech");
        for (path, range) in [
            (&g29, "540\n"),
            (&other_g29, "720\n"),
            (&g920, "900\n"),
            (&xbox_g923, "360\n"),
            (&playstation_g923, "450\n"),
        ] {
            fs::write(path.join("range"), range).unwrap();
            fs::write(path.join("combine_pedals"), "1\n").unwrap();
        }
        fs::write(other_g29.join("combine_pedals"), "0\n").unwrap();
        fs::write(playstation_g923.join("combine_pedals"), "2\n").unwrap();
        let (devices, settings) = discover(sysfs);
        let at_port = |port: &str| {
            let id = &devices.iter().find(|d| d.id.ends_with(port)).unwrap().id;
            settings.get(id).map(|s| (s.range_degrees, s.pedal_mode))
        };
        assert_eq!(settings.len(), 5);
        assert_eq!(
            at_port("/1-1"),
            Some((540, Some(PedalMode::AcceleratorBrake)))
        );
        assert_eq!(at_port("/1-2"), Some((720, Some(PedalMode::Separate))));
        assert_eq!(at_port("/1-3"), Some((900, None)));
        assert_eq!(at_port("/1-4"), Some((360, None)));
        assert_eq!(
            at_port("/1-5"),
            Some((450, Some(PedalMode::AcceleratorClutch)))
        );
    }

    #[test]
    fn reads_direct_drive_only_after_identification_and_with_the_right_range_attribute() {
        let root = tempfile::tempdir().unwrap();
        let sysfs = root.path();
        let pro = interface(sysfs, "hidraw1", "1-1", "C272", "logitech-dd");
        let compat = interface(sysfs, "hidraw2", "1-2", "C272", "logitech-dd");
        let rs50 = interface(sysfs, "hidraw3", "1-3", "C276", "logitech-dd");
        let unknown = interface(sysfs, "hidraw4", "1-4", "C272", "logitech-dd");
        let wrong_driver = interface(sysfs, "hidraw5", "1-5", "C268", "logitech-hidpp-device");
        let xbox_rs50 = interface(sysfs, "hidraw6", "1-6", "C276", "logitech-dd");
        for (path, name, range) in [
            (&pro, "Logitech PRO Racing Wheel", "1080"),
            (&compat, "Logitech RS50 Base for PlayStation/PC", "90"),
            (&rs50, "RS50 Base for PlayStation/PC", "2700"),
            (&unknown, "USB Racing Device", "540"),
            (&wrong_driver, "Logitech PRO Racing Wheel", "900"),
            (&xbox_rs50, "RS50 Base for PC", "1440"),
        ] {
            fs::write(path.parent().unwrap().join("product"), name).unwrap();
            fs::write(path.join("wheel_range"), range).unwrap();
            fs::write(path.join("range"), "360").unwrap();
            fs::write(path.join("combine_pedals"), "2").unwrap();
        }
        let (devices, settings) = discover(sysfs);
        let at_port = |port: &str| {
            let device = devices.iter().find(|d| d.id.ends_with(port)).unwrap();
            settings
                .get(&device.id)
                .map(|s| (s.range_degrees, s.pedal_mode))
        };
        assert_eq!(settings.len(), 4);
        assert_eq!(at_port("/1-1"), Some((1080, None)));
        assert_eq!(at_port("/1-2"), Some((90, None)));
        assert_eq!(at_port("/1-3"), Some((2700, None)));
        assert_eq!(at_port("/1-4"), None);
        assert_eq!(at_port("/1-5"), None);
        assert_eq!(at_port("/1-6"), Some((1440, None)));
        fs::write(rs50.join("wheel_range"), "2701").unwrap();
        assert_eq!(discover(sysfs).1.len(), 3);
    }

    #[test]
    fn accepts_the_appropriate_trueforce_g923_engine_and_recognises_boot_modes() {
        let root = tempfile::tempdir().unwrap();
        let sysfs = root.path();
        let playstation = interface(sysfs, "hidraw1", "1-1", "C266", "logitech-dd");
        let xbox = interface(sysfs, "hidraw2", "1-2", "C26E", "logitech-dd");
        let xbox_dd = interface(sysfs, "hidraw3", "1-3", "C26E", "logitech-dd");
        interface(sysfs, "hidraw4", "1-4", "C267", "logitech-dd");
        interface(sysfs, "hidraw5", "1-5", "C26D", "logitech-hidpp-device");
        fs::write(playstation.join("range"), "40").unwrap();
        fs::write(playstation.join("combine_pedals"), "2").unwrap();
        fs::write(xbox.join("range"), "440").unwrap();
        fs::write(xbox_dd.join("wheel_range"), "900").unwrap();
        fs::write(xbox_dd.join("wheel_mode"), "desktop").unwrap();
        fs::write(xbox_dd.join("wheel_strength"), "60").unwrap();
        for name in ["wheel_damping", "wheel_trueforce", "wheel_sensitivity"] {
            fs::write(xbox_dd.join(name), "50").unwrap();
        }
        let (devices, settings) = discover(sysfs);
        assert_eq!(devices.len(), 5);
        assert_eq!(settings.len(), 3);
        assert_eq!(
            devices.iter().filter(|d| d.model_id == "g923_ps4").count(),
            2
        );
        assert_eq!(devices.iter().filter(|d| d.model_id == "g923").count(), 3);
        let at_port = |port: &str| {
            let id = &devices.iter().find(|d| d.id.ends_with(port)).unwrap().id;
            settings.get(id).map(|s| (s.range_degrees, s.pedal_mode))
        };
        assert_eq!(
            at_port("/1-1"),
            Some((40, Some(PedalMode::AcceleratorClutch)))
        );
        assert_eq!(at_port("/1-2"), Some((440, None)));
        assert_eq!(at_port("/1-3"), Some((900, None)));
        let xbox_dd_id = &devices.iter().find(|d| d.id.ends_with("/1-3")).unwrap().id;
        let tuning = settings[xbox_dd_id].tuning;
        assert_eq!(tuning.force_feedback.unwrap().value, 60);
        assert!(
            tuning.damping.is_none() && tuning.true_force.is_none() && tuning.sensitivity.is_none()
        );
        fs::write(xbox.join("wheel_range"), "700").unwrap();
        fs::write(xbox_dd.join("wheel_range"), "901").unwrap();
        assert_eq!(discover(sysfs).1.len(), 1);
    }

    #[test]
    fn ignores_invalid_attributes_wrong_binding_and_conflicting_interfaces() {
        let root = tempfile::tempdir().unwrap();
        let sysfs = root.path();
        let wheel = interface(sysfs, "hidraw1", "1-1", "C24F", "logitech");
        for value in [
            "",
            "+540\n",
            "39\n",
            "901\n",
            "540 900\n",
            "00000000000000540\n",
        ] {
            fs::write(wheel.join("range"), value).unwrap();
            assert!(discover(sysfs).1.is_empty(), "{value:?}");
        }
        fs::remove_file(wheel.join("range")).unwrap();
        let foreign_range = sysfs.join("foreign-range");
        fs::write(&foreign_range, "720\n").unwrap();
        symlink(foreign_range, wheel.join("range")).unwrap();
        assert!(discover(sysfs).1.is_empty());
        fs::remove_file(wheel.join("range")).unwrap();
        fs::write(wheel.join("range"), "540\n").unwrap();
        fs::write(wheel.join("combine_pedals"), "3\n").unwrap();
        assert_eq!(discover(sysfs).1.values().next().unwrap().pedal_mode, None);
        let second = interface(sysfs, "hidraw2", "1-1", "C24F", "logitech");
        fs::write(second.join("range"), "360\n").unwrap();
        assert!(discover(sysfs).1.is_empty());
        fs::remove_file(second.join("driver")).unwrap();
        let driver = sysfs.join("devices/other/logitech");
        fs::create_dir_all(&driver).unwrap();
        symlink(driver, second.join("driver")).unwrap();
        assert_eq!(
            discover(sysfs).1.values().next().unwrap().range_degrees,
            540
        );
    }

    #[test]
    fn rejects_a_replacement_at_the_same_port_and_node_between_discovery_and_read() {
        let root = tempfile::tempdir().unwrap();
        let sysfs = root.path();
        let old = interface(sysfs, "hidraw1", "1-1", "C24F", "logitech");
        fs::write(old.join("range"), "540\n").unwrap();
        let (devices, connections) = super::super::discover_with_connections(sysfs);
        assert_eq!(readbacks(sysfs, &devices, &connections).len(), 1);
        fs::rename(sysfs.join("devices/1-1"), sysfs.join("devices/retired")).unwrap();
        fs::remove_file(sysfs.join("class/hidraw/hidraw1/device")).unwrap();
        let replacement = interface(sysfs, "hidraw1", "1-1", "C24F", "logitech");
        fs::write(replacement.join("range"), "900\n").unwrap();
        assert!(readbacks(sysfs, &devices, &connections).is_empty());
        let (current, readings) = discover(sysfs);
        assert_eq!(current[0].id, devices[0].id);
        assert_eq!(readings[&current[0].id].range_degrees, 900);
    }

    #[test]
    fn service_snapshot_refreshes_and_retires_the_wheel_reading() {
        use crate::{
            client::Client,
            protocol::{Request, Response},
            service::Service,
        };
        use std::{
            sync::{
                Arc,
                atomic::{AtomicBool, Ordering},
            },
            thread,
        };

        let root = tempfile::tempdir().unwrap();
        let sysfs = root.path().join("sys");
        let state = root.path().join("state");
        let wheel = interface(&sysfs, "hidraw1", "3-1", "C24F", "logitech");
        let range = wheel.join("range");
        fs::write(&range, "540\n").unwrap();
        let pedals = wheel.join(PEDAL_ATTRIBUTE);
        fs::write(&pedals, "0\n").unwrap();
        let gain = wheel.join("gain");
        fs::write(&gain, "32768\n").unwrap();
        let exe = std::env::current_exe().unwrap();
        let service = Service::bind_with_platform(&state, exe.clone(), &exe, &sysfs).unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let running = stop.clone();
        let handle = thread::spawn(move || service.run_until(running));
        let client = Client::new(&state);
        let first = client.request(Request::Snapshot);
        let Response::Snapshot(start) = first.as_ref().unwrap() else {
            panic!("expected a wheel snapshot");
        };
        let device_id = start.devices[0].id.clone();
        let change = RangeChange {
            connection: start.wheels[&device_id].range_control.unwrap().connection,
            expected_slot: None,
            expected_degrees: 540,
            degrees: 720,
        };
        let applied = client.request(Request::AdjustWheel {
            device_id: device_id.clone(),
            change: Adjustment::Range(change),
        });
        let changed_pedals = client.request(Request::AdjustWheel {
            device_id: device_id.clone(),
            change: Adjustment::Pedals(PedalChange {
                connection: start.wheels[&device_id].pedal_control.unwrap().connection,
                expected_mode: PedalMode::Separate,
                mode: PedalMode::AcceleratorBrake,
            }),
        });
        let gain_control = start.wheels[&device_id].tuning.force_feedback.unwrap();
        let changed_gain = client.request(Request::AdjustWheel {
            device_id: device_id.clone(),
            change: Adjustment::Tuning(TuningChange {
                kind: TuningKind::ForceFeedback,
                connection: gain_control.connection.unwrap(),
                expected_slot: None,
                expected_value: 32768,
                value: 49151,
            }),
        });
        fs::write(&range, "360\n").unwrap();
        let changed = client.request(Request::Snapshot);
        fs::remove_file(sysfs.join("class/hidraw/hidraw1/device")).unwrap();
        let disconnected = client.request(Request::Snapshot);
        stop.store(true, Ordering::Relaxed);
        handle.join().unwrap().unwrap();

        let (
            Response::Snapshot(first),
            Response::Snapshot(changed),
            Response::Snapshot(disconnected),
        ) = (first.unwrap(), changed.unwrap(), disconnected.unwrap())
        else {
            panic!("expected three snapshot replies");
        };
        let id = &first.devices[0].id;
        assert_eq!(first.wheels[id].range_degrees, 540);
        let Response::WheelSettings {
            device_id,
            settings,
        } = applied.unwrap()
        else {
            panic!("expected a verified wheel range");
        };
        assert_eq!(&device_id, id);
        assert_eq!(settings.range_degrees, 720);
        assert!(matches!(
            changed_pedals.unwrap(),
            Response::WheelSettings { device_id, settings }
                if &device_id == id && settings.pedal_mode == Some(PedalMode::AcceleratorBrake)
        ));
        assert_eq!(fs::read_to_string(pedals).unwrap(), "1\n");
        assert!(
            matches!(changed_gain.unwrap(), Response::WheelSettings { device_id, settings }
            if &device_id == id && settings.tuning.force_feedback.unwrap().value == 49151)
        );
        assert_eq!(fs::read_to_string(gain).unwrap(), "49151\n");
        assert_eq!(
            changed.wheels[id].tuning.force_feedback.unwrap().value,
            49151
        );
        assert_eq!(changed.wheels[id].range_degrees, 360);
        assert!(disconnected.devices.is_empty());
        assert!(disconnected.wheels.is_empty());
    }

    #[test]
    fn pedal_modes_follow_the_bound_driver_and_reject_a_stale_attribute() {
        let root = tempfile::tempdir().unwrap();
        let sysfs = root.path();
        let wheel = interface(sysfs, "hidraw1", "1-1", "C24F", "logitech");
        fs::write(wheel.join("range"), "540\n").unwrap();
        let pedals = wheel.join(PEDAL_ATTRIBUTE);
        fs::write(&pedals, "0\n").unwrap();
        let (devices, before) = discover(sysfs);
        let id = &devices[0].id;
        let control = before[id].pedal_control.unwrap();
        assert!(!control.accelerator_clutch);
        let change = PedalChange {
            connection: control.connection,
            expected_mode: PedalMode::Separate,
            mode: PedalMode::AcceleratorClutch,
        };
        let adjust = |change| {
            apply(
                sysfs,
                id,
                Adjustment::Pedals(change),
                Instant::now() + Duration::from_secs(1),
            )
        };
        assert!(adjust(change).is_err());
        assert_eq!(fs::read_to_string(&pedals).unwrap(), "0\n");

        fs::write(wheel.join("spring_level"), "30\n").unwrap();
        assert!(
            !discover(sysfs).1[id]
                .pedal_control
                .unwrap()
                .accelerator_clutch
        );
        fs::write(wheel.join("damper_level"), "30\n").unwrap();
        let after = adjust(change).unwrap();
        assert_eq!(after.pedal_mode, Some(PedalMode::AcceleratorClutch));
        assert_eq!(after.range_degrees, 540);
        assert!(after.pedal_control.unwrap().accelerator_clutch);
        assert!(adjust(change).is_err(), "expected mode has changed");

        let second = interface(sysfs, "hidraw2", "1-1", "C24F", "logitech");
        fs::write(second.join("range"), "540\n").unwrap();
        fs::write(second.join(PEDAL_ATTRIBUTE), "2\n").unwrap();
        assert!(discover(sysfs).1[id].pedal_control.is_none());
        let reset = PedalChange {
            expected_mode: PedalMode::AcceleratorClutch,
            mode: PedalMode::Separate,
            ..change
        };
        assert!(adjust(reset).is_err(), "ambiguous interface");
        fs::remove_file(sysfs.join("class/hidraw/hidraw2/device")).unwrap();
        fs::rename(&pedals, wheel.join("retired-pedals")).unwrap();
        fs::write(&pedals, "2\n").unwrap();
        assert!(adjust(reset).is_err(), "replaced attribute");
        assert_eq!(fs::read_to_string(pedals).unwrap(), "2\n");
    }

    #[test]
    fn applies_one_observed_range_and_rejects_replaced_or_changed_settings() {
        let root = tempfile::tempdir().unwrap();
        let sysfs = root.path();
        let path = interface(sysfs, "hidraw1", "1-1", "C24F", "logitech").join("range");
        fs::write(&path, "540\n").unwrap();
        let (devices, settings) = discover(sysfs);
        let id = &devices[0].id;
        let before = settings[id];
        let control = before.range_control.unwrap();
        let change = RangeChange {
            connection: control.connection,
            expected_slot: None,
            expected_degrees: 540,
            degrees: 720,
        };
        let apply = |change| {
            apply(
                sysfs,
                id,
                Adjustment::Range(change),
                Instant::now() + Duration::from_secs(1),
            )
        };

        assert!(
            apply(RangeChange {
                degrees: 999,
                ..change
            })
            .is_err()
        );
        assert_eq!(fs::read_to_string(&path).unwrap(), "540\n");
        assert_eq!(apply(change).unwrap().range_degrees, 720);
        assert_eq!(fs::read_to_string(&path).unwrap(), "720\n");
        assert!(apply(change).is_err());
        fs::rename(&path, path.with_file_name("previous-range")).unwrap();
        fs::write(&path, "540\n").unwrap();
        assert!(apply(change).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "540\n");
    }

    #[test]
    fn range_control_requires_an_unambiguous_driver_in_the_existing_desktop_mode() {
        let root = tempfile::tempdir().unwrap();
        let sysfs = root.path();
        let path = interface(sysfs, "hidraw1", "1-1", "C276", "logitech-dd");
        fs::write(
            path.parent().unwrap().join("product"),
            "RS50 Base for PlayStation/PC",
        )
        .unwrap();
        fs::write(path.join("wheel_range"), "540\n").unwrap();
        let mode = path.join("wheel_mode");
        fs::write(&mode, "onboard\n").unwrap();
        let (devices, settings) = discover(sysfs);
        let id = &devices[0].id;
        assert!(settings[id].range_control.is_none());
        fs::write(&mode, "desktop\n").unwrap();
        let (_, settings) = discover(sysfs);
        let change = RangeChange {
            connection: settings[id].range_control.unwrap().connection,
            expected_slot: None,
            expected_degrees: 540,
            degrees: 720,
        };
        fs::write(&mode, "onboard\n").unwrap();
        let apply = || {
            apply(
                sysfs,
                id,
                Adjustment::Range(change),
                Instant::now() + Duration::from_secs(1),
            )
        };
        assert!(apply().is_err());
        assert_eq!(fs::read_to_string(&mode).unwrap(), "onboard\n");
        assert_eq!(
            fs::read_to_string(path.join("wheel_range")).unwrap(),
            "540\n"
        );

        fs::write(&mode, "desktop\n").unwrap();
        let second = interface(sysfs, "hidraw2", "1-1", "C276", "logitech-dd");
        fs::write(second.join("wheel_range"), "540\n").unwrap();
        fs::write(second.join("wheel_mode"), "desktop\n").unwrap();
        assert!(discover(sysfs).1[id].range_control.is_none());
        assert!(apply().is_err());
        assert_eq!(
            fs::read_to_string(path.join("wheel_range")).unwrap(),
            "540\n"
        );
    }
}
