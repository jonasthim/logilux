//! First-order high-pass reconstructed from native coefficients and synthetic PCM.
//! Exact captured comparison is scoped to fresh 48 kHz/stereo/60 Hz instances.
use crate::error::{Error, Result};

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize, PartialEq)]
pub struct HighPassConfig {
    pub enabled: bool,
    pub cutoff_hz: f32,
}
impl HighPassConfig {
    // Keep near-limit legacy profiles from growing merely by opening/exporting.
    // Disabled nondefault cutoffs must remain serialized.
    pub(super) fn is_legacy_default(&self) -> bool {
        self == &Self::default()
    }
}
impl Default for HighPassConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            cutoff_hz: 60.,
        }
    }
}

pub struct HighPass {
    enabled: bool,
    rate: f32,
    cutoff_hz: f32,
    target_cutoff_hz: f32,
    mix: f32,
    block_goal: f32,
    mix_decay: f32,
    b0: f32,
    b1: f32,
    feedback: f32,
    state: Vec<f32>,
    frames_in_block: usize,
}
impl HighPass {
    pub fn new(rate: f32, channels: usize, config: &HighPassConfig) -> Result<Self> {
        if !matches!(rate, 44100. | 48000.)
            || !(1..=8).contains(&channels)
            || !config.cutoff_hz.is_finite()
            || !(20.0..=400.0).contains(&config.cutoff_hz)
        {
            return Err(Error::Protocol(
                "Invalid high-pass sample rate, channels or cutoff".into(),
            ));
        }
        let (b0, b1, feedback) = Self::coefficients(rate, config.cutoff_hz);
        let mix = if config.enabled { 1. } else { 0. };
        Ok(Self {
            enabled: config.enabled,
            rate,
            cutoff_hz: config.cutoff_hz,
            target_cutoff_hz: config.cutoff_hz,
            mix,
            block_goal: mix,
            // Default 50 ms transition reaches a -100 dB residual.
            mix_decay: 10_f64.powf(-5. / (0.05 * f64::from(rate))) as f32,
            b0,
            b1,
            feedback,
            state: vec![0.; channels],
            frames_in_block: 0,
        })
    }

    fn coefficients(rate: f32, cutoff_hz: f32) -> (f32, f32, f32) {
        // Native rounds the angle to float32 before double tan, then rounds
        // back to float32 for coefficient arithmetic. Algebraic substitutions
        // or fused multiply-add change the captured output bits.
        let angle = (std::f32::consts::PI * cutoff_hz) / rate;
        let k = f64::from(angle).tan() as f32;
        let denominator = 1.0_f32 + k;
        let b0 = 1.0_f32 / denominator;
        (b0, -b0, -((k - 1.0_f32) / denominator))
    }

    /// Request a change at the next chronological 256-frame boundary.
    pub(super) fn update(&mut self, config: &HighPassConfig) -> bool {
        if !(20. ..=400.).contains(&config.cutoff_hz) {
            return false;
        }
        self.enabled = config.enabled;
        self.target_cutoff_hz = config.cutoff_hz;
        true
    }

    fn begin_block(&mut self) {
        if self.cutoff_hz != self.target_cutoff_hz {
            self.cutoff_hz = 0.9 * self.cutoff_hz + 0.1 * self.target_cutoff_hz;
            if (self.cutoff_hz - self.target_cutoff_hz).abs() < 1. {
                self.cutoff_hz = self.target_cutoff_hz;
            }
            (self.b0, self.b1, self.feedback) = Self::coefficients(self.rate, self.cutoff_hz);
        }
        self.block_goal = if self.enabled { 1. } else { 0. };
        if (self.mix - self.block_goal).abs() < 1e-5 {
            self.mix = self.block_goal;
            if self.mix == 0. {
                // A fully dry stage starts with clean state when it is enabled again.
                self.state.fill(0.);
            }
        }
    }

    pub fn process(&mut self, samples: &mut [f32]) -> Result<()> {
        // Reject the whole read before touching samples, history or block phase.
        if !samples.len().is_multiple_of(self.state.len()) || samples.iter().any(|x| !x.is_finite())
        {
            return Err(Error::Protocol(
                "High-pass PCM is malformed or non-finite".into(),
            ));
        }
        if !self.enabled
            && self.block_goal == 0.
            && self.mix == 0.
            && self.cutoff_hz == self.target_cutoff_hz
        {
            self.frames_in_block = (self.frames_in_block + samples.len() / self.state.len()) % 256;
            return Ok(());
        }
        for frame in samples.chunks_exact_mut(self.state.len()) {
            self.process_frame(frame);
        }
        Ok(())
    }

    /// The caller has already checked the complete read for finite samples.
    pub(super) fn process_frame(&mut self, frame: &mut [f32]) -> bool {
        debug_assert_eq!(frame.len(), self.state.len());
        if self.frames_in_block == 0 {
            self.begin_block();
        }
        let processing = self.mix != 0. || self.block_goal != 0.;
        if processing {
            // All channels use the same wet/dry mix before it advances.
            // Stable bypass preserves the original PCM, including signed zeros.
            for (sample, state) in frame.iter_mut().zip(&mut self.state) {
                let x = sample.clamp(-1., 1.);
                let y = self.b0 * x + *state;
                *state = self.b1 * x + self.feedback * y;
                *sample = if self.mix == 1. {
                    y
                } else {
                    self.mix * y + (1. - self.mix) * x
                };
            }
            if self.mix != self.block_goal {
                self.mix += (1. - self.mix_decay) * (self.block_goal - self.mix);
            }
        }
        self.frames_in_block += 1;
        if self.frames_in_block == 256 {
            // State and mix settle at configured block boundaries, independent
            // of arbitrary application read sizes.
            for state in &mut self.state {
                let wide = f64::from(*state);
                if -1e-15_f64 < wide && wide < 1e-15_f64 {
                    *state = 0.;
                }
            }
            self.frames_in_block = 0;
        }
        processing
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn live_cutoff_steps_at_chronological_block_boundaries() {
        let mut filter = HighPass::new(
            48000.,
            1,
            &HighPassConfig {
                enabled: true,
                cutoff_hz: 60.,
            },
        )
        .unwrap();
        filter.process(&mut [0.1; 127]).unwrap();
        assert!(filter.update(&HighPassConfig {
            enabled: true,
            cutoff_hz: 250.
        }));
        filter.process(&mut [0.1; 129]).unwrap();
        assert_eq!(filter.cutoff_hz, 60.);
        let previous_state = filter.state[0];
        let mut sample = [0.1];
        filter.process(&mut sample).unwrap();
        assert_eq!(filter.cutoff_hz, 79.);
        let b0 = HighPass::coefficients(48000., 79.).0;
        assert_eq!(sample[0], b0 * 0.1 + previous_state);
        for _ in 0..60 {
            filter.process(&mut [0.1; 256]).unwrap();
        }
        assert_eq!(filter.cutoff_hz, 250.);
    }

    #[test]
    fn enable_mix_preserves_channels_and_stable_dry_pcm() {
        let mut filter = HighPass::new(48000., 2, &HighPassConfig::default()).unwrap();
        let initial = [f32::MAX, -0.0];
        let mut dry = initial;
        filter.process(&mut dry).unwrap();
        assert_eq!(dry.map(f32::to_bits), initial.map(f32::to_bits));
        // Request enable partway through the first logical block.
        assert!(filter.update(&HighPassConfig {
            enabled: true,
            cutoff_hz: 60.
        }));
        let mut wait = [0.2; 510];
        filter.process(&mut wait).unwrap();
        assert_eq!(wait, [0.2; 510]);
        let mut first = [0.2, -0.2];
        filter.process(&mut first).unwrap();
        assert_eq!(first, [0.2, -0.2]);
        for _ in 0..12 {
            let mut frames = [0.; 512];
            for frame in frames.as_chunks_mut::<2>().0 {
                frame.copy_from_slice(&[0.2, -0.2]);
            }
            filter.process(&mut frames).unwrap();
            assert!(
                frames
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .all(|frame| frame[0] == -frame[1])
            );
        }
        assert_eq!(filter.mix, 1.);
        assert!(filter.update(&HighPassConfig::default()));
        for _ in 0..12 {
            let mut frames = [0.2; 512];
            filter.process(&mut frames).unwrap();
        }
        let mut dry = initial;
        filter.process(&mut dry).unwrap();
        assert_eq!(dry.map(f32::to_bits), initial.map(f32::to_bits));
        assert_eq!(filter.mix, 0.);
        assert_eq!(filter.state, [0.; 2]);
    }

    #[test]
    fn reenable_after_a_settled_dry_interval_starts_with_clean_filter_state() {
        let enabled = HighPassConfig {
            enabled: true,
            cutoff_hz: 60.,
        };
        let mut used = HighPass::new(48000., 1, &enabled).unwrap();
        let mut fresh = HighPass::new(48000., 1, &HighPassConfig::default()).unwrap();
        used.process(&mut [0.2; 4096]).unwrap();
        assert!(used.update(&HighPassConfig::default()));
        used.process(&mut [0.2; 4096]).unwrap();
        assert!(used.update(&enabled));
        assert!(fresh.update(&enabled));
        let input = (0..4096)
            .map(|frame| 0.12 + (frame as f32 * 0.03).sin() * 0.08)
            .collect::<Vec<_>>();
        let mut actual = input.clone();
        let mut expected = input;
        used.process(&mut actual).unwrap();
        fresh.process(&mut expected).unwrap();
        assert_eq!(actual, expected);
    }
}
