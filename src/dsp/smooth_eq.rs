use super::Equalizer;
use crate::error::{Error, Result};

struct Fade {
    gains: [f32; 10],
    frames: usize,
}

/// Crossfades validated curves over 20 ms. Both filter histories are
/// allocated at setup, so retuning and processing can run on an audio thread.
pub struct SmoothEqualizer {
    rate: f64,
    channels: usize,
    current: Equalizer,
    next: Equalizer,
    gains: [f32; 10],
    fade: Option<Fade>,
    pending: Option<[f32; 10]>,
    fade_frames: usize,
}

impl SmoothEqualizer {
    pub fn new(rate: f64, channels: usize, gains: [f32; 10]) -> Result<Self> {
        let mut current = Equalizer::new(rate, channels, gains)?;
        current.set_bypass(gains == [0.; 10]);
        Ok(Self {
            rate,
            channels,
            current,
            next: Equalizer::new(rate, channels, gains)?,
            gains,
            fade: None,
            pending: None,
            fade_frames: (rate / 50.) as usize,
        })
    }

    /// False leaves the current, transitioning and pending curves intact.
    pub fn update(&mut self, gains: [f32; 10]) -> bool {
        if !Equalizer::valid_gains(&gains) {
            return false;
        }
        if let Some(fade) = &self.fade {
            self.pending = (gains != fade.gains).then_some(gains);
        } else if gains != self.gains {
            self.start_fade(gains);
        }
        true
    }

    fn start_fade(&mut self, gains: [f32; 10]) {
        self.next.prepare_curve(self.rate, gains);
        self.fade = Some(Fade { gains, frames: 0 });
    }

    pub fn process_in_place(&mut self, mut samples: &mut [f32]) -> Result<()> {
        if !samples.len().is_multiple_of(self.channels) || samples.iter().any(|v| !v.is_finite()) {
            return Err(Error::Protocol(
                "Audio block is malformed or contains non-finite samples".into(),
            ));
        }
        while let Some(fade) = &mut self.fade {
            let count = (samples.len() / self.channels).min(self.fade_frames - fade.frames);
            if count == 0 {
                return Ok(());
            }
            let (block, tail) = samples.split_at_mut(count * self.channels);
            for frame in block.chunks_exact_mut(self.channels) {
                fade.frames += 1;
                let mix = fade.frames as f32 / self.fade_frames as f32;
                for (channel, sample) in frame.iter_mut().enumerate() {
                    let old = self.current.sample(channel, *sample);
                    let next = self.next.sample(channel, *sample);
                    *sample = (f64::from(old) * f64::from(1. - mix)
                        + f64::from(next) * f64::from(mix)) as f32;
                }
            }
            samples = tail;
            if fade.frames == self.fade_frames {
                std::mem::swap(&mut self.current, &mut self.next);
                self.gains = fade.gains;
                self.fade = None;
                if let Some(gains) = self.pending.take() {
                    self.start_fade(gains);
                }
            }
        }
        self.current.process_in_place(samples)
    }
}
