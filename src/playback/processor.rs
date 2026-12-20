//! Bounded 48 kHz stereo F32LE adapter with smooth, coalesced EQ updates.
use super::StereoPresentationStream;
use crate::{
    dsp::SmoothEqualizer,
    error::{Error, Result},
    model::StereoPresentation,
};

const MAX_INPUT_BYTES: usize = 64 * 1024;
const FRAME_BYTES: usize = 8;

pub struct StereoEqStream {
    equalizer: SmoothEqualizer,
    presentation: Option<StereoPresentationStream>,
    tail: [u8; FRAME_BYTES - 1],
    tail_len: usize,
}

impl StereoEqStream {
    pub fn new(gains: [f32; 10]) -> Result<Self> {
        Ok(Self {
            equalizer: SmoothEqualizer::new(48_000., 2, gains)?,
            presentation: None,
            tail: [0; FRAME_BYTES - 1],
            tail_len: 0,
        })
    }

    pub(super) fn with_presentation(gains: [f32; 10], mode: StereoPresentation) -> Result<Self> {
        let mut processor = Self::new(gains)?;
        processor.presentation = Some(StereoPresentationStream::new(48_000, mode)?);
        Ok(processor)
    }

    pub(super) fn set_presentation(&mut self, mode: StereoPresentation) {
        if let Some(renderer) = &mut self.presentation {
            renderer.set_presentation(mode);
        }
    }

    pub fn update(&mut self, gains: [f32; 10]) -> Result<()> {
        if self.equalizer.update(gains) {
            Ok(())
        } else {
            Err(Error::Protocol("Invalid equalizer gains".into()))
        }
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
        let mut samples: Vec<f32> = combined[..complete]
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| f32::from_le_bytes(*b))
            .collect();
        if let Some(renderer) = &mut self.presentation {
            for frame in samples.as_chunks_mut::<2>().0 {
                *frame = renderer.render_frame(*frame);
            }
        }
        self.equalizer.process_in_place(&mut samples)?;
        self.tail_len = combined.len() - complete;
        self.tail[..self.tail_len].copy_from_slice(&combined[complete..]);
        Ok(samples.into_iter().flat_map(f32::to_le_bytes).collect())
    }
}
