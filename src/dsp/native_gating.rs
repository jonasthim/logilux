//! Original gate/compressor reconstructed from measured component behavior.
//!
//! Synthetic captures cover 48 kHz factory configurations and initial bypasses.
//! Warm's logarithm boundary has a documented small numerical difference. This
//! is not a vendor FFI or complete-chain equivalence claim. Enabled scalar updates
//! retain the gate and compressor history.
use super::{
    bluevoice::GatingCompressorSettings,
    dynamics::{BLOCK, Level, Smooth, decibels, linear, peak},
};
use crate::error::{Error, Result};

const SLOTS: usize = 4;
const MAX_INPUT: f32 = 16.0; // Application bound, not a recovered vendor limit.

struct Delay {
    ring: [[f32; BLOCK * 2]; SLOTS],
    slot: usize,
    gain: f32,
}
impl Delay {
    fn new() -> Self {
        Self {
            ring: [[0.0; BLOCK * 2]; SLOTS],
            slot: 0,
            gain: 1.0,
        }
    }
    fn apply(&mut self, samples: &mut [f32], channels: usize, gain: f32) {
        let increment = (gain - self.gain) * (1.0 / BLOCK as f32);
        let mut interpolated = self.gain;
        let delayed = &mut self.ring[self.slot];
        for (frame, values) in samples.chunks_exact_mut(channels).enumerate() {
            for (ch, sample) in values.iter_mut().enumerate() {
                let i = frame * channels + ch;
                let input = *sample;
                *sample = delayed[i] * interpolated;
                delayed[i] = input;
            }
            interpolated += increment;
        }
        self.gain = gain;
        self.slot = (self.slot + 1) % SLOTS;
    }
}
struct Gate {
    threshold: f32,
    floor: f32,
    hold: usize,
    held: f32,
    counter: usize,
    level: Level,
    fast: Smooth,
    slow: Smooth,
    delay: Delay,
}
impl Gate {
    fn new(s: &GatingCompressorSettings) -> Self {
        Self {
            threshold: s.noise_gate_threshold,
            floor: s.noise_gate_max_attenuation,
            hold: ((s.noise_gate_hold_time * 0.001 * 48000.0) / BLOCK as f32) as usize,
            held: 1.0,
            counter: 0,
            level: Level::new(),
            delay: Delay::new(),
            fast: Smooth::new(s.noise_gate_attack, (s.noise_gate_release * 0.05).max(5.0)),
            slow: Smooth::new((s.noise_gate_attack * 20.0).max(5.0), s.noise_gate_release),
        }
    }
    fn update_parameters(&mut self, s: &GatingCompressorSettings) {
        self.threshold = s.noise_gate_threshold;
        self.floor = s.noise_gate_max_attenuation;
        self.hold = ((s.noise_gate_hold_time * 0.001 * 48000.0) / BLOCK as f32) as usize;
        self.fast
            .retune(s.noise_gate_attack, (s.noise_gate_release * 0.05).max(5.0));
        self.slow
            .retune((s.noise_gate_attack * 20.0).max(5.0), s.noise_gate_release);
    }

    fn process(&mut self, samples: &mut [f32], channels: usize) {
        let db = decibels(self.level.observe(peak(samples))).max(-120.0);
        let attenuation = if db < self.threshold {
            let delta = db - self.threshold;
            (delta * 20.0 - delta).max(self.floor)
        } else {
            0.0
        };
        let mut target = linear(attenuation);
        if self.held < target || self.counter >= self.hold {
            self.held = target;
            self.counter = 0;
        } else {
            self.counter += 1;
            target = self.held;
        }
        let gain = self.fast.apply(target).max(self.slow.apply(target));
        self.delay.apply(samples, channels, gain);
    }
}
struct Compressor {
    threshold: f32,
    ratio_factor: f32,
    pre: f32,
    post: f32,
    level: Level,
    fast: Smooth,
    slow: Smooth,
    delay: Delay,
}
impl Compressor {
    fn new(s: &GatingCompressorSettings) -> Self {
        Self {
            threshold: s.compressor_threshold,
            ratio_factor: 1.0 - 1.0 / s.compressor_ratio,
            pre: s.compressor_pre_gain,
            post: s.compressor_post_gain,
            level: Level::new(),
            delay: Delay::new(),
            fast: Smooth::new((s.compressor_release * 0.2).max(5.0), s.compressor_attack),
            slow: Smooth::new(s.compressor_release, (s.compressor_attack * 5.0).max(5.0)),
        }
    }
    fn update_parameters(&mut self, s: &GatingCompressorSettings) {
        self.threshold = s.compressor_threshold;
        self.ratio_factor = 1.0 - 1.0 / s.compressor_ratio;
        self.pre = s.compressor_pre_gain;
        self.post = s.compressor_post_gain;
        self.fast
            .retune((s.compressor_release * 0.2).max(5.0), s.compressor_attack);
        self.slow
            .retune(s.compressor_release, (s.compressor_attack * 5.0).max(5.0));
    }

    fn process(&mut self, samples: &mut [f32], channels: usize) {
        let db = decibels(self.level.observe(peak(samples))) + self.pre;
        let mut attenuation =
            (self.threshold - db).min(0.0) * self.ratio_factor + self.pre + self.post;
        let over = (attenuation + db - 24.0).max(0.0);
        attenuation = (attenuation - over).max(-100.0);
        let target = linear(attenuation);
        let fast = self.fast.apply(target);
        let gain = fast.min(self.slow.apply(fast));
        self.delay.apply(samples, channels, gain);
    }
}

/// Fixed 48 kHz mono/stereo core accepting complete interleaved 32-frame blocks.
///
/// Detection observes the whole current block before producing delayed output.
/// Use the stream adapter for arbitrary reads. The enabled stage layout is
/// fixed for the lifetime of the core.
pub struct NativeGatingCompressor {
    channels: usize,
    gate: Option<Gate>,
    compressor: Option<Compressor>,
}
impl NativeGatingCompressor {
    pub fn new(rate: f32, channels: usize, settings: &GatingCompressorSettings) -> Result<Self> {
        if rate != 48000.0 || !(1..=2).contains(&channels) {
            return Err(Error::Protocol(
                "Gating/compression requires 48000 Hz mono/stereo".into(),
            ));
        }
        settings.validate()?;
        Ok(Self {
            channels,
            gate: settings.noise_gate_enabled.then(|| Gate::new(settings)),
            compressor: settings
                .compressor_enabled
                .then(|| Compressor::new(settings)),
        })
    }
    fn update_parameters(&mut self, settings: &GatingCompressorSettings) {
        if let Some(gate) = &mut self.gate {
            gate.update_parameters(settings);
        }
        if let Some(compressor) = &mut self.compressor {
            compressor.update_parameters(settings);
        }
    }

    fn enabled(&self) -> bool {
        self.gate.is_some() || self.compressor.is_some()
    }
    fn validate_samples(&self, samples: &[f32]) -> Result<()> {
        if samples
            .iter()
            .any(|x| !x.is_finite() || (self.enabled() && x.abs() > MAX_INPUT))
        {
            return Err(Error::Protocol(
                "Gating/compression PCM is non-finite or exceeds amplitude 16".into(),
            ));
        }
        Ok(())
    }
    /// Validate the complete call before mutating PCM or processing history.
    /// Disabled mode preserves every finite input bit, with zero signal delay.
    pub fn process_blocks(&mut self, samples: &mut [f32]) -> Result<()> {
        if !samples.len().is_multiple_of(self.channels * BLOCK) {
            return Err(Error::Protocol(
                "Gating/compression requires complete 32-frame blocks".into(),
            ));
        }
        self.validate_samples(samples)?;
        for block in samples.chunks_exact_mut(self.channels * BLOCK) {
            self.process_block(block);
        }
        Ok(())
    }
    fn process_block(&mut self, block: &mut [f32]) {
        if let Some(gate) = &mut self.gate {
            gate.process(block, self.channels);
        }
        if let Some(compressor) = &mut self.compressor {
            compressor.process(block, self.channels);
        }
    }
    /// Measured signal delay, not the native API's single-stage latency report.
    pub fn latency_frames(&self) -> usize {
        (usize::from(self.gate.is_some()) + usize::from(self.compressor.is_some())) * SLOTS * BLOCK
    }
}

/// Mono/stereo arbitrary-read adapter adding 32 frames when either stage is enabled.
///
/// Total signal delay is 288 frames with both stages, 160 with one and zero
/// with neither. A partial input block remains buffered; no tail is invented.
pub struct NativeGatingCompressorStream {
    core: NativeGatingCompressor,
    pending: [f32; BLOCK * 2],
    ready: [f32; BLOCK * 2],
    phase: usize,
}
impl NativeGatingCompressorStream {
    pub fn new(rate: f32, settings: &GatingCompressorSettings) -> Result<Self> {
        Self::for_channels(rate, 1, settings)
    }

    pub(super) fn for_channels(
        rate: f32,
        channels: usize,
        settings: &GatingCompressorSettings,
    ) -> Result<Self> {
        Ok(Self {
            core: NativeGatingCompressor::new(rate, channels, settings)?,
            pending: [0.0; BLOCK * 2],
            ready: [0.0; BLOCK * 2],
            phase: 0,
        })
    }

    /// Update validated scalar settings for the enabled stages without
    /// discarding detector state or delayed PCM.
    pub(super) fn update_parameters(&mut self, settings: &GatingCompressorSettings) {
        self.core.update_parameters(settings);
    }

    pub fn process(&mut self, samples: &mut [f32]) -> Result<()> {
        let channels = self.core.channels;
        if !samples.len().is_multiple_of(channels) {
            return Err(Error::Protocol("Incomplete microphone frame".into()));
        }
        self.core.validate_samples(samples)?;
        if !self.core.enabled() {
            return Ok(());
        }
        let block = BLOCK * channels;
        for frame in samples.chunks_exact_mut(channels) {
            let end = self.phase + channels;
            self.pending[self.phase..end].copy_from_slice(frame);
            frame.copy_from_slice(&self.ready[self.phase..end]);
            self.phase = end;
            if self.phase == block {
                self.core.process_block(&mut self.pending[..block]);
                self.ready = self.pending;
                self.phase = 0;
            }
        }
        Ok(())
    }

    pub fn buffering_latency_frames(&self) -> usize {
        if self.core.enabled() { BLOCK } else { 0 }
    }
    pub fn latency_frames(&self) -> usize {
        self.core.latency_frames() + self.buffering_latency_frames()
    }
}
