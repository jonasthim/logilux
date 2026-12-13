//! Rust audio processing with captured component comparisons for high-pass, gating/compression and default limiting.
pub mod bluevoice;
pub mod character;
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
pub struct VoiceStream {
    character: character::CharacterProcessor,
    blue_voice: Option<bluevoice::BlueVoiceStream>,
    high_pass: HighPass,
    equalizer: Equalizer,
    dynamics: VoiceProcessor,
    bypass: bool,
}
impl VoiceStream {
    pub fn new(config: &VoiceConfig) -> Result<Self> {
        Ok(Self {
            character: character::CharacterProcessor::new(config.character),
            blue_voice: config
                .blue_voice
                .as_ref()
                .map(|settings| bluevoice::BlueVoiceStream::new(48000., settings))
                .transpose()?,
            high_pass: HighPass::new(48000., 1, &config.high_pass)?,
            equalizer: Equalizer::new(48000., 1, config.eq)?,
            dynamics: VoiceProcessor::new(
                48000.,
                f64::from(config.gate_db),
                f64::from(config.threshold_db),
                f64::from(config.ratio),
            )?,
            bypass: config.bypass,
        })
    }
    pub(crate) fn effects_bypassed(&self) -> bool {
        self.bypass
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

    /// Process mono 48 kHz float samples in place, using the same DSP as the
    /// byte-stream transport.
    pub fn process_samples(&mut self, samples: &mut [f32]) -> Result<()> {
        if samples.iter().any(|v| !v.is_finite()) {
            return Err(Error::Protocol("PCM contains non-finite samples".into()));
        }
        if self.bypass {
            return Ok(());
        }
        if let Some(processor) = &mut self.blue_voice {
            processor.process(samples)?;
            return self.character.process(samples);
        }
        self.high_pass.process(samples)?;
        self.equalizer.process_in_place(samples)?;
        self.dynamics.process(samples)?;
        self.character.process(samples)
    }
}
#[derive(Clone, Copy)]
struct Biquad {
    b: [f64; 3],
    a: [f64; 2],
}
impl Biquad {
    fn peaking(rate: f64, frequency: f64, gain: f64) -> Self {
        let a = 10f64.powf(gain / 40.);
        let w = std::f64::consts::TAU * frequency / rate;
        let alpha = w.sin() / 2.;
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
    fn sample(self, x: f64, state: &mut [f64; 2]) -> f64 {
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
    pub fn new(rate: f64, channels: usize, gains: [f32; 10]) -> Result<Self> {
        if !rate.is_finite()
            || !(44100.0..=192000.0).contains(&rate)
            || !(1..=8).contains(&channels)
            || !Self::valid_gains(&gains)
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
        std::array::from_fn(|i| Biquad::peaking(rate, FREQUENCIES[i], f64::from(gains[i])))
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
