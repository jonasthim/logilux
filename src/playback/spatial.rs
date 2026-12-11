//! Convolve multichannel PCM with measured left/right ear responses at 48 kHz.
use crate::{
    error::{Error, Result},
    model::PlaybackLayout,
};

const TAPS: usize = 256;
const POSITIONS: usize = 9;
const MAX_INPUT_BYTES: usize = 8192;
const BANK: &[u8; POSITIONS * 2 * TAPS * 4] =
    include_bytes!("../../assets/audio/sadie-ii-d2-48k.f32le");
// D2 azimuths: +30, -30, 0, +110, -110, +90, -90, +150, -150 degrees.
// The LFE channel uses a separate, centered low-pass path.
const SURROUND_51: &[usize] = &[0, 1, 2, 3, 4];
const SURROUND_71: &[usize] = &[0, 1, 2, 7, 8, 5, 6];

pub struct SurroundStream {
    placement: &'static [usize],
    taps: Box<[[[f32; TAPS]; 2]; POSITIONS]>,
    history: Box<[[f32; TAPS * 2]; 7]>,
    cursor: usize,
    sub: f32,
    tail: [u8; 31],
    tail_len: usize,
}

impl SurroundStream {
    pub fn for_layout(layout: PlaybackLayout) -> Option<Self> {
        let placement = match layout {
            PlaybackLayout::Stereo => return None,
            PlaybackLayout::Surround51 => SURROUND_51,
            PlaybackLayout::Surround71 => SURROUND_71,
        };
        let mut words = BANK.as_chunks::<4>().0.iter().copied();
        let taps = std::array::from_fn(|_| {
            std::array::from_fn(|_| {
                std::array::from_fn(|_| f32::from_le_bytes(words.next().expect("fixed D2 bank")))
            })
        });
        Some(Self {
            placement,
            taps: Box::new(taps),
            history: Box::new([[0.0; TAPS * 2]; 7]),
            cursor: 0,
            sub: 0.0,
            tail: [0; 31],
            tail_len: 0,
        })
    }

    pub fn process_pcm(&mut self, bytes: &[u8]) -> Result<Vec<u8>> {
        if bytes.len() > MAX_INPUT_BYTES {
            return Err(Error::Protocol("Surround PCM block exceeds 8 KiB".into()));
        }
        let mut input = Vec::with_capacity(self.tail_len + bytes.len());
        input.extend_from_slice(&self.tail[..self.tail_len]);
        input.extend_from_slice(bytes);
        if input
            .as_chunks::<4>()
            .0
            .iter()
            .any(|&word| !f32::from_le_bytes(word).is_finite())
        {
            return Err(Error::Protocol(
                "Surround PCM contains a non-finite sample".into(),
            ));
        }

        let channels = self.placement.len() + 1;
        let mut frames = input.chunks_exact(channels * 4);
        let mut output = Vec::with_capacity(frames.len() * 8);
        for frame in &mut frames {
            let mut channels = [0.0; 8];
            for (sample, &word) in channels.iter_mut().zip(frame.as_chunks::<4>().0) {
                *sample = f32::from_le_bytes(word);
            }
            for sample in self.render_frame(&channels) {
                output.extend_from_slice(&sample.to_le_bytes());
            }
        }
        self.tail_len = frames.remainder().len();
        self.tail[..self.tail_len].copy_from_slice(frames.remainder());
        Ok(output)
    }

    /// Render one finite frame in the layout's channel order, with LFE fourth.
    pub fn render_frame(&mut self, input: &[f32; 8]) -> [f32; 2] {
        self.cursor = (self.cursor + TAPS - 1) % TAPS;
        let mut stereo = [0.0; 2];
        for (port, &position) in self.placement.iter().enumerate() {
            let input_port = port + usize::from(port >= 3);
            let history = &mut self.history[port];
            let sample = input[input_port].clamp(-8.0, 8.0);
            history[self.cursor] = sample;
            history[self.cursor + TAPS] = sample;
            let recent = &history[self.cursor..self.cursor + TAPS];
            for (ear, sum) in stereo.iter_mut().enumerate() {
                *sum += dot(recent, &self.taps[position][ear]);
            }
        }
        // A 120 Hz one-pole filter keeps the LFE channel centered and subdued.
        self.sub += 0.015_585_24 * (input[3].clamp(-8.0, 8.0) - self.sub);
        stereo = stereo.map(|sample| sample * 0.5 + self.sub * 0.25);
        let peak = stereo[0].abs().max(stereo[1].abs()).max(1.0);
        stereo.map(|sample| sample / peak)
    }
}

fn dot(recent: &[f32], taps: &[f32; TAPS]) -> f32 {
    let mut lane = [0.0; 8];
    for (a, b) in recent
        .as_chunks::<8>()
        .0
        .iter()
        .zip(taps.as_chunks::<8>().0)
    {
        for i in 0..8 {
            lane[i] += a[i] * b[i];
        }
    }
    lane.into_iter().sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fragmented_surround_and_rejected_pcm_preserve_frame_state() {
        for layout in [PlaybackLayout::Surround51, PlaybackLayout::Surround71] {
            let input: Vec<_> = (0..256 * layout.channels())
                .flat_map(|i| (f32::from((i % 31) as u16) / 160.).to_le_bytes())
                .collect();
            let expected = SurroundStream::for_layout(layout)
                .unwrap()
                .process_pcm(&input)
                .unwrap();
            assert_eq!(expected.len(), 256 * 8);
            let mut stream = SurroundStream::for_layout(layout).unwrap();
            assert!(stream.process_pcm(&[0; MAX_INPUT_BYTES + 1]).is_err());
            let mut bad = input[..layout.channels() * 4].to_vec();
            bad.extend(f32::NAN.to_le_bytes());
            assert!(stream.process_pcm(&bad).is_err());
            let fragmented: Vec<_> = input
                .chunks(17)
                .flat_map(|part| stream.process_pcm(part).unwrap())
                .collect();
            assert_eq!(fragmented, expected);
        }
    }
}
