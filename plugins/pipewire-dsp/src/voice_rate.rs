//! Keep the voice stages on their 48 kHz clock when PipeWire uses another rate.
use logilux::{
    dsp::{VoiceStream, pipewire::direct_microphone_rate_ratio},
    error::Result,
};

const TAPS: usize = 64;
const BLOCK: usize = 128;
// A 16 kHz graph produces the most native frames per block.
const NATIVE_BLOCK: usize = (BLOCK * 48_000).div_ceil(16_000);
// At 176.4 kHz the two frame-count roundings can leave four graph frames pending.
const MAX_PENDING_FRAMES: usize = 4;

// Fixed histories live inside the resampler's existing allocation.
#[allow(clippy::large_enum_variant)]
enum History {
    Mono([f32; TAPS]),
    Stereo([[f32; 2]; TAPS * 2]),
}

struct Resampler {
    input_rate: usize,
    output_rate: usize,
    phase: usize,
    cursor: usize,
    history: History,
    weights: Vec<[f32; TAPS]>,
}

impl Resampler {
    fn new(input_rate: usize, output_rate: usize, channels: usize) -> Self {
        let cutoff = 0.94 * (output_rate as f64 / input_rate as f64).min(1.0);
        let weights = (0..output_rate)
            .map(|phase| {
                let offset = phase as f64 / output_rate as f64;
                let mut weights = std::array::from_fn::<_, TAPS, _>(|tap| {
                    let window_angle = std::f64::consts::TAU * tap as f64 / (TAPS - 1) as f64;
                    let window =
                        0.42 - 0.5 * window_angle.cos() + 0.08 * (2.0 * window_angle).cos();
                    let x = std::f64::consts::PI
                        * cutoff
                        * (tap as f64 - (TAPS - 1) as f64 / 2.0 - offset);
                    cutoff * window * if x == 0.0 { 1.0 } else { x.sin() / x }
                });
                let dc_gain = weights.iter().sum::<f64>();
                weights.iter_mut().for_each(|weight| *weight /= dc_gain);
                weights.map(|weight| weight as f32)
            })
            .collect();
        Self {
            input_rate,
            output_rate,
            phase: 0,
            cursor: 0,
            history: match channels {
                1 => History::Mono([0.0; TAPS]),
                2 => History::Stereo([[0.0; 2]; TAPS * 2]),
                _ => unreachable!("microphone processing accepts one or two channels"),
            },
            weights,
        }
    }

    fn convert(&mut self, input: &[f32], output: &mut [f32]) -> usize {
        let mut produced = 0;
        match &mut self.history {
            History::Mono(history) => {
                for &sample in input {
                    history[self.cursor] = sample;
                    self.phase += self.output_rate;
                    while self.phase >= self.input_rate {
                        self.phase -= self.input_rate;
                        output[produced] = self.weights[self.phase]
                            .iter()
                            .enumerate()
                            .map(|(tap, &weight)| {
                                weight * history[(self.cursor + TAPS - tap) % TAPS]
                            })
                            .sum();
                        produced += 1;
                    }
                    self.cursor = (self.cursor + 1) % TAPS;
                }
            }
            History::Stereo(history) => {
                let output = output.as_chunks_mut::<2>().0;
                for &frame in input.as_chunks::<2>().0 {
                    // Mirroring the ring keeps each window contiguous.
                    history[self.cursor] = frame;
                    history[self.cursor + TAPS] = frame;
                    self.phase += self.output_rate;
                    while self.phase >= self.input_rate {
                        self.phase -= self.input_rate;
                        let window = &history[self.cursor + 1..self.cursor + TAPS + 1];
                        let mut filtered = [-0.0; 2];
                        // Share coefficient reads while accumulating each
                        // channel independently from newest to oldest.
                        for (&weight, &[left, right]) in
                            self.weights[self.phase].iter().zip(window.iter().rev())
                        {
                            filtered[0] += weight * left;
                            filtered[1] += weight * right;
                        }
                        output[produced] = filtered;
                        produced += 1;
                    }
                    self.cursor = (self.cursor + 1) % TAPS;
                }
            }
        }
        produced
    }
}

pub(super) struct ResampledVoice {
    voice: VoiceStream,
    channels: usize,
    to_native: Resampler,
    to_graph: Resampler,
    pending: [f32; MAX_PENDING_FRAMES * 2],
    pending_samples: usize,
}

impl ResampledVoice {
    pub(super) fn new(voice: VoiceStream, channels: usize, rate: u32) -> Self {
        let (graph_rate, native_rate) =
            direct_microphone_rate_ratio(rate).expect("voice plugin rejected this graph rate");
        // The first conversion can round down by up to graph_rate - 1 phase
        // units. Express the worst missing output in graph frames and retain
        // the one-frame startup delay on the existing rates.
        let delay = (graph_rate - 1).div_ceil(native_rate).max(1);
        assert!(delay <= MAX_PENDING_FRAMES);
        Self {
            voice,
            channels,
            to_native: Resampler::new(graph_rate, native_rate, channels),
            to_graph: Resampler::new(native_rate, graph_rate, channels),
            pending: [0.0; MAX_PENDING_FRAMES * 2],
            pending_samples: delay * channels,
        }
    }

    pub(super) fn process(&mut self, samples: &mut [f32]) -> Result<()> {
        let channels = self.channels;
        let mut native = [0.0; NATIVE_BLOCK * 2];
        let mut graph = [0.0; (BLOCK + MAX_PENDING_FRAMES) * 2];
        for samples in samples.chunks_mut(BLOCK * channels) {
            let native_frames = self.to_native.convert(samples, &mut native);
            let native = &mut native[..native_frames * channels];
            self.voice.process_samples(native)?;
            let prefix = self.pending_samples;
            graph[..prefix].copy_from_slice(&self.pending[..prefix]);
            let produced = prefix + self.to_graph.convert(native, &mut graph[prefix..]) * channels;
            debug_assert!(
                (samples.len()..=samples.len() + MAX_PENDING_FRAMES * channels).contains(&produced)
            );
            // Reconstruction can overshoot even when the voice chain is bounded.
            for (sample, &converted) in samples.iter_mut().zip(&graph) {
                *sample = converted.clamp(-1.0, 1.0);
            }
            let pending = &graph[samples.len()..produced];
            self.pending_samples = pending.len();
            self.pending[..pending.len()].copy_from_slice(pending);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stereo_conversion_matches_independent_mono_samples() {
        let left: Vec<_> = (0..257).map(|frame| (frame % 23) as f32 * -0.031).collect();
        let right: Vec<_> = (0..257).map(|frame| (frame % 17) as f32 * 0.021).collect();
        let stereo = left
            .iter()
            .zip(&right)
            .flat_map(|(&left, &right)| [left, right])
            .collect::<Vec<_>>();
        for (from, to) in [(147, 160), (160, 147), (147, 40), (40, 147)] {
            let frames = left.len() * to / from;
            let mut output = vec![0.0; 2 * frames];
            assert_eq!(
                Resampler::new(from, to, 2).convert(&stereo, &mut output),
                frames
            );
            for (channel, input) in [&left, &right].into_iter().enumerate() {
                let mut expected = vec![0.0; frames];
                let mut converter = Resampler::new(from, to, 1);
                let mut produced = 0;
                for block in input.chunks(7) {
                    produced += converter.convert(block, &mut expected[produced..]);
                }
                assert_eq!(produced, frames);
                for (frame, sample) in output.as_chunks::<2>().0.iter().zip(expected) {
                    assert_eq!(frame[channel].to_bits(), sample.to_bits());
                }
            }
        }
    }

    #[test]
    fn downsampling_preserves_passband_and_rejects_an_alias() {
        fn magnitude_at(frequency: f32, sample_rate: usize, from: usize, to: usize) -> f64 {
            let input: Vec<_> = (0..sample_rate / 10)
                .map(|n| (std::f32::consts::TAU * frequency * n as f32 / sample_rate as f32).sin())
                .collect();
            let mut converter = Resampler::new(from, to, 1);
            let mut output = vec![0.0; input.len() * to / from];
            assert_eq!(converter.convert(&input, &mut output), output.len());
            let analysis = &output[output.len() / 10..];
            let power: f64 = analysis
                .iter()
                .map(|&sample| f64::from(sample).powi(2))
                .sum();
            (power / analysis.len() as f64).sqrt()
        }
        for (graph_rate, passband, stopband) in [
            (16000, 6_000.0, 11_000.0),
            (22050, 8_000.0, 14_500.0),
            (24000, 8_000.0, 14_500.0),
            (32000, 12_000.0, 19_000.0),
            (44100, 12_000.0, 23_000.0),
            (88200, 12_000.0, 31_000.0),
            (96000, 12_000.0, 31_000.0),
            (176400, 12_000.0, 38_000.0),
            (192000, 12_000.0, 38_000.0),
        ] {
            let (graph, native) = direct_microphone_rate_ratio(graph_rate).unwrap();
            let (rate, from, to) = if graph_rate < 48000 {
                (48000, native, graph)
            } else {
                (graph_rate as usize, graph, native)
            };
            assert!((0.69..0.72).contains(&magnitude_at(passband, rate, from, to)));
            assert!(magnitude_at(stopband, rate, from, to) < 0.015);
        }
    }
}
