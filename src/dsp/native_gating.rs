//! Original gate/compressor reconstructed from measured component behavior.
//!
//! Synthetic captures cover 48 kHz factory configurations and initial bypasses.
//! Warm's logarithm boundary has a documented small numerical difference. This
//! is not a vendor FFI, complete-chain equivalence or live-update implementation.
use super::bluevoice::GatingCompressorSettings;
use crate::error::{Error, Result};

const BLOCK: usize = 32;
const HISTORY: usize = 37;
const SLOTS: usize = 4;
const MAX_INPUT: f32 = 16.0; // Application bound, not a recovered vendor limit.

fn coefficient(ms: f32) -> f32 {
    if ms <= 0.0 {
        return 1.0;
    }
    let exponent = -1.0_f32 / ((1500.0_f32 * ms) / 1000.0_f32);
    1.0 - f64::from(exponent).exp() as f32
}
fn decibels(peak: f32) -> f32 {
    // Round the logarithm before multiplying. The wider logarithm avoids the
    // extra glibc-dependent differences found by the Ubuntu 22.04 comparison.
    (f64::from(peak.max(f32::MIN_POSITIVE)).log10() as f32) * 20.0
}
fn linear(db: f32) -> f32 {
    10.0_f64.powf(f64::from(db * 0.05_f32)) as f32
}
fn peak(samples: &[f32]) -> f32 {
    samples.iter().copied().map(f32::abs).fold(0.0, f32::max)
}
struct Level {
    peaks: [f32; HISTORY],
    write: usize,
    recent: usize,
}
impl Level {
    fn new() -> Self {
        Self {
            peaks: [0.0; HISTORY],
            write: 0,
            recent: 0,
        }
    }
    fn observe(&mut self, value: f32) -> f32 {
        self.peaks[self.write] = value;
        self.write = (self.write + 1) % HISTORY;
        let maximum = self.peaks.iter().copied().fold(0.0_f32, f32::max);
        // Keep physical ring order and separate float32 additions.
        let total = self.peaks.iter().copied().fold(0.0_f32, |a, b| a + b);
        let scaled = maximum * HISTORY as f32;
        if scaled > total * 3.0 {
            self.recent = 2;
        } else if scaled > total * 2.75 {
            self.recent = 4;
        } else if scaled > total * 2.5 {
            self.recent = 8;
        }
        if self.recent == 0 {
            return maximum;
        }
        let count = self.recent.min(HISTORY);
        let mut observed = 0.0_f32;
        for age in 0..count {
            observed = observed.max(self.peaks[(self.write + HISTORY - 1 - age) % HISTORY]);
        }
        self.recent = if count + 1 >= HISTORY { 0 } else { count + 1 };
        observed
    }
}
struct Smooth {
    value: f32,
    up: f32,
    down: f32,
}
impl Smooth {
    fn new(up_ms: f32, down_ms: f32) -> Self {
        Self {
            value: 1.0,
            up: coefficient(up_ms),
            down: coefficient(down_ms),
        }
    }
    fn apply(&mut self, target: f32) -> f32 {
        let k = if target > self.value {
            self.up
        } else {
            self.down
        };
        self.value = (1.0 - k) * self.value + k * target;
        self.value
    }
}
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
/// Use the mono stream adapter for arbitrary reads. Initial configuration is
/// immutable; live parameter/bypass transitions are outside this API.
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

/// Mono arbitrary-read adapter adding 32 frames when either stage is enabled.
///
/// Total signal delay is 288 frames with both stages, 160 with one and zero
/// with neither. A partial input block remains buffered; no tail is invented.
pub struct NativeGatingCompressorStream {
    core: NativeGatingCompressor,
    pending: [f32; BLOCK],
    ready: [f32; BLOCK],
    phase: usize,
}
impl NativeGatingCompressorStream {
    pub fn new(rate: f32, settings: &GatingCompressorSettings) -> Result<Self> {
        Ok(Self {
            core: NativeGatingCompressor::new(rate, 1, settings)?,
            pending: [0.0; BLOCK],
            ready: [0.0; BLOCK],
            phase: 0,
        })
    }
    pub fn process(&mut self, samples: &mut [f32]) -> Result<()> {
        self.core.validate_samples(samples)?;
        if !self.core.enabled() {
            return Ok(());
        }
        for sample in samples {
            let input = *sample;
            *sample = self.ready[self.phase];
            self.pending[self.phase] = input;
            self.phase += 1;
            if self.phase == BLOCK {
                self.core.process_block(&mut self.pending);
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
