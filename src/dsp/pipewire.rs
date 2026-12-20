//! Control names shared by the Logilux graph builder and its LADSPA module.
use super::{Equalizer, VoiceConfig, VoiceStream, bluevoice, character::CharacterVoice};
use crate::error::{Error, Result};
use serde_json::{Value, json};
use std::{ffi::c_char, path::Path};
use uuid::Uuid;

pub const MICROPHONE_LABEL: &str = "logilux_microphone";
pub const STEREO_MICROPHONE_LABEL: &str = "logilux_stereo_microphone";
pub const EQUALIZER_LABEL: &str = "logilux_equalizer";
pub const CONTROL_VERSION: f32 = 1.;
pub const RECEIPT_CONTROL_VERSION: f32 = 2.;

/// Reduced graph-to-48 kHz frame ratio for direct microphone processing.
pub const fn direct_microphone_rate_ratio(rate: u32) -> Option<(usize, usize)> {
    match rate {
        16000 => Some((1, 3)),
        22050 => Some((147, 320)),
        24000 => Some((1, 2)),
        32000 => Some((2, 3)),
        44100 => Some((147, 160)),
        48000 => Some((1, 1)),
        88200 => Some((147, 80)),
        96000 => Some((2, 1)),
        176400 => Some((147, 40)),
        192000 => Some((4, 1)),
        _ => None,
    }
}

pub const fn supports_direct_microphone_rate(rate: u32) -> bool {
    direct_microphone_rate_ratio(rate).is_some()
}

pub const EQ_NAMES: [&str; 10] = [
    "eq_31", "eq_62", "eq_125", "eq_250", "eq_500", "eq_1000", "eq_2000", "eq_4000", "eq_8000",
    "eq_16000",
];
pub const EQ_C_NAMES: [*const c_char; 10] = [
    c"eq_31".as_ptr(),
    c"eq_62".as_ptr(),
    c"eq_125".as_ptr(),
    c"eq_250".as_ptr(),
    c"eq_500".as_ptr(),
    c"eq_1000".as_ptr(),
    c"eq_2000".as_ptr(),
    c"eq_4000".as_ptr(),
    c"eq_8000".as_ptr(),
    c"eq_16000".as_ptr(),
];
pub const STEREO_EQ_NAMES: [&str; 11] = [
    "eq_31",
    "eq_62",
    "eq_125",
    "eq_250",
    "eq_500",
    "eq_1000",
    "eq_2000",
    "eq_4000",
    "eq_8000",
    "eq_16000",
    "presentation",
];

macro_rules! encode {
    (float, $value:expr) => {
        $value
    };
    (flag, $value:expr) => {
        u8::from($value).into()
    };
    (character, $value:expr) => {
        match $value {
            CharacterVoice::Off => 0.,
            CharacterVoice::Giant => 1.,
            CharacterVoice::Chipmunk => 2.,
            CharacterVoice::Robot => 3.,
            CharacterVoice::Radio => 4.,
        }
    };
}

macro_rules! decode {
    (float, $value:expr) => {
        $value
    };
    (flag, $value:expr) => {
        match $value {
            0. => false,
            1. => true,
            _ => return None,
        }
    };
    (character, $value:expr) => {
        match $value {
            0. => CharacterVoice::Off,
            1. => CharacterVoice::Giant,
            2. => CharacterVoice::Chipmunk,
            3. => CharacterVoice::Robot,
            4. => CharacterVoice::Radio,
            _ => return None,
        }
    };
}

macro_rules! voice_controls {
    ($voice:ident, $blue:ident, $enabled:ident; $( $name:literal : $kind:ident = $field:expr ),+ $(,)?) => {
        pub const VOICE_CONTROL_NAMES: &[&str] = &["control_version", $($name),+];
        pub const VOICE_CONTROL_C_NAMES: &[*const c_char] = &[
            c"control_version".as_ptr(), $(concat!($name, "\0").as_ptr().cast()),+
        ];
        pub const VOICE_CONTROL_COUNT: usize = VOICE_CONTROL_NAMES.len();

        pub fn voice_controls($voice: &VoiceConfig) -> [f32; VOICE_CONTROL_COUNT] {
            let $enabled = $voice.blue_voice.is_some();
            let $blue = $voice.blue_voice.as_ref()
                .unwrap_or_else(|| &bluevoice::presets()[0].settings);
            [CONTROL_VERSION, $(encode!($kind, $field)),+]
        }

        pub fn voice_config(values: &[f32]) -> Option<VoiceConfig> {
            if values.len() != VOICE_CONTROL_COUNT
                || !matches!(values[0], CONTROL_VERSION | RECEIPT_CONTROL_VERSION)
                || values.iter().any(|value| !value.is_finite())
            {
                return None;
            }
            let mut $voice = VoiceConfig::default();
            let mut $blue = bluevoice::presets()[0].settings.clone();
            let $enabled;
            let mut values = values[1..].iter().copied();
            $($field = decode!($kind, values.next()?);)+
            $voice.blue_voice = $enabled.then_some($blue);
            Some($voice)
        }
    };
}

voice_controls! { voice, blue, use_blue_voice;
    "character": character = voice.character,
    "bypass": flag = voice.bypass,
    "high_pass": flag = voice.high_pass.enabled,
    "high_pass_hz": float = voice.high_pass.cutoff_hz,
    "eq_31": float = voice.eq[0],
    "eq_62": float = voice.eq[1],
    "eq_125": float = voice.eq[2],
    "eq_250": float = voice.eq[3],
    "eq_500": float = voice.eq[4],
    "eq_1000": float = voice.eq[5],
    "eq_2000": float = voice.eq[6],
    "eq_4000": float = voice.eq[7],
    "eq_8000": float = voice.eq[8],
    "eq_16000": float = voice.eq[9],
    "gate_db": float = voice.gate_db,
    "threshold_db": float = voice.threshold_db,
    "ratio": float = voice.ratio,
    "blue_voice": flag = use_blue_voice,
    "bv_high_pass": flag = blue.high_pass_filter.enabled,
    "bv_high_pass_hz": float = blue.high_pass_filter.frequency,
    "bv_eq": flag = blue.multi_band_eq.enabled,
    "bv_eq_low_hz": float = blue.multi_band_eq.low_band_filter.frequency,
    "bv_eq_low_db": float = blue.multi_band_eq.low_band_filter.gain,
    "bv_eq_low_q": float = blue.multi_band_eq.low_band_filter.q,
    "bv_eq_mid_hz": float = blue.multi_band_eq.mid_band_filter.frequency,
    "bv_eq_mid_db": float = blue.multi_band_eq.mid_band_filter.gain,
    "bv_eq_mid_q": float = blue.multi_band_eq.mid_band_filter.q,
    "bv_eq_high_hz": float = blue.multi_band_eq.high_band_filter.frequency,
    "bv_eq_high_db": float = blue.multi_band_eq.high_band_filter.gain,
    "bv_eq_high_q": float = blue.multi_band_eq.high_band_filter.q,
    "bv_noise_reduction": flag = blue.noise_reduction.enabled,
    "bv_noise_sensitivity": float = blue.noise_reduction.sensitivity,
    "bv_noise_bias": float = blue.noise_reduction.bias,
    "bv_noise_attenuation": float = blue.noise_reduction.max_attenuation,
    "bv_noise_release": float = blue.noise_reduction.release,
    "bv_gate": flag = blue.gating_compressor.noise_gate_enabled,
    "bv_gate_threshold": float = blue.gating_compressor.noise_gate_threshold,
    "bv_gate_attenuation": float = blue.gating_compressor.noise_gate_max_attenuation,
    "bv_gate_attack": float = blue.gating_compressor.noise_gate_attack,
    "bv_gate_release": float = blue.gating_compressor.noise_gate_release,
    "bv_gate_hold": float = blue.gating_compressor.noise_gate_hold_time,
    "bv_compressor": flag = blue.gating_compressor.compressor_enabled,
    "bv_compressor_threshold": float = blue.gating_compressor.compressor_threshold,
    "bv_compressor_ratio": float = blue.gating_compressor.compressor_ratio,
    "bv_compressor_pre_gain": float = blue.gating_compressor.compressor_pre_gain,
    "bv_compressor_post_gain": float = blue.gating_compressor.compressor_post_gain,
    "bv_compressor_attack": float = blue.gating_compressor.compressor_attack,
    "bv_compressor_release": float = blue.gating_compressor.compressor_release,
    "bv_de_popper": flag = blue.de_popper.enabled,
    "bv_de_popper_hz": float = blue.de_popper.frequency,
    "bv_de_popper_width": float = blue.de_popper.width,
    "bv_de_popper_attenuation": float = blue.de_popper.max_attenuation,
    "bv_de_popper_attack": float = blue.de_popper.attack,
    "bv_de_popper_release": float = blue.de_popper.release,
    "bv_de_popper_threshold": float = blue.de_popper.threshold,
    "bv_de_esser": flag = blue.de_esser.enabled,
    "bv_de_esser_hz": float = blue.de_esser.frequency,
    "bv_de_esser_width": float = blue.de_esser.width,
    "bv_de_esser_attenuation": float = blue.de_esser.max_attenuation,
    "bv_de_esser_attack": float = blue.de_esser.attack,
    "bv_de_esser_release": float = blue.de_esser.release,
    "bv_de_esser_threshold": float = blue.de_esser.threshold,
    "bv_limiter": flag = blue.hard_limiter.enabled,
    "bv_limiter_attack": float = blue.hard_limiter.attack,
    "bv_limiter_release": float = blue.hard_limiter.release,
    "bv_limiter_boost": float = blue.hard_limiter.boost,
}

pub fn microphone_graph(plugin: &Path, config: &VoiceConfig) -> Result<Value> {
    VoiceStream::new(config)?;
    graph(
        plugin,
        MICROPHONE_LABEL,
        MICROPHONE_LABEL,
        VOICE_CONTROL_NAMES
            .iter()
            .copied()
            .zip(voice_controls(config)),
    )
}

pub fn equalizer_instance_name(instance: Uuid) -> String {
    format!("{EQUALIZER_LABEL}_{}", instance.simple())
}

pub fn microphone_instance_name(instance: Uuid) -> String {
    format!("{MICROPHONE_LABEL}_{}", instance.simple())
}

/// WirePlumber allocates its ordinary graphs at nonnegative orders.
pub fn lease_order(instance: Uuid) -> i32 {
    -268_435_456 - (instance.as_u128() >> 100) as i32
}

/// A compatible control edit retains the existing microphone processor.
/// Structural edits continue through the verified graph-replacement path.
pub fn live_voice_edit(
    previous: &[f32],
    next: &[f32],
    allow_dry_transition: bool,
) -> Option<VoiceConfig> {
    if previous.first() != next.first() || previous == next {
        return None;
    }
    let previous_config = voice_config(previous)?;
    let next_config = voice_config(next)?;
    if (!allow_dry_transition
        && previous_config.effects_bypassed() != next_config.effects_bypassed())
        || previous[1..] != voice_controls(&previous_config)[1..]
        || next[1..] != voice_controls(&next_config)[1..]
    {
        return None;
    }
    (previous_config != next_config && previous_config.can_update_live(&next_config))
        .then_some(next_config)
}

pub fn microphone_control_object(values: &[f32]) -> serde_json::Map<String, Value> {
    VOICE_CONTROL_NAMES
        .iter()
        .zip(values)
        .map(|(&name, &value)| (name.into(), value.into()))
        .collect()
}

pub fn equalizer_graph(plugin: &Path, instance: Uuid, gains: [f32; 10]) -> Result<Value> {
    if instance.is_nil() {
        return Err(Error::Protocol(
            "PipeWire EQ graph identity is absent".into(),
        ));
    }
    Equalizer::new(48000., 1, gains)?;
    graph(
        plugin,
        EQUALIZER_LABEL,
        &equalizer_instance_name(instance),
        EQ_NAMES.into_iter().zip(gains),
    )
}

fn graph(
    plugin: &Path,
    label: &str,
    name: &str,
    controls: impl Iterator<Item = (&'static str, f32)>,
) -> Result<Value> {
    let path = plugin
        .to_str()
        .filter(|_| plugin.is_absolute())
        .ok_or_else(|| {
            Error::Protocol("The PipeWire effect needs an absolute UTF-8 module path".into())
        })?;
    let control: serde_json::Map<String, Value> = controls
        .map(|(key, value)| (key.into(), value.into()))
        .collect();
    Ok(
        json!({ "nodes": [{ "type": "ladspa", "name": name, "plugin": path,
                          "label": label, "control": control }] }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_every_factory_preset_and_character_without_losing_settings() {
        for blue_voice in std::iter::once(None).chain(
            bluevoice::presets()
                .iter()
                .map(|preset| Some(preset.settings.clone())),
        ) {
            for character in [
                CharacterVoice::Off,
                CharacterVoice::Giant,
                CharacterVoice::Chipmunk,
                CharacterVoice::Robot,
                CharacterVoice::Radio,
            ] {
                let expected = VoiceConfig {
                    character,
                    blue_voice: blue_voice.clone(),
                    ..VoiceConfig::default()
                };
                assert_eq!(voice_config(&voice_controls(&expected)), Some(expected));
            }
        }
    }

    #[test]
    fn live_edit_accepts_only_compatible_cleanup_controls() {
        let mut settings = bluevoice::presets()[0].settings.clone();
        settings.noise_reduction.enabled = true;
        settings.multi_band_eq.enabled = true;
        settings.hard_limiter.enabled = true;
        settings.gating_compressor.noise_gate_enabled = true;
        settings.gating_compressor.compressor_enabled = true;
        settings.de_popper.enabled = true;
        settings.de_esser.enabled = true;
        let base = VoiceConfig {
            blue_voice: Some(settings),
            ..Default::default()
        };
        let previous = voice_controls(&base);
        let mut next = base.clone();
        let settings = next.blue_voice.as_mut().unwrap();
        settings.noise_reduction.max_attenuation = -20.;
        settings.noise_reduction.sensitivity = 25.;
        settings.noise_reduction.bias = 0.5;
        settings.noise_reduction.release = 800.;
        settings.high_pass_filter.enabled = !settings.high_pass_filter.enabled;
        settings.high_pass_filter.frequency = 250.;
        settings.multi_band_eq.low_band_filter.frequency = 180.;
        settings.multi_band_eq.mid_band_filter.gain = 4.;
        settings.multi_band_eq.high_band_filter.q = 4.;
        settings.hard_limiter.attack = 1.;
        settings.hard_limiter.release = 60.;
        settings.hard_limiter.boost = 12.;
        let dynamics = &mut settings.gating_compressor;
        dynamics.noise_gate_threshold = -45.;
        dynamics.noise_gate_max_attenuation = -35.;
        dynamics.noise_gate_attack = 1.;
        dynamics.noise_gate_release = 60.;
        dynamics.noise_gate_hold_time = 100.;
        dynamics.compressor_threshold = -30.;
        dynamics.compressor_ratio = 8.;
        dynamics.compressor_pre_gain = 6.;
        dynamics.compressor_post_gain = 6.;
        dynamics.compressor_attack = 1.;
        dynamics.compressor_release = 60.;
        for (band, frequency) in [
            (&mut settings.de_popper, 500.),
            (&mut settings.de_esser, 6000.),
        ] {
            band.frequency = frequency;
            band.width = 4.;
            band.max_attenuation = -3.;
            band.attack = 40.;
            band.release = 250.;
            band.threshold = -30.;
        }
        let controls = voice_controls(&next);
        assert_eq!(live_voice_edit(&previous, &controls, false), Some(next));
        assert!(live_voice_edit(&previous, &previous, false).is_none());
        for (name, value) in [
            ("bv_high_pass_hz", 401.),
            ("bv_eq_low_hz", 4.),
            ("bv_eq_mid_db", 13.),
            ("bv_eq_high_q", f32::NAN),
            ("bv_noise_attenuation", -61.),
            ("bv_noise_sensitivity", 41.),
            ("bv_noise_bias", -1.),
            ("bv_noise_release", 1001.),
            ("bv_limiter_attack", 11.),
            ("bv_limiter_release", 9.),
            ("bv_limiter_boost", 21.),
            ("bv_limiter", 0.),
            ("bv_noise_reduction", 0.),
            ("bv_eq", 0.),
            ("bypass", 1.),
            ("character", 3.),
            ("bv_gate_threshold", -81.),
            ("bv_gate_attenuation", -61.),
            ("bv_gate_attack", 201.),
            ("bv_gate_release", 49.),
            ("bv_gate_hold", 201.),
            ("bv_gate", 0.),
            ("bv_compressor_threshold", -41.),
            ("bv_compressor_ratio", 0.9),
            ("bv_compressor_pre_gain", -13.),
            ("bv_compressor_post_gain", 13.),
            ("bv_compressor_attack", 201.),
            ("bv_compressor_release", 49.),
            ("bv_compressor", 0.),
            ("bv_de_popper", 0.),
            ("bv_de_popper_hz", 59.),
            ("bv_de_popper_width", 0.1),
            ("bv_de_popper_attenuation", -61.),
            ("bv_de_popper_attack", 201.),
            ("bv_de_popper_release", 19.),
            ("bv_de_popper_threshold", -51.),
            ("bv_de_esser", 0.),
            ("bv_de_esser_hz", 10001.),
            ("bv_de_esser_width", 21.),
            ("bv_de_esser_attenuation", 1.),
            ("bv_de_esser_attack", -1.),
            ("bv_de_esser_release", 1001.),
            ("bv_de_esser_threshold", 1.),
            ("control_version", RECEIPT_CONTROL_VERSION),
        ] {
            let index = VOICE_CONTROL_NAMES
                .iter()
                .position(|&control| control == name)
                .unwrap();
            let mut invalid = controls;
            invalid[index] = value;
            assert!(
                live_voice_edit(&previous, &invalid, false).is_none(),
                "{name}"
            );
        }
        let mut inactive = base.clone();
        inactive.blue_voice.as_mut().unwrap().multi_band_eq.enabled = false;
        let mut changed = inactive.clone();
        changed
            .blue_voice
            .as_mut()
            .unwrap()
            .multi_band_eq
            .low_band_filter
            .gain = 5.;
        assert!(
            live_voice_edit(&voice_controls(&inactive), &voice_controls(&changed), false).is_none()
        );
        let mut inactive_limiter = base.clone();
        inactive_limiter
            .blue_voice
            .as_mut()
            .unwrap()
            .hard_limiter
            .enabled = false;
        let mut changed = inactive_limiter.clone();
        changed.blue_voice.as_mut().unwrap().hard_limiter.boost = 12.;
        assert!(
            live_voice_edit(
                &voice_controls(&inactive_limiter),
                &voice_controls(&changed),
                false
            )
            .is_none()
        );
        for gate_enabled in [true, false] {
            let mut isolated = base.clone();
            let dynamics = &mut isolated.blue_voice.as_mut().unwrap().gating_compressor;
            dynamics.noise_gate_enabled = gate_enabled;
            dynamics.compressor_enabled = !gate_enabled;
            let mut changed = isolated.clone();
            let dynamics = &mut changed.blue_voice.as_mut().unwrap().gating_compressor;
            if gate_enabled {
                dynamics.noise_gate_threshold = -44.;
            } else {
                dynamics.compressor_ratio = 7.;
            }
            assert_eq!(
                live_voice_edit(&voice_controls(&isolated), &voice_controls(&changed), false),
                Some(changed.clone())
            );
            let dynamics = &mut changed.blue_voice.as_mut().unwrap().gating_compressor;
            if gate_enabled {
                dynamics.compressor_pre_gain = 5.;
            } else {
                dynamics.noise_gate_hold_time = 41.;
            }
            assert!(
                live_voice_edit(&voice_controls(&isolated), &voice_controls(&changed), false)
                    .is_none()
            );
        }
        for low_enabled in [true, false] {
            let mut isolated = base.clone();
            let settings = isolated.blue_voice.as_mut().unwrap();
            settings.de_popper.enabled = low_enabled;
            settings.de_esser.enabled = !low_enabled;
            let mut changed = isolated.clone();
            let settings = changed.blue_voice.as_mut().unwrap();
            let active_band = if low_enabled {
                &mut settings.de_popper
            } else {
                &mut settings.de_esser
            };
            active_band.frequency = if low_enabled { 600. } else { 7000. };
            assert_eq!(
                live_voice_edit(&voice_controls(&isolated), &voice_controls(&changed), false),
                Some(changed.clone())
            );
            let settings = changed.blue_voice.as_mut().unwrap();
            let inactive_band = if low_enabled {
                &mut settings.de_esser
            } else {
                &mut settings.de_popper
            };
            inactive_band.width = 4.;
            assert!(
                live_voice_edit(&voice_controls(&isolated), &voice_controls(&changed), false)
                    .is_none()
            );
        }
        let legacy = VoiceConfig::default();
        let next_legacy = VoiceConfig {
            high_pass: crate::dsp::HighPassConfig {
                enabled: true,
                cutoff_hz: 250.,
            },
            ..legacy.clone()
        };
        assert_eq!(
            live_voice_edit(
                &voice_controls(&legacy),
                &voice_controls(&next_legacy),
                false
            ),
            Some(next_legacy.clone())
        );
        let mut ignored = voice_controls(&next_legacy);
        ignored[VOICE_CONTROL_NAMES
            .iter()
            .position(|&n| n == "bv_eq_low_db")
            .unwrap()] += 1.;
        assert!(live_voice_edit(&voice_controls(&legacy), &ignored, false).is_none());
    }

    #[test]
    fn dry_highpass_transition_is_live_only_when_supported_by_the_audio_route() {
        let mut settings = bluevoice::presets()[0].settings.clone();
        settings.high_pass_filter.enabled = false;
        settings.multi_band_eq.enabled = false;
        settings.noise_reduction.enabled = false;
        settings.gating_compressor.noise_gate_enabled = false;
        settings.gating_compressor.compressor_enabled = false;
        settings.de_popper.enabled = false;
        settings.de_esser.enabled = false;
        settings.hard_limiter.enabled = false;
        let dry = VoiceConfig {
            blue_voice: Some(settings),
            ..Default::default()
        };
        assert!(dry.effects_bypassed());
        let mut wet = dry.clone();
        wet.blue_voice.as_mut().unwrap().high_pass_filter.enabled = true;
        assert!(!wet.effects_bypassed());
        assert!(live_voice_edit(&voice_controls(&dry), &voice_controls(&wet), false).is_none());
        assert_eq!(
            live_voice_edit(&voice_controls(&dry), &voice_controls(&wet), true),
            Some(wet.clone())
        );
        assert_eq!(
            live_voice_edit(&voice_controls(&wet), &voice_controls(&dry), true),
            Some(dry)
        );
    }

    #[test]
    fn rejects_bad_control_layout_and_nonfinite_values() {
        let mut controls = voice_controls(&VoiceConfig::default());
        assert!(voice_config(&controls[..controls.len() - 1]).is_none());
        controls[1] = f32::NAN;
        assert!(voice_config(&controls).is_none());
        controls[1] = 275.;
        assert!(voice_config(&controls).is_none());
        controls[1] = 0.;
        controls[0] = RECEIPT_CONTROL_VERSION;
        assert_eq!(voice_config(&controls), Some(VoiceConfig::default()));
        controls[0] = 3.;
        assert!(voice_config(&controls).is_none());
    }
}
