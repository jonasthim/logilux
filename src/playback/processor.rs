//! Bounded 48 kHz stereo F32LE adapter with smooth, coalesced EQ updates.
use crate::{
    dsp::Equalizer,
    error::{Error, Result},
};

const MAX_INPUT_BYTES: usize = 64 * 1024;
const FRAME_BYTES: usize = 8;
const FADE_FRAMES: usize = 960; // 20 ms at 48 kHz.

struct Transition {
    equalizer: Equalizer,
    gains: [f32; 10],
    frames: usize,
}

pub struct StereoEqStream {
    current: Equalizer,
    gains: [f32; 10],
    transition: Option<Transition>,
    pending: Option<[f32; 10]>,
    tail: [u8; FRAME_BYTES - 1],
    tail_len: usize,
}

fn equalizer(gains: [f32; 10]) -> Result<Equalizer> {
    let mut equalizer = Equalizer::new(48_000., 2, gains)?;
    // Flat is a transparent path, including finite headroom and signed zero.
    equalizer.set_bypass(gains.iter().all(|gain| *gain == 0.));
    Ok(equalizer)
}

impl StereoEqStream {
    pub fn new(gains: [f32; 10]) -> Result<Self> {
        Ok(Self {
            current: equalizer(gains)?,
            gains,
            transition: None,
            pending: None,
            tail: [0; FRAME_BYTES - 1],
            tail_len: 0,
        })
    }

    pub fn update(&mut self, gains: [f32; 10]) -> Result<()> {
        let prepared = equalizer(gains)?; // Reject before changing any active/pending state.
        if let Some(transition) = &self.transition {
            self.pending = (gains != transition.gains).then_some(gains);
        } else if gains != self.gains {
            self.transition = Some(Transition {
                equalizer: prepared,
                gains,
                frames: 0,
            });
        }
        Ok(())
    }

    pub fn process_pcm(&mut self, bytes: &[u8]) -> Result<Vec<u8>> {
        if bytes.len() > MAX_INPUT_BYTES {
            return Err(Error::Protocol("Playback PCM block exceeds 64 KiB".into()));
        }
        let mut combined = Vec::with_capacity(self.tail_len + bytes.len());
        combined.extend_from_slice(&self.tail[..self.tail_len]);
        combined.extend_from_slice(bytes);
        // Validate even a complete unpaired float in the pending stereo frame.
        // A bad trailing sample must not advance earlier samples in this call.
        if combined
            .as_chunks::<4>()
            .0
            .iter()
            .any(|b| !f32::from_le_bytes(*b).is_finite())
        {
            return Err(Error::Protocol(
                "Playback PCM contains a non-finite sample".into(),
            ));
        }
        let complete = combined.len() / FRAME_BYTES * FRAME_BYTES;
        let input: Vec<f32> = combined[..complete]
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| f32::from_le_bytes(*b))
            .collect();
        let mut output = vec![0.; input.len()];
        self.process_samples(&input, &mut output)?;
        self.tail_len = combined.len() - complete;
        self.tail[..self.tail_len].copy_from_slice(&combined[complete..]);
        Ok(output.into_iter().flat_map(f32::to_le_bytes).collect())
    }

    fn process_samples(&mut self, input: &[f32], output: &mut [f32]) -> Result<()> {
        let mut offset = 0;
        while offset < input.len() {
            let Some(transition) = &mut self.transition else {
                self.current
                    .process(&input[offset..], &mut output[offset..])?;
                break;
            };
            let count = (input.len() - offset).min((FADE_FRAMES - transition.frames) * 2);
            let samples = &input[offset..offset + count];
            let mut old = vec![0.; count];
            let mut new = vec![0.; count];
            self.current.process(samples, &mut old)?;
            transition.equalizer.process(samples, &mut new)?;
            for i in 0..count {
                let mix = (transition.frames + i / 2 + 1) as f32 / FADE_FRAMES as f32;
                // f64 avoids overflow while blending large finite Flat headroom.
                output[offset + i] = (f64::from(old[i]) * f64::from(1. - mix)
                    + f64::from(new[i]) * f64::from(mix))
                    as f32;
            }
            transition.frames += count / 2;
            offset += count;
            if transition.frames == FADE_FRAMES {
                let finished = self.transition.take().expect("active transition");
                self.current = finished.equalizer;
                self.gains = finished.gains;
                if let Some(gains) = self.pending.take() {
                    // Pending configurations were validated before admission.
                    self.update(gains)?;
                }
            }
        }
        Ok(())
    }
}
