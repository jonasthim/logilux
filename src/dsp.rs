//! Rust audio processing with captured component comparisons for high-pass, gating/compression and default limiting.
pub mod bluevoice;
pub mod character;
#[doc(hidden)]
pub mod direct_meter;
mod dynamics;
mod highpass;
pub mod native_gating;
pub mod native_limiter;
pub mod pipewire;
mod smooth_eq;
use crate::error::{Error, Result};
pub use highpass::{HighPass, HighPassConfig};
pub use smooth_eq::SmoothEqualizer;
pub const FREQUENCIES: [f64; 10] = [
    31.25, 62.5, 125., 250., 500., 1000., 2000., 4000., 8000., 16000.,
];
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize, PartialEq)]
pub struct VoiceConfig {
    #[serde(default, skip_serializing_if = "character::CharacterVoice::is_off")]
    pub character: character::CharacterVoice,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blue_voice: Option<bluevoice::BlueVoiceSettings>,
    #[serde(default, skip_serializing_if = "HighPassConfig::is_legacy_default")]
    pub high_pass: HighPassConfig,
    pub eq: [f32; 10],
    pub gate_db: f32,
    pub threshold_db: f32,
    pub ratio: f32,
    pub bypass: bool,
}
impl Default for VoiceConfig {
    fn default() -> Self {
        Self {
            character: character::CharacterVoice::Off,
            blue_voice: None,
            high_pass: HighPassConfig::default(),
            eq: [0.; 10],
            gate_db: -50.,
            threshold_db: -18.,
            ratio: 3.,
            bypass: false,
        }
    }
}
impl VoiceConfig {
    fn can_update_live(&self, next: &Self) -> bool {
        if self == next {
            return true;
        }
        if self.bypass || next.bypass {
            return false;
        }
        let mut compatible = self.clone();
        match (&mut compatible.blue_voice, &next.blue_voice) {
            (Some(previous), Some(desired)) => {
                if (20. ..=400.).contains(&desired.high_pass_filter.frequency) {
                    previous.high_pass_filter = desired.high_pass_filter.clone();
                }
                if previous.noise_reduction.enabled
                    && desired.noise_reduction.enabled
                    && desired.noise_reduction.valid_live_ranges()
                {
                    previous.noise_reduction = desired.noise_reduction.clone();
                }
                if previous
                    .gating_compressor
                    .can_update_live(&desired.gating_compressor)
                {
                    previous.gating_compressor = desired.gating_compressor.clone();
                }
                if previous.de_popper.enabled
                    && desired.de_popper.enabled
                    && desired
                        .de_popper
                        .valid_live_ranges(bluevoice::DE_POPPER_FREQUENCY_RANGE)
                {
                    previous.de_popper = desired.de_popper.clone();
                }
                if previous.de_esser.enabled
                    && desired.de_esser.enabled
                    && desired
                        .de_esser
                        .valid_live_ranges(bluevoice::DE_ESSER_FREQUENCY_RANGE)
                {
                    previous.de_esser = desired.de_esser.clone();
                }
                if previous.hard_limiter.enabled
                    && desired.hard_limiter.enabled
                    && desired.hard_limiter.valid_live_ranges()
                {
                    previous.hard_limiter = desired.hard_limiter.clone();
                }
                if previous.multi_band_eq.enabled
                    && desired.multi_band_eq.enabled
                    && desired.multi_band_eq.valid_live_ranges()
                {
                    previous.multi_band_eq = desired.multi_band_eq.clone();
                }
            }
            (None, None) => {
                if (20. ..=400.).contains(&next.high_pass.cutoff_hz) {
                    compatible.high_pass = next.high_pass.clone();
                }
            }
            _ => return false,
        }
        compatible == *next
    }

    pub(crate) fn applied_character(&self) -> character::CharacterVoice {
        if self.bypass {
            character::CharacterVoice::Off
        } else {
            self.character
        }
    }

    /// A legacy profile without Blue VO!CE settings still uses legacy DSP.
    pub fn effects_bypassed(&self) -> bool {
        self.bypass
            || (self.character.is_off()
                && self
                    .blue_voice
                    .as_ref()
                    .is_some_and(|settings| !settings.has_enabled_stages()))
    }
}
pub struct VoiceStream {
    config: VoiceConfig,
    applied_character: character::CharacterVoice,
    characters: Vec<character::CharacterProcessor>,
    blue_voice: Option<bluevoice::BlueVoiceStream>,
    high_pass: HighPass,
    equalizer: Equalizer,
    dynamics: Vec<VoiceProcessor>,
}
impl VoiceStream {
    pub fn new(config: &VoiceConfig) -> Result<Self> {
        Self::for_channels(config, 1)
    }

    pub fn for_channels(config: &VoiceConfig, channels: usize) -> Result<Self> {
        if !(1..=2).contains(&channels) {
            return Err(Error::Protocol(
                "Voice processing requires mono or stereo PCM".into(),
            ));
        }
        Ok(Self {
            config: config.clone(),
            applied_character: config.applied_character(),
            characters: (0..channels)
                .map(|_| character::CharacterProcessor::new(config.character))
                .collect(),
            blue_voice: config
                .blue_voice
                .as_ref()
                .map(|settings| {
                    bluevoice::BlueVoiceStream::for_channels(48000., channels, settings)
                })
                .transpose()?,
            high_pass: HighPass::new(48000., channels, &config.high_pass)?,
            equalizer: Equalizer::new(48000., channels, config.eq)?,
            dynamics: (0..channels)
                .map(|_| {
                    VoiceProcessor::new(
                        48000.,
                        f64::from(config.gate_db),
                        f64::from(config.threshold_db),
                        f64::from(config.ratio),
                    )
                })
                .collect::<Result<_>>()?,
        })
    }

    /// Update compatible cleanup controls without rebuilding the
    /// processor or losing its noise estimator and filter history.
    pub fn update_live(&mut self, config: &VoiceConfig) -> bool {
        if self.config == *config {
            return true;
        }
        if !self.config.can_update_live(config) {
            return false;
        }
        let updated = match (
            &self.config.blue_voice,
            &config.blue_voice,
            &mut self.blue_voice,
        ) {
            (Some(previous), Some(next), Some(processor)) => processor.update_live(previous, next),
            (None, None, None) => self.high_pass.update(&config.high_pass),
            _ => false,
        };
        if !updated {
            return false;
        }
        self.config = config.clone();
        true
    }

    pub(crate) fn update_compatible(&mut self, other: &Self) -> bool {
        self.update_live(&other.config)
    }

    pub(crate) fn effects_bypassed(&self) -> bool {
        self.config.effects_bypassed()
    }

    pub(crate) fn applied_character(&self) -> character::CharacterVoice {
        self.applied_character
    }

    pub fn process_pcm(&mut self, data: &[u8]) -> Result<Vec<u8>> {
        if !data.len().is_multiple_of(4) {
            return Err(Error::Protocol("Float PCM frame is incomplete".into()));
        }
        let mut input: Vec<f32> = data
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| f32::from_le_bytes(*b))
            .collect();
        self.process_samples(&mut input)?;
        Ok(input.into_iter().flat_map(f32::to_le_bytes).collect())
    }

    /// Process interleaved mono or stereo 48 kHz float PCM in place.
    pub fn process_samples(&mut self, samples: &mut [f32]) -> Result<()> {
        let channels = self.characters.len();
        if !samples.len().is_multiple_of(channels) {
            return Err(Error::Protocol("Voice PCM frame is incomplete".into()));
        }
        if samples.iter().any(|v| !v.is_finite()) {
            return Err(Error::Protocol("PCM contains non-finite samples".into()));
        }
        if self.config.bypass {
            return Ok(());
        }
        let legacy = self.blue_voice.is_none();
        if let Some(processor) = &mut self.blue_voice {
            processor.process(samples)?;
        } else {
            self.high_pass.process(samples)?;
            self.equalizer.process_in_place(samples)?;
        }
        if channels == 1 {
            if legacy {
                self.dynamics[0].process(samples)?;
            }
            return self.characters[0].process(samples);
        }
        let mut planar = [0.0; 64];
        for block in samples.chunks_mut(planar.len() * channels) {
            for channel in 0..channels {
                let plane = &mut planar[..block.len() / channels];
                for (destination, &sample) in plane
                    .iter_mut()
                    .zip(block[channel..].iter().step_by(channels))
                {
                    *destination = sample;
                }
                if legacy {
                    self.dynamics[channel].process(plane)?;
                }
                self.characters[channel].process(plane)?;
                for (destination, &sample) in block[channel..]
                    .iter_mut()
                    .step_by(channels)
                    .zip(plane.iter())
                {
                    *destination = sample;
                }
            }
        }
        Ok(())
    }
}
#[derive(Clone, Copy)]
pub(crate) struct Biquad {
    b: [f64; 3],
    a: [f64; 2],
}
impl Biquad {
    pub(crate) fn normalized(b: [f64; 3], a: [f64; 3]) -> Self {
        Self {
            b: b.map(|value| value / a[0]),
            a: [a[1] / a[0], a[2] / a[0]],
        }
    }

    fn peaking(rate: f64, frequency: f64, gain: f64) -> Self {
        Self::peaking_q(rate, frequency, gain, 1.)
    }

    pub(crate) fn peaking_q(rate: f64, frequency: f64, gain: f64, q: f64) -> Self {
        let a = 10f64.powf(gain / 40.);
        let w = std::f64::consts::TAU * frequency / rate;
        let alpha = w.sin() / (2. * q);
        let a0 = 1. + alpha / a;
        Self {
            b: [
                (1. + alpha * a) / a0,
                -2. * w.cos() / a0,
                (1. - alpha * a) / a0,
            ],
            a: [-2. * w.cos() / a0, (1. - alpha / a) / a0],
        }
    }
    pub(crate) fn sample(self, x: f64, state: &mut [f64; 2]) -> f64 {
        let y = self.b[0] * x + state[0];
        state[0] = self.b[1] * x - self.a[0] * y + state[1];
        state[1] = self.b[2] * x - self.a[1] * y;
        y
    }
}
pub struct Equalizer {
    channels: usize,
    filters: [Biquad; 10],
    state: Vec<[[f64; 2]; 10]>,
    bypass: bool,
}
impl Equalizer {
    pub fn supports_rate(rate: f64) -> bool {
        (8000.0..=192000.0).contains(&rate)
    }

    pub fn new(rate: f64, channels: usize, gains: [f32; 10]) -> Result<Self> {
        if !Self::supports_rate(rate) || !(1..=8).contains(&channels) || !Self::valid_gains(&gains)
        {
            return Err(Error::Protocol(
                "Invalid equalizer sample rate, channels or gains".into(),
            ));
        }
        Ok(Self {
            channels,
            filters: Self::filters(rate, gains),
            state: vec![[[0.; 2]; 10]; channels],
            bypass: false,
        })
    }

    fn valid_gains(gains: &[f32; 10]) -> bool {
        gains.iter().all(|gain| (-12.0..=12.0).contains(gain))
    }

    fn filters(rate: f64, gains: [f32; 10]) -> [Biquad; 10] {
        std::array::from_fn(|i| {
            let frequency = FREQUENCIES[i];
            if frequency >= rate / 2.0 {
                // This band has no representable centre at the current rate.
                return Biquad {
                    b: [1., 0., 0.],
                    a: [0.; 2],
                };
            }
            Biquad::peaking(rate, frequency, f64::from(gains[i]))
        })
    }

    fn prepare_curve(&mut self, rate: f64, gains: [f32; 10]) {
        self.filters = Self::filters(rate, gains);
        self.set_bypass(gains == [0.; 10]);
    }
    pub fn process(&mut self, input: &[f32], output: &mut [f32]) -> Result<()> {
        if input.len() != output.len()
            || !input.len().is_multiple_of(self.channels)
            || input.iter().any(|v| !v.is_finite())
        {
            return Err(Error::Protocol(
                "Audio block is malformed or contains non-finite samples".into(),
            ));
        }
        if self.bypass {
            output.copy_from_slice(input);
            return Ok(());
        }
        for (i, (sample, out)) in input.iter().zip(output.iter_mut()).enumerate() {
            *out = self.sample(i, *sample);
        }
        Ok(())
    }
    pub fn process_in_place(&mut self, samples: &mut [f32]) -> Result<()> {
        if !samples.len().is_multiple_of(self.channels) || samples.iter().any(|v| !v.is_finite()) {
            return Err(Error::Protocol(
                "Audio block is malformed or contains non-finite samples".into(),
            ));
        }
        if !self.bypass {
            for (i, sample) in samples.iter_mut().enumerate() {
                *sample = self.sample(i, *sample);
            }
        }
        Ok(())
    }

    fn sample(&mut self, i: usize, input: f32) -> f32 {
        if self.bypass {
            return input;
        }
        let mut x = f64::from(input);
        for (filter, state) in self
            .filters
            .iter()
            .zip(self.state[i % self.channels].iter_mut())
        {
            x = filter.sample(x, state);
        }
        x.clamp(-1., 1.) as f32
    }
    pub fn set_bypass(&mut self, bypass: bool) {
        self.bypass = bypass;
        self.state.fill([[0.; 2]; 10]);
    }
}
pub struct VoiceProcessor {
    gate: f64,
    threshold_db: f64,
    ratio: f64,
    envelope: f64,
    attack: f64,
    release: f64,
}
impl VoiceProcessor {
    pub fn new(rate: f64, gate_db: f64, threshold_db: f64, ratio: f64) -> Result<Self> {
        if !rate.is_finite()
            || !(8000.0..=192000.0).contains(&rate)
            || !(-90.0..=0.0).contains(&gate_db)
            || !(-60.0..=0.0).contains(&threshold_db)
            || !(1.0..=20.0).contains(&ratio)
        {
            return Err(Error::Protocol(
                "Invalid voice processor configuration".into(),
            ));
        }
        Ok(Self {
            gate: 10f64.powf(gate_db / 20.),
            threshold_db,
            ratio,
            envelope: 0.,
            attack: (-1. / (rate * 0.001)).exp(),
            release: (-1. / (rate * 0.080)).exp(),
        })
    }
    pub fn process(&mut self, samples: &mut [f32]) -> Result<()> {
        if samples.iter().any(|v| !v.is_finite()) {
            return Err(Error::Protocol(
                "Voice block contains non-finite samples".into(),
            ));
        }
        for sample in samples {
            let amplitude = f64::from(sample.abs());
            let coefficient = if amplitude > self.envelope {
                self.attack
            } else {
                self.release
            };
            self.envelope = coefficient * self.envelope + (1. - coefficient) * amplitude;
            if self.envelope < self.gate {
                *sample = 0.;
                continue;
            }
            let level = 20. * self.envelope.max(1e-12).log10();
            let reduction = if level > self.threshold_db {
                (self.threshold_db + (level - self.threshold_db) / self.ratio) - level
            } else {
                0.
            };
            *sample = (f64::from(*sample) * 10f64.powf(reduction / 20.)) as f32;
        }
        Ok(())
    }
}
