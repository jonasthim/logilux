//! Independent Rust voice processing for recovered PRO X 2 preset parameters.
//! High-pass, gating/compression, microphone EQ and the default limiter have native comparisons.
//! Noise reduction uses the recovered band model. De-popping and de-essing are original algorithms. Full-chain equivalence remains open.
mod filters;
mod multiband;
mod noise;
use super::native_gating::NativeGatingCompressorStream;
use super::native_limiter::{NativeLimiterConfig, NativeLimiterStream};
use super::{HighPass, HighPassConfig};
use crate::error::{Error, Result};
use filters::VoiceEq;
use multiband::Multiband;
use noise::NoiseReducer;
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

// Half of one step in signed 24-bit PCM. The noise estimator can hold its
// history below this level without gating the actual audio samples.
const HALF_24_BIT_STEP: f32 = 1. / (1_u32 << 24) as f32;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct HighPassSettings {
    pub enabled: bool,
    pub frequency: f32,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct EqBand {
    pub frequency: f32,
    pub gain: f32,
    pub q: f32,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct MultiBandEqSettings {
    pub enabled: bool,
    pub low_band_filter: EqBand,
    pub mid_band_filter: EqBand,
    pub high_band_filter: EqBand,
}
const EQ_FREQUENCY_RANGES: [(f32, f32); 3] = [(5., 500.), (400., 5000.), (1000., 12000.)];
const EQ_GAIN_RANGE: (f32, f32) = (-12., 12.);
const EQ_Q_RANGE: (f32, f32) = (0.5, 10.);

impl MultiBandEqSettings {
    fn bands(&self) -> [&EqBand; 3] {
        [
            &self.low_band_filter,
            &self.mid_band_filter,
            &self.high_band_filter,
        ]
    }

    pub(super) fn valid_live_ranges(&self) -> bool {
        self.bands()
            .into_iter()
            .zip(EQ_FREQUENCY_RANGES)
            .all(|(band, (low, high))| {
                (low..=high).contains(&band.frequency)
                    && (EQ_GAIN_RANGE.0..=EQ_GAIN_RANGE.1).contains(&band.gain)
                    && (EQ_Q_RANGE.0..=EQ_Q_RANGE.1).contains(&band.q)
            })
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct NoiseReductionSettings {
    pub enabled: bool,
    pub sensitivity: f32,
    pub bias: f32,
    pub max_attenuation: f32,
    pub release: f32,
}
impl NoiseReductionSettings {
    fn ranges(&self) -> [(&'static str, f32, f32, f32); 4] {
        [
            ("noise_reduction.sensitivity", self.sensitivity, 0., 40.),
            ("noise_reduction.bias", self.bias, 0., 5.),
            (
                "noise_reduction.max_attenuation",
                self.max_attenuation,
                -60.,
                0.,
            ),
            ("noise_reduction.release", self.release, 0., 1000.),
        ]
    }

    pub(super) fn valid_live_ranges(&self) -> bool {
        self.ranges()
            .into_iter()
            .all(|(_, value, low, high)| (low..=high).contains(&value))
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct GatingCompressorSettings {
    pub noise_gate_enabled: bool,
    pub noise_gate_threshold: f32,
    pub noise_gate_max_attenuation: f32,
    pub noise_gate_attack: f32,
    pub noise_gate_release: f32,
    pub noise_gate_hold_time: f32,
    pub compressor_enabled: bool,
    pub compressor_threshold: f32,
    pub compressor_ratio: f32,
    pub compressor_pre_gain: f32,
    pub compressor_post_gain: f32,
    pub compressor_attack: f32,
    pub compressor_release: f32,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct BandCompressorSettings {
    pub enabled: bool,
    pub frequency: f32,
    pub width: f32,
    pub max_attenuation: f32,
    pub attack: f32,
    pub release: f32,
    pub threshold: f32,
}
pub(super) const DE_POPPER_FREQUENCY_RANGE: (f32, f32) = (60., 1000.);
pub(super) const DE_ESSER_FREQUENCY_RANGE: (f32, f32) = (1000., 10000.);

impl BandCompressorSettings {
    fn ranges(&self, frequency_range: (f32, f32)) -> [(&'static str, f32, f32, f32); 6] {
        [
            (
                "frequency",
                self.frequency,
                frequency_range.0,
                frequency_range.1,
            ),
            ("width", self.width, 0.25, 20.),
            ("max_attenuation", self.max_attenuation, -60., 0.),
            ("attack", self.attack, 0., 200.),
            ("release", self.release, 20., 1000.),
            ("threshold", self.threshold, -50., 0.),
        ]
    }

    pub(super) fn valid_live_ranges(&self, frequency_range: (f32, f32)) -> bool {
        self.ranges(frequency_range)
            .into_iter()
            .all(|(_, value, low, high)| (low..=high).contains(&value))
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct HardLimiterSettings {
    pub enabled: bool,
    pub attack: f32,
    pub release: f32,
    pub boost: f32,
}
impl HardLimiterSettings {
    fn ranges(&self) -> [(&'static str, f32, f32, f32); 3] {
        [
            ("hard_limiter.boost", self.boost, -20., 20.),
            ("hard_limiter.attack", self.attack, 0., 10.),
            ("hard_limiter.release", self.release, 10., 500.),
        ]
    }

    pub(super) fn valid_live_ranges(&self) -> bool {
        self.ranges()
            .into_iter()
            .all(|(_, value, low, high)| (low..=high).contains(&value))
    }

    fn config(&self) -> NativeLimiterConfig {
        NativeLimiterConfig {
            enabled: self.enabled,
            attack_ms: self.attack,
            release_ms: self.release,
            boost_db: self.boost,
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct BlueVoiceSettings {
    pub high_pass_filter: HighPassSettings,
    pub multi_band_eq: MultiBandEqSettings,
    pub noise_reduction: NoiseReductionSettings,
    pub gating_compressor: GatingCompressorSettings,
    pub de_popper: BandCompressorSettings,
    pub de_esser: BandCompressorSettings,
    pub hard_limiter: HardLimiterSettings,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct VoicePreset {
    pub id: String,
    pub name: String,
    pub settings: BlueVoiceSettings,
}
pub fn presets() -> &'static [VoicePreset] {
    static PRESETS: OnceLock<Vec<VoicePreset>> = OnceLock::new();
    PRESETS.get_or_init(|| {
        let mut presets: Vec<VoicePreset> =
            serde_json::from_str(include_str!("../../assets/bluevoice/pro-x2-presets.json"))
                .expect("bundled recovered voice presets must remain valid");
        // The native noise stage uses fixed recovery for factory presets.
        // Set Logilux's adjustable control to the measured reference value.
        for preset in &mut presets {
            preset.settings.noise_reduction.release = noise::REFERENCE_RELEASE_MS;
        }
        presets
    })
}

fn range(name: &str, value: f32, min: f32, max: f32) -> Result<()> {
    if !value.is_finite() || !(min..=max).contains(&value) {
        return Err(Error::Protocol(format!(
            "Invalid Blue VO!CE {name}: expected {min}..={max}"
        )));
    }
    Ok(())
}

impl GatingCompressorSettings {
    fn gate_ranges(&self) -> [(&'static str, f32, f32, f32); 5] {
        let g = self;
        [
            ("noise_gate_threshold", g.noise_gate_threshold, -80., -6.),
            (
                "noise_gate_max_attenuation",
                g.noise_gate_max_attenuation,
                -60.,
                0.,
            ),
            ("noise_gate_attack", g.noise_gate_attack, 0., 200.),
            ("noise_gate_release", g.noise_gate_release, 50., 1000.),
            ("noise_gate_hold_time", g.noise_gate_hold_time, 0., 200.),
        ]
    }

    fn compressor_ranges(&self) -> [(&'static str, f32, f32, f32); 6] {
        let g = self;
        [
            ("compressor_threshold", g.compressor_threshold, -40., 0.),
            ("compressor_ratio", g.compressor_ratio, 1., 20.),
            ("compressor_pre_gain", g.compressor_pre_gain, -12., 12.),
            ("compressor_post_gain", g.compressor_post_gain, -12., 12.),
            ("compressor_attack", g.compressor_attack, 0., 200.),
            ("compressor_release", g.compressor_release, 50., 1000.),
        ]
    }

    pub(super) fn can_update_live(&self, next: &Self) -> bool {
        self.noise_gate_enabled == next.noise_gate_enabled
            && self.compressor_enabled == next.compressor_enabled
            && (self.noise_gate_enabled || self.gate_ranges() == next.gate_ranges())
            && (self.compressor_enabled || self.compressor_ranges() == next.compressor_ranges())
            && next
                .gate_ranges()
                .into_iter()
                .chain(next.compressor_ranges())
                .all(|(_, value, low, high)| (low..=high).contains(&value))
    }

    /// Validate existing recovered UI ranges, including disabled stages.
    pub fn validate(&self) -> Result<()> {
        for (name, value, low, high) in self
            .gate_ranges()
            .into_iter()
            .chain(self.compressor_ranges())
        {
            range(name, value, low, high)?;
        }
        Ok(())
    }
}

impl BlueVoiceSettings {
    pub(super) fn has_enabled_stages(&self) -> bool {
        self.high_pass_filter.enabled
            || self.multi_band_eq.enabled
            || self.noise_reduction.enabled
            || self.gating_compressor.noise_gate_enabled
            || self.gating_compressor.compressor_enabled
            || self.de_popper.enabled
            || self.de_esser.enabled
            || self.hard_limiter.enabled
    }

    /// Validate recovered UI ranges, including disabled stages. These are not
    /// assertions about the native library's validator or algorithm semantics.
    pub fn validate(&self) -> Result<()> {
        range(
            "high_pass_filter.frequency",
            self.high_pass_filter.frequency,
            20.,
            400.,
        )?;
        let eq = &self.multi_band_eq;
        for ((name, band), (low, high)) in
            ["low_band_filter", "mid_band_filter", "high_band_filter"]
                .into_iter()
                .zip(eq.bands())
                .zip(EQ_FREQUENCY_RANGES)
        {
            range(&format!("{name}.frequency"), band.frequency, low, high)?;
            range(
                &format!("{name}.gain"),
                band.gain,
                EQ_GAIN_RANGE.0,
                EQ_GAIN_RANGE.1,
            )?;
            range(&format!("{name}.q"), band.q, EQ_Q_RANGE.0, EQ_Q_RANGE.1)?;
        }
        for (name, value, low, high) in self.noise_reduction.ranges() {
            range(name, value, low, high)?;
        }
        self.gating_compressor.validate()?;
        for (name, band, frequency_range) in [
            ("de_popper", &self.de_popper, DE_POPPER_FREQUENCY_RANGE),
            ("de_esser", &self.de_esser, DE_ESSER_FREQUENCY_RANGE),
        ] {
            for (field, value, low, high) in band.ranges(frequency_range) {
                range(&format!("{name}.{field}"), value, low, high)?;
            }
        }
        for (name, value, low, high) in self.hard_limiter.ranges() {
            range(name, value, low, high)?;
        }
        Ok(())
    }
}

/// Mono or interleaved stereo 48 kHz processing. Noise reduction adds 1,024 samples of latency and the
/// limiter adds 160 (128 core + 32 adapter). Gate/compressor add 288 together
/// (256 core + 32 adapter), or 160 for one stage. The band cleanup stage adds
/// 160 when either band is enabled. All enabled stages total 1,632 samples
/// (34 ms). Disabled stages add no latency. State persists across caller read
/// boundaries. No device or audio-server I/O occurs.
pub struct BlueVoiceStream {
    high_pass: HighPass,
    equalizers: Vec<VoiceEq>,
    noise: Vec<Option<NoiseReducer>>,
    gating: Option<NativeGatingCompressorStream>,
    multiband: Option<Multiband>,
    limiter: Option<NativeLimiterStream>,
    other_stages_active: bool,
}
impl BlueVoiceStream {
    pub const MAX_LATENCY_MS: usize =
        (noise::BUFFERED_LATENCY + 288 + multiband::BUFFERED_LATENCY + 160).div_ceil(48);
    pub(super) fn update_live(
        &mut self,
        current: &BlueVoiceSettings,
        next: &BlueVoiceSettings,
    ) -> bool {
        let noise_changed = current.noise_reduction != next.noise_reduction;
        if noise_changed && self.noise.iter().any(Option::is_none) {
            return false;
        }
        let gating_changed = current.gating_compressor != next.gating_compressor;
        if gating_changed && self.gating.is_none() {
            return false;
        }
        let bands_changed =
            current.de_popper != next.de_popper || current.de_esser != next.de_esser;
        if bands_changed && self.multiband.is_none() {
            return false;
        }
        let limiter_changed = current.hard_limiter != next.hard_limiter;
        if limiter_changed && self.limiter.is_none() {
            return false;
        }
        if current.high_pass_filter != next.high_pass_filter
            && !self.high_pass.update(&HighPassConfig {
                enabled: next.high_pass_filter.enabled,
                cutoff_hz: next.high_pass_filter.frequency,
            })
        {
            return false;
        }
        if noise_changed {
            for reducer in self.noise.iter_mut().flatten() {
                reducer.update(&next.noise_reduction);
            }
        }
        if gating_changed {
            self.gating
                .as_mut()
                .expect("enabled dynamics checked above")
                .update_parameters(&next.gating_compressor);
        }
        if bands_changed {
            self.multiband
                .as_mut()
                .expect("enabled cleanup bands checked above")
                .update_parameters(
                    [&current.de_popper, &current.de_esser],
                    [&next.de_popper, &next.de_esser],
                );
        }
        if limiter_changed {
            self.limiter
                .as_mut()
                .expect("enabled limiter checked above")
                .update_parameters(&next.hard_limiter.config());
        }
        if current.multi_band_eq != next.multi_band_eq {
            for equalizer in &mut self.equalizers {
                equalizer.retune(&current.multi_band_eq, &next.multi_band_eq);
            }
        }
        true
    }

    pub fn new(rate: f32, settings: &BlueVoiceSettings) -> Result<Self> {
        Self::for_channels(rate, 1, settings)
    }

    pub(super) fn for_channels(
        rate: f32,
        channels: usize,
        settings: &BlueVoiceSettings,
    ) -> Result<Self> {
        settings.validate()?;
        if rate != 48000. || !(1..=2).contains(&channels) {
            return Err(Error::Protocol(
                "Blue VO!CE processing requires 48000 Hz mono/stereo PCM".into(),
            ));
        }
        let s = settings;
        Ok(Self {
            high_pass: HighPass::new(
                rate,
                channels,
                &HighPassConfig {
                    enabled: s.high_pass_filter.enabled,
                    cutoff_hz: s.high_pass_filter.frequency,
                },
            )?,
            equalizers: (0..channels)
                .map(|_| VoiceEq::new(rate, &s.multi_band_eq))
                .collect(),
            noise: (0..channels)
                .map(|_| {
                    s.noise_reduction
                        .enabled
                        .then(|| NoiseReducer::new(rate, &s.noise_reduction))
                })
                .collect(),
            gating: (s.gating_compressor.noise_gate_enabled
                || s.gating_compressor.compressor_enabled)
                .then(|| {
                    NativeGatingCompressorStream::for_channels(rate, channels, &s.gating_compressor)
                })
                .transpose()?,
            multiband: Multiband::new(&s.de_popper, &s.de_esser),
            limiter: s
                .hard_limiter
                .enabled
                .then(|| {
                    NativeLimiterStream::for_channels(rate, channels, &s.hard_limiter.config())
                })
                .transpose()?,
            other_stages_active: s.multi_band_eq.enabled
                || s.noise_reduction.enabled
                || s.gating_compressor.noise_gate_enabled
                || s.gating_compressor.compressor_enabled
                || s.de_popper.enabled
                || s.de_esser.enabled
                || s.hard_limiter.enabled,
        })
    }
    pub fn process(&mut self, samples: &mut [f32]) -> Result<()> {
        let channels = self.equalizers.len();
        // Validate the entire read before mutating PCM or stage history.
        if !samples.len().is_multiple_of(channels) || samples.iter().any(|x| !x.is_finite()) {
            return Err(Error::Protocol(
                "Blue VO!CE PCM has an incomplete frame or non-finite samples".into(),
            ));
        }
        if !self.other_stages_active {
            for frame in samples.chunks_exact_mut(channels) {
                if self.high_pass.process_frame(frame) {
                    for sample in frame {
                        *sample = sample.clamp(-1., 1.);
                    }
                }
            }
            return Ok(());
        }
        for frame in samples.chunks_exact_mut(channels) {
            let muted = [
                frame[0].abs() < HALF_24_BIT_STEP,
                frame
                    .get(1)
                    .is_some_and(|sample| sample.abs() < HALF_24_BIT_STEP),
            ];
            self.high_pass.process_frame(frame);
            let mut values = [0.0; 2];
            for (channel, &sample) in frame.iter().enumerate() {
                let sample = f64::from(sample.clamp(-1., 1.));
                values[channel] = self.noise[channel]
                    .as_mut()
                    .map_or(sample, |stage| stage.sample(sample, muted[channel]));
            }
            // Application-domain bounds protect the linked processors from EQ
            // and other upstream boosts without altering in-range PCM.
            if let Some(stage) = &mut self.gating {
                let mut gated = values.map(|x| x.clamp(-16., 16.) as f32);
                stage.process(&mut gated[..channels])?;
                values = gated.map(f64::from);
            }
            for (channel, value) in values[..channels].iter_mut().enumerate() {
                *value = self.equalizers[channel].sample(*value);
            }
            if let Some(stage) = &mut self.multiband {
                let mut filtered = values.map(|x| x.clamp(-16., 16.) as f32);
                stage.process_frame(&mut filtered[..channels]);
                values = filtered.map(f64::from);
            }
            if let Some(stage) = &mut self.limiter {
                let mut limited = values.map(|x| x.clamp(-16., 16.) as f32);
                stage.process(&mut limited[..channels])?;
                values = limited.map(f64::from);
            }
            for (sample, value) in frame.iter_mut().zip(values) {
                *sample = value.clamp(-1., 1.) as f32;
            }
        }
        Ok(())
    }
}
