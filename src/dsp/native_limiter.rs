//! Source-reconstructed linked limiter with independent native synthetic goldens.
//!
//! Captured bit equality covers fresh default 48 kHz stereo instances. Mono is
//! the same channel-independent ring with one shared peak/gain. Other parameter
//! values follow recovered formulas, without a native equality claim. There is
//! no vendor FFI, metering or resampling here. Enabled scalar updates retain
//! the limiter and stream history.
use crate::error::{Error, Result};

const SUBBLOCK: usize = 32;
const HISTORY: usize = 37;
const DELAY_SLOTS: usize = 4;
// An application input bound, not a recovered vendor limit. It accepts the
// independent ±2 overload fixtures and keeps all supported boost/peak math finite.
const MAX_INPUT_ABS: f32 = 16.0;

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize, PartialEq)]
pub struct NativeLimiterConfig {
    pub enabled: bool,
    pub attack_ms: f32,
    pub release_ms: f32,
    pub boost_db: f32,
}

impl Default for NativeLimiterConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            attack_ms: 5.0,
            release_ms: 250.0,
            boost_db: 0.0,
        }
    }
}

// Native RVA 0x39fb0. Float32 argument construction precedes the exponential;
// rounding the double exponential to f32 matches all six default coefficients.
// Other libm/parameter combinations are not covered by the captured bit claim.
fn coefficient(time_ms: f32) -> f32 {
    if time_ms <= 0.0 {
        return 1.0;
    }
    let denominator = (1500.0_f32 * time_ms) / 1000.0_f32;
    let exponent = -1.0_f32 / denominator;
    1.0_f32 - (f64::from(exponent).exp() as f32)
}

#[derive(Clone, Copy)]
struct Envelope {
    value: f32,
    compare: f32,
    attack: f32,
    release: f32,
}

impl Envelope {
    fn new(compare: f32, attack_ms: f32, release_ms: f32) -> Self {
        Self {
            value: 1.0,
            compare,
            attack: coefficient(attack_ms),
            release: coefficient(release_ms),
        }
    }

    fn retune(&mut self, attack_ms: f32, release_ms: f32) {
        self.attack = coefficient(attack_ms);
        self.release = coefficient(release_ms);
    }

    fn update(&mut self, target: f32) {
        // RVA 0x3a417: strict >, separate float32 multiply/add. Factoring into
        // previous + alpha*(target-previous), or FMA, changes native output bits.
        let alpha = if self.value * self.compare > target {
            self.attack
        } else {
            self.release
        };
        let retained = (1.0_f32 - alpha) * self.value;
        let incoming = alpha * target;
        self.value = retained + incoming;
    }
}

/// A 48 kHz mono/stereo core accepting interleaved full 32-frame subblocks.
///
/// The detector reads the entire current subblock before producing its output,
/// so this API is blockwise noncausal. The native audio ring delays by 128 frames;
/// arbitrary sample reads require the explicitly buffered [`NativeLimiterStream`].
pub struct NativeLimiter {
    enabled: bool,
    channels: usize,
    target_boost: f32,
    boost: f32,
    previous_gain: f32,
    fast: Envelope,
    slow: Envelope,
    lookahead: Envelope,
    history: [f32; HISTORY],
    write: usize,
    span: usize,
    ring: [[[f32; SUBBLOCK]; 2]; DELAY_SLOTS],
    slot: usize,
}

impl NativeLimiter {
    pub fn new(rate: f32, channels: usize, config: &NativeLimiterConfig) -> Result<Self> {
        if rate != 48000.0
            || !(1..=2).contains(&channels)
            || !config.attack_ms.is_finite()
            || !(0.0..=10.0).contains(&config.attack_ms)
            || !config.release_ms.is_finite()
            || !(10.0..=500.0).contains(&config.release_ms)
            || !config.boost_db.is_finite()
            || !(-20.0..=20.0).contains(&config.boost_db)
        {
            return Err(Error::Protocol(
                "Invalid native limiter rate, channels or parameters".into(),
            ));
        }
        Ok(Self {
            enabled: config.enabled,
            channels,
            // RVA 0x39c80: float32 dB*0.05 precedes float pow(10, exponent).
            target_boost: 10.0_f32.powf(config.boost_db * 0.05_f32),
            boost: 1.0,
            previous_gain: 1.0,
            fast: Envelope::new(1.0, config.attack_ms, config.release_ms * 0.2_f32),
            slow: Envelope::new(
                f32::from_bits(0x3f642905),
                config.attack_ms * 5.0_f32,
                config.release_ms,
            ),
            // Core setup computes this using 16 slots before the wrapper changes
            // the audio ring to four. It must not be recomputed from DELAY_SLOTS.
            lookahead: Envelope::new(1.0, (16.0_f32 / 1500.0_f32) * 355.0_f32, 0.5),
            history: [0.0; HISTORY],
            write: 0,
            span: 0,
            ring: [[[0.0; SUBBLOCK]; 2]; DELAY_SLOTS],
            slot: 0,
        })
    }

    fn update_parameters(&mut self, config: &NativeLimiterConfig) {
        self.target_boost = 10.0_f32.powf(config.boost_db * 0.05_f32);
        self.fast
            .retune(config.attack_ms, config.release_ms * 0.2_f32);
        self.slow
            .retune(config.attack_ms * 5.0_f32, config.release_ms);
    }

    fn validate_samples(&self, samples: &[f32]) -> Result<()> {
        if samples
            .iter()
            .any(|x| !x.is_finite() || (self.enabled && x.abs() > MAX_INPUT_ABS))
        {
            return Err(Error::Protocol(
                "Native limiter PCM is non-finite or exceeds amplitude 16".into(),
            ));
        }
        Ok(())
    }

    /// Validate the complete call before mutating PCM or detector/ring state.
    /// Disabled mode preserves every finite input bit, with zero latency.
    pub fn process_blocks(&mut self, samples: &mut [f32]) -> Result<()> {
        if !samples.len().is_multiple_of(self.channels * SUBBLOCK) {
            return Err(Error::Protocol(
                "Native limiter requires full interleaved 32-frame subblocks".into(),
            ));
        }
        self.validate_samples(samples)?;
        if !self.enabled {
            return Ok(());
        }
        for block in samples.chunks_exact_mut(self.channels * SUBBLOCK) {
            self.process_subblock(block);
        }
        Ok(())
    }

    pub fn latency_frames(&self) -> usize {
        if self.enabled {
            DELAY_SLOTS * SUBBLOCK
        } else {
            0
        }
    }

    fn recent_peak(&self, count: usize) -> f32 {
        let mut maximum = 0.0_f32;
        for n in 0..count {
            maximum = maximum.max(self.history[(self.write + HISTORY - 1 - n) % HISTORY]);
        }
        maximum
    }

    fn insert_peak(&mut self, peak: f32) -> f32 {
        // RVA 0x39e30: sum ascending physical history, not chronological order.
        self.history[self.write] = peak;
        self.write = (self.write + 1) % HISTORY;
        let mut maximum = 0.0_f32;
        let mut sum = 0.0_f32;
        for &value in &self.history {
            maximum = maximum.max(value);
            sum += value;
        }
        let scaled_peak = HISTORY as f32 * maximum;
        if f64::from(scaled_peak) > f64::from(sum) * 3.0_f64 {
            self.span = 2;
        } else if scaled_peak > sum * 2.75_f32 {
            self.span = 4;
        } else if scaled_peak > sum * 2.5_f32 {
            self.span = 8;
        }
        if self.span == 0 {
            return maximum;
        }
        self.span = self.span.min(HISTORY);
        let detected = self.recent_peak(self.span);
        self.span = if self.span + 1 >= HISTORY {
            0
        } else {
            self.span + 1
        };
        detected
    }

    fn process_subblock(&mut self, samples: &mut [f32]) {
        let current = samples.iter().fold(0.0_f32, |peak, x| peak.max(x.abs()));
        let detected = self.insert_peak(current);
        let drive = self.target_boost * f32::from_bits(0x3d064869);
        let retained_boost = self.boost * f32::from_bits(0x3f779b79);
        let boost_next = drive + retained_boost;
        let peak = (detected * boost_next).max(f32::from_bits(0x38000100));
        let request = (0.8_f32 / peak).min(1.0);
        self.fast.update(request);
        self.slow.update(request);
        let lookahead_request = 1.0_f32 / (self.recent_peak(DELAY_SLOTS + 1) * boost_next).max(1.0);
        self.lookahead.update(lookahead_request);
        let gain = self
            .lookahead
            .value
            .min(self.fast.value.min(self.slow.value));
        let first_gain = self.previous_gain * boost_next;
        let next_scaled = gain * boost_next;
        let previous_scaled = self.previous_gain * self.boost;
        let delta = (next_scaled - previous_scaled) * (1.0_f32 / SUBBLOCK as f32);
        for channel in 0..self.channels {
            let mut interpolated = first_gain;
            for n in 0..SUBBLOCK {
                let index = n * self.channels + channel;
                let input = samples[index];
                let output = self.ring[self.slot][channel][n] * interpolated;
                interpolated += delta;
                self.ring[self.slot][channel][n] = input;
                // Native final clamp is a separate API-block pass. For the
                // in-place ring and finite inputs it commutes with later chunks.
                samples[index] = output.clamp(-1.0, 1.0);
            }
        }
        self.previous_gain = gain;
        self.boost = boost_next;
        self.slot = (self.slot + 1) % DELAY_SLOTS;
    }
}

/// Mono/stereo arbitrary-read adapter adding an explicit 32-frame transport buffer.
///
/// Enabled latency is 160 frames (128 native ring + 32 transport). Each complete
/// input subblock is detected before its output is available. The final partial
/// block remains buffered; this API does not invent a tail flush or zero-pad it.
/// Disabled processing bypasses both the core and buffer without changing bits.
pub struct NativeLimiterStream {
    core: NativeLimiter,
    pending: [f32; SUBBLOCK * 2],
    ready: [f32; SUBBLOCK * 2],
    phase: usize,
}
impl NativeLimiterStream {
    pub fn new(rate: f32, config: &NativeLimiterConfig) -> Result<Self> {
        Self::for_channels(rate, 1, config)
    }

    pub(super) fn for_channels(
        rate: f32,
        channels: usize,
        config: &NativeLimiterConfig,
    ) -> Result<Self> {
        Ok(Self {
            core: NativeLimiter::new(rate, channels, config)?,
            pending: [0.0; SUBBLOCK * 2],
            ready: [0.0; SUBBLOCK * 2],
            phase: 0,
        })
    }

    /// Update the enabled limiter's validated scalar settings while preserving
    /// the detector, gain envelopes, delay ring and partial stream block.
    pub(super) fn update_parameters(&mut self, config: &NativeLimiterConfig) {
        self.core.update_parameters(config);
    }

    pub fn process(&mut self, samples: &mut [f32]) -> Result<()> {
        let channels = self.core.channels;
        if !samples.len().is_multiple_of(channels) {
            return Err(Error::Protocol("Incomplete microphone frame".into()));
        }
        self.core.validate_samples(samples)?;
        if !self.core.enabled {
            return Ok(());
        }
        let block = SUBBLOCK * channels;
        for frame in samples.chunks_exact_mut(channels) {
            let end = self.phase + channels;
            self.pending[self.phase..end].copy_from_slice(frame);
            frame.copy_from_slice(&self.ready[self.phase..end]);
            self.phase = end;
            if self.phase == block {
                self.core.process_subblock(&mut self.pending[..block]);
                self.ready = self.pending;
                self.phase = 0;
            }
        }
        Ok(())
    }

    pub fn buffering_latency_frames(&self) -> usize {
        if self.core.enabled { SUBBLOCK } else { 0 }
    }

    pub fn latency_frames(&self) -> usize {
        self.core.latency_frames() + self.buffering_latency_frames()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn live_update_keeps_detector_and_partial_stream_history() {
        let mut limiter =
            NativeLimiterStream::for_channels(48000., 2, &NativeLimiterConfig::default()).unwrap();
        let mut pcm = (0..4097)
            .flat_map(|frame| {
                let left = 1.8 * (frame as f32 * 0.13).sin();
                [left, 0.12]
            })
            .collect::<Vec<_>>();
        limiter.process(&mut pcm).unwrap();
        let history = limiter.core.history;
        let ring = limiter.core.ring;
        let detector = (limiter.core.write, limiter.core.span, limiter.core.slot);
        let gains = (
            limiter.core.fast.value,
            limiter.core.slow.value,
            limiter.core.lookahead.value,
            limiter.core.previous_gain,
            limiter.core.boost,
        );
        let buffered = (limiter.pending, limiter.ready, limiter.phase);
        let lookahead = (
            limiter.core.lookahead.attack,
            limiter.core.lookahead.release,
        );
        let config = NativeLimiterConfig {
            attack_ms: 1.,
            release_ms: 60.,
            boost_db: 12.,
            ..Default::default()
        };
        limiter.update_parameters(&config);
        assert_eq!(limiter.core.history, history);
        assert_eq!(limiter.core.ring, ring);
        assert_eq!(
            (limiter.core.write, limiter.core.span, limiter.core.slot),
            detector
        );
        assert_eq!(
            (
                limiter.core.fast.value,
                limiter.core.slow.value,
                limiter.core.lookahead.value,
                limiter.core.previous_gain,
                limiter.core.boost,
            ),
            gains
        );
        assert_eq!((limiter.pending, limiter.ready, limiter.phase), buffered);
        assert_eq!(
            (
                limiter.core.lookahead.attack,
                limiter.core.lookahead.release
            ),
            lookahead
        );
        assert_eq!(limiter.core.fast.attack, coefficient(1.));
        assert_eq!(limiter.core.fast.release, coefficient(60. * 0.2));
        assert_eq!(limiter.core.slow.attack, coefficient(5.));
        assert_eq!(limiter.core.slow.release, coefficient(60.));
        assert_eq!(limiter.core.target_boost, 10.0_f32.powf(12. * 0.05));
    }
}
