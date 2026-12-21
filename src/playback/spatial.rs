//! Convolve multichannel PCM with left/right ear responses measured at 48 kHz.
use crate::{
    error::{Error, Result},
    model::{PlaybackLayout, SurroundLevels, SurroundRoom},
};

mod lfe;
mod speaker;
use lfe::LfeResponse;
use speaker::SpeakerResponse;

const NATIVE_RATE: u32 = 48_000;
const TAPS: usize = 256;
const RESAMPLE_RADIUS: usize = 16;
const POSITIONS: usize = 9;
const MAX_INPUT_BYTES: usize = 8192;
const BANK: &[u8; POSITIONS * 2 * TAPS * 4] =
    include_bytes!("../../assets/audio/sadie-ii-d2-48k.f32le");
// D2 azimuths: +30, -30, 0, +110, -110, +90, -90, +150, -150 degrees.
// The LFE channel uses a separate, centered frequency-shaped path.
const SURROUND_51: &[usize] = &[0, 1, 2, 3, 4];
const SURROUND_71: &[usize] = &[0, 1, 2, 7, 8, 5, 6];

pub struct SurroundStream {
    placement: &'static [usize],
    levels: [f32; 8],
    taps: [[Box<[f32]>; 2]; POSITIONS],
    history: [Box<[f32]>; 7],
    speakers: Vec<SpeakerResponse>,
    lfe: LfeResponse,
    cursor: usize,
    tail: [u8; 31],
    tail_len: usize,
}

impl SurroundStream {
    pub fn for_layout(layout: PlaybackLayout) -> Option<Self> {
        Self::at_rate(layout, NATIVE_RATE)
    }

    pub fn supports_rate(rate: u32) -> bool {
        matches!(
            rate,
            44_100 | NATIVE_RATE | 88_200 | 96_000 | 176_400 | 192_000
        )
    }

    pub fn at_rate(layout: PlaybackLayout, rate: u32) -> Option<Self> {
        if !Self::supports_rate(rate) {
            return None;
        }
        let placement = match layout {
            PlaybackLayout::Stereo => return None,
            PlaybackLayout::Surround51 => SURROUND_51,
            PlaybackLayout::Surround71 => SURROUND_71,
        };
        let taps = std::array::from_fn(|position| ear_responses(position, rate));
        let length = taps[0][0].len();
        Some(Self {
            placement,
            levels: [1.; 8],
            taps,
            history: std::array::from_fn(|_| vec![0.0; length * 2].into_boxed_slice()),
            speakers: placement
                .iter()
                .map(|&position| SpeakerResponse::new(position, rate))
                .collect(),
            lfe: LfeResponse::new(rate),
            cursor: 0,
            tail: [0; 31],
            tail_len: 0,
        })
    }

    pub fn set_mix(&mut self, levels: SurroundLevels, room: SurroundRoom) -> Result<()> {
        if !levels.valid() {
            return Err(Error::Protocol("Invalid surround speaker levels".into()));
        }
        // Relative amplitude ratios from the independent room reference
        // measurements, grouped into symmetric speaker pairs. Gaming is the
        // baseline for the independent speaker response.
        let weights = match room {
            SurroundRoom::Gaming => [1.; 8],
            SurroundRoom::Entertainment if self.placement.len() == SURROUND_51.len() => {
                [0.795, 0.795, 0.795, 1., 1.467, 1.467, 1., 1.]
            }
            SurroundRoom::Entertainment => [0.795, 0.795, 0.795, 1., 1.484, 1.484, 1.438, 1.438],
            SurroundRoom::Sports => [1., 1., 1.526, 1., 1., 1., 1., 1.],
        };
        self.levels =
            std::array::from_fn(|channel| f32::from(levels.0[channel]) / 10. * weights[channel]);
        Ok(())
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
        let length = self.taps[0][0].len();
        self.cursor = self.cursor.checked_sub(1).unwrap_or(length - 1);
        let mut stereo = [0.0; 2];
        for (port, &position) in self.placement.iter().enumerate() {
            let input_port = port + usize::from(port >= 3);
            let history = &mut self.history[port];
            let sample = self.speakers[port]
                .sample((input[input_port] * self.levels[input_port]).clamp(-8.0, 8.0));
            history[self.cursor] = sample;
            history[self.cursor + length] = sample;
            let recent = &history[self.cursor..self.cursor + length];
            for (ear, sum) in stereo.iter_mut().enumerate() {
                *sum += dot(recent, &self.taps[position][ear]);
            }
        }
        let lfe = self
            .lfe
            .sample((input[3] * self.levels[3]).clamp(-8.0, 8.0));
        stereo = stereo.map(|sample| sample * 0.5 + lfe);
        let peak = stereo[0].abs().max(stereo[1].abs()).max(1.0);
        stereo.map(|sample| sample / peak)
    }
}

pub(super) fn ear_responses(position: usize, rate: u32) -> [Box<[f32]>; 2] {
    std::array::from_fn(|ear| {
        let offset = (position * 2 + ear) * TAPS * 4;
        let words = BANK[offset..offset + TAPS * 4].as_chunks::<4>().0;
        let native = std::array::from_fn(|tap| f32::from_le_bytes(words[tap]));
        if rate == NATIVE_RATE {
            Box::new(native)
        } else {
            resample_impulse(&native, rate)
        }
    })
}

// Resample the impulse once per renderer. The same causal offset on all
// directions and ears retains the relative arrival times of the D2 bank.
fn resample_impulse(native: &[f32; TAPS], rate: u32) -> Box<[f32]> {
    use std::f64::consts::PI;
    let ratio = f64::from(rate) / f64::from(NATIVE_RATE);
    let cutoff = ratio.min(1.);
    let radius = RESAMPLE_RADIUS as f64;
    let length = ((TAPS + 2 * RESAMPLE_RADIUS) * rate as usize)
        .div_ceil(NATIVE_RATE as usize)
        .next_multiple_of(8);
    (0..length)
        .map(|frame| {
            let time = frame as f64 / ratio - radius;
            let first = ((time - radius).ceil() as usize).min(TAPS);
            let end = ((time + radius).floor() as usize + 1).min(TAPS);
            let value: f64 = native[first..end]
                .iter()
                .enumerate()
                .map(|(index, &tap)| {
                    let distance = time - (first + index) as f64;
                    let angle = PI * distance / radius;
                    let window = 0.42 + 0.5 * angle.cos() + 0.08 * (2. * angle).cos();
                    let x = PI * cutoff * distance;
                    let sinc = if x == 0. { 1. } else { x.sin() / x };
                    f64::from(tap) * cutoff * window * sinc
                })
                .sum();
            // The samples represent a convolution kernel, whose gain is its sum.
            (value / ratio) as f32
        })
        .collect()
}

pub(super) fn dot(recent: &[f32], taps: &[f32]) -> f32 {
    // Let the compiler specialize the hot path for the native D2 tap count.
    if taps.len() == TAPS {
        dot_lanes(&recent[..TAPS], &taps[..TAPS])
    } else {
        dot_lanes(recent, taps)
    }
}

#[inline(always)]
fn dot_lanes(recent: &[f32], taps: &[f32]) -> f32 {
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
    fn speaker_levels_scale_only_the_selected_channel_including_lfe() {
        for layout in [PlaybackLayout::Surround51, PlaybackLayout::Surround71] {
            for port in 0..layout.channels() {
                let mut original = SurroundStream::for_layout(layout).unwrap();
                let mut adjusted = SurroundStream::for_layout(layout).unwrap();
                let mut muted = SurroundStream::for_layout(layout).unwrap();
                let mut levels = SurroundLevels::default();
                levels.0[port] = 5;
                adjusted.set_mix(levels, SurroundRoom::Gaming).unwrap();
                levels.0[port] = 0;
                muted.set_mix(levels, SurroundRoom::Gaming).unwrap();
                let mut input = [0.; 8];
                input[port] = 0.1;
                let mut nonzero = false;
                for frame in 0..512 {
                    if frame > 0 {
                        input[port] = 0.;
                    }
                    let before = original.render_frame(&input);
                    let after = adjusted.render_frame(&input);
                    let silent = muted.render_frame(&input);
                    for ear in 0..2 {
                        nonzero |= before[ear] != 0.;
                        assert!((after[ear] - before[ear] * 0.5).abs() < 1e-8);
                        assert_eq!(silent[ear], 0.);
                    }
                }
                assert!(nonzero, "missing response for {layout:?} input {port}");
            }
        }
    }

    #[test]
    fn room_presets_preserve_gaming_and_scale_the_measured_channel_groups() {
        for layout in [PlaybackLayout::Surround51, PlaybackLayout::Surround71] {
            for port in 0..layout.channels() {
                let mut gaming = SurroundStream::for_layout(layout).unwrap();
                let mut entertainment = SurroundStream::for_layout(layout).unwrap();
                entertainment
                    .set_mix(SurroundLevels::default(), SurroundRoom::Entertainment)
                    .unwrap();
                let mut sports = SurroundStream::for_layout(layout).unwrap();
                sports
                    .set_mix(SurroundLevels::default(), SurroundRoom::Sports)
                    .unwrap();
                let mut input = [0.; 8];
                input[port] = 0.1;
                let factor = match port {
                    0..=2 => 0.795,
                    3 => 1.,
                    _ if layout == PlaybackLayout::Surround51 => 1.467,
                    4..=5 => 1.484,
                    _ => 1.438,
                };
                for frame in 0..512 {
                    if frame > 0 {
                        input[port] = 0.;
                    }
                    let reference = gaming.render_frame(&input);
                    let other = entertainment.render_frame(&input);
                    let sport = sports.render_frame(&input);
                    for ear in 0..2 {
                        assert!((other[ear] - reference[ear] * factor).abs() < 1e-7);
                        let sport_factor = if port == 2 { 1.526 } else { 1. };
                        assert!((sport[ear] - reference[ear] * sport_factor).abs() < 1e-7);
                    }
                }
            }
        }
        let mut renderer = SurroundStream::for_layout(PlaybackLayout::Surround71).unwrap();
        let mut levels = SurroundLevels::default();
        levels.0[2] = 0;
        renderer.set_mix(levels, SurroundRoom::Sports).unwrap();
        let mut input = [0.; 8];
        input[2] = 0.1;
        for frame in 0..512 {
            if frame > 0 {
                input[2] = 0.;
            }
            assert_eq!(renderer.render_frame(&input), [0.; 2]);
        }
    }

    #[test]
    fn resampled_d2_bank_preserves_gain_and_arrival_time() {
        let response = |taps: &[f32], rate: u32, hz: f64| {
            let angle = std::f64::consts::TAU * hz / f64::from(rate);
            let mut real = 0.;
            let mut imag = 0.;
            for (index, &tap) in taps.iter().enumerate() {
                let phase = index as f64 * angle;
                real += f64::from(tap) * phase.cos();
                imag += f64::from(tap) * phase.sin();
            }
            real.hypot(imag)
        };
        let energy_center = |taps: &[f32]| {
            let mut energy = 0.;
            let mut position = 0.;
            for (index, &tap) in taps.iter().enumerate() {
                let squared = f64::from(tap).powi(2);
                energy += squared;
                position += squared * index as f64;
            }
            position / energy
        };
        let layout = PlaybackLayout::Surround71;
        let native = SurroundStream::for_layout(layout).unwrap();
        for rate in [44_100, 88_200, 96_000, 176_400, 192_000] {
            let converted = SurroundStream::at_rate(layout, rate).unwrap();
            let ratio = f64::from(rate) / f64::from(NATIVE_RATE);
            for (original, resampled) in native
                .taps
                .iter()
                .flatten()
                .zip(converted.taps.iter().flatten())
            {
                for hz in [400., 1600., 6000., 12000.] {
                    let before = response(original, NATIVE_RATE, hz);
                    let after = response(resampled, rate, hz);
                    assert!((before - after).abs() < 0.0001, "{rate} Hz, {hz} Hz tone");
                }
                let center = energy_center(resampled) / ratio - RESAMPLE_RADIUS as f64;
                assert!(
                    (energy_center(original) - center).abs() < 0.75,
                    "{rate} Hz arrival time"
                );
            }
        }
    }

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
