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
        // Native rounds the angle to float32 before double tan, then rounds
        // back to float32 for coefficient arithmetic. Algebraic substitutions
        // or fused multiply-add change the captured output bits.
        let angle = (std::f32::consts::PI * config.cutoff_hz) / rate;
        let k = f64::from(angle).tan() as f32;
        let denominator = 1.0_f32 + k;
        let b0 = 1.0_f32 / denominator;
        Ok(Self {
            enabled: config.enabled,
            b0,
            b1: -b0,
            feedback: -((k - 1.0_f32) / denominator),
            state: vec![0.; channels],
            frames_in_block: 0,
        })
    }

    pub fn process(&mut self, samples: &mut [f32]) -> Result<()> {
        // Reject the whole read before touching samples, history or block phase.
        if !samples.len().is_multiple_of(self.state.len()) || samples.iter().any(|x| !x.is_finite())
        {
            return Err(Error::Protocol(
                "High-pass PCM is malformed or non-finite".into(),
            ));
        }
        if !self.enabled {
            return Ok(());
        }
        for frame in samples.chunks_exact_mut(self.state.len()) {
            self.process_frame(frame);
        }
        Ok(())
    }

    /// The caller has already checked the complete read for finite samples.
    pub(super) fn process_frame(&mut self, frame: &mut [f32]) {
        debug_assert_eq!(frame.len(), self.state.len());
        if !self.enabled {
            return;
        }
        for (sample, state) in frame.iter_mut().zip(&mut self.state) {
            let x = sample.clamp(-1., 1.);
            let y = self.b0 * x + *state;
            *state = self.b1 * x + self.feedback * y;
            *sample = y;
        }
        self.frames_in_block += 1;
        if self.frames_in_block == 256 {
            // The native state clamp runs after a configured block, not
            // after arbitrary pipe reads. Preserve this phase across reads.
            for state in &mut self.state {
                let wide = f64::from(*state);
                if -1e-15_f64 < wide && wide < 1e-15_f64 {
                    *state = 0.;
                }
            }
            self.frames_in_block = 0;
        }
    }
}
