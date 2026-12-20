//! Keep the voice stages on their 48 kHz clock when PipeWire uses another rate.
use logilux::{
    dsp::{VoiceStream, pipewire::direct_microphone_rate_ratio},
    error::Result,
};

const BLOCK: usize = 128;
// A 16 kHz graph produces the most native frames per block.
const NATIVE_BLOCK: usize = (BLOCK * 48_000).div_ceil(16_000);
// At 176.4 kHz the two frame-count roundings can leave four graph frames pending.
const MAX_PENDING_FRAMES: usize = 4;

enum History {
    Mono(Box<[f32]>),
    Stereo(Box<[[f32; 2]]>),
}

#[derive(Clone, Copy)]
struct Kernel {
    taps: usize,
    bandwidth: f64,
    taper: f64,
}

struct Resampler {
    input_rate: usize,
    output_rate: usize,
    phase: usize,
    cursor: usize,
    taps: usize,
    history: History,
    weights: Box<[f32]>,
}

impl Resampler {
    fn for_graph(graph_rate: usize, native_rate: usize, channels: usize) -> [Self; 2] {
        let standard = Kernel {
            taps: 64,
            bandwidth: 0.94,
            taper: 0.16,
        };
        let wide = Kernel {
            taps: 32,
            bandwidth: 0.99,
            taper: standard.taper,
        };
        let (to_native, to_graph) = if graph_rate > 3 * native_rate {
            // Preserve the input-side delay into the 48 kHz cleanup stages.
            // A lighter taper passes more of the band within the same span.
            (
                Kernel {
                    bandwidth: 0.98,
                    taper: 0.07,
                    ..standard
                },
                wide,
            )
        } else if graph_rate > native_rate {
            // Keep approximately the same filter duration in each direction.
            let taps = (wide.taps * graph_rate).div_ceil(2 * native_rate) * 2;
            (Kernel { taps, ..wide }, wide)
        } else {
            (standard, standard)
        };
        [
            Self::new(graph_rate, native_rate, channels, to_native),
            Self::new(native_rate, graph_rate, channels, to_graph),
        ]
    }

    fn new(input_rate: usize, output_rate: usize, channels: usize, design: Kernel) -> Self {
        let Kernel {
            taps,
            bandwidth,
            taper,
        } = design;
        let cutoff = bandwidth * (output_rate as f64 / input_rate as f64).min(1.0);
        let mut weights = Vec::with_capacity(output_rate * taps);
        let mut kernel = vec![0.0; taps];
        for phase in 0..output_rate {
            let offset = phase as f64 / output_rate as f64;
            for (tap, weight) in kernel.iter_mut().enumerate() {
                let window_angle = std::f64::consts::TAU * tap as f64 / (taps - 1) as f64;
                let window = (1.0 - taper) / 2.0 - 0.5 * window_angle.cos()
                    + taper / 2.0 * (2.0 * window_angle).cos();
                let x =
                    std::f64::consts::PI * cutoff * (tap as f64 - (taps - 1) as f64 / 2.0 - offset);
                *weight = cutoff * window * if x == 0.0 { 1.0 } else { x.sin() / x };
            }
            let dc_gain = kernel.iter().sum::<f64>();
            weights.extend(kernel.iter().map(|weight| (weight / dc_gain) as f32));
        }
        Self {
            input_rate,
            output_rate,
            phase: 0,
            cursor: 0,
            taps,
            history: match channels {
                1 => History::Mono(vec![0.0; taps * 2].into_boxed_slice()),
                2 => History::Stereo(vec![[0.0; 2]; taps * 2].into_boxed_slice()),
                _ => unreachable!("microphone processing accepts one or two channels"),
            },
            weights: weights.into_boxed_slice(),
        }
    }

    fn convert(&mut self, input: &[f32], output: &mut [f32]) -> usize {
        let mut produced = 0;
        let taps = self.taps;
        match &mut self.history {
            History::Mono(history) => {
                for &sample in input {
                    history[self.cursor] = sample;
                    history[self.cursor + taps] = sample;
                    self.phase += self.output_rate;
                    while self.phase >= self.input_rate {
                        self.phase -= self.input_rate;
                        let start = self.phase * taps;
                        let window = &history[self.cursor + 1..self.cursor + taps + 1];
                        output[produced] = self.weights[start..start + taps]
                            .iter()
                            .zip(window.iter().rev())
                            .map(|(&weight, &sample)| weight * sample)
                            .sum();
                        produced += 1;
                    }
                    self.cursor += 1;
                    if self.cursor == taps {
                        self.cursor = 0;
                    }
                }
            }
            History::Stereo(history) => {
                let output = output.as_chunks_mut::<2>().0;
                for &frame in input.as_chunks::<2>().0 {
                    // Mirroring the ring keeps each window contiguous.
                    history[self.cursor] = frame;
                    history[self.cursor + taps] = frame;
                    self.phase += self.output_rate;
                    while self.phase >= self.input_rate {
                        self.phase -= self.input_rate;
                        let start = self.phase * taps;
                        let window = &history[self.cursor + 1..self.cursor + taps + 1];
                        let mut filtered = [-0.0; 2];
                        // Share coefficient reads while accumulating each
                        // channel independently from newest to oldest.
                        for (&weight, &[left, right]) in self.weights[start..start + taps]
                            .iter()
                            .zip(window.iter().rev())
                        {
                            filtered[0] += weight * left;
                            filtered[1] += weight * right;
                        }
                        output[produced] = filtered;
                        produced += 1;
                    }
                    self.cursor += 1;
                    if self.cursor == taps {
                        self.cursor = 0;
                    }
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
        let [to_native, to_graph] = Resampler::for_graph(graph_rate, native_rate, channels);
        Self {
            voice,
            channels,
            to_native,
            to_graph,
            pending: [0.0; MAX_PENDING_FRAMES * 2],
            pending_samples: delay * channels,
        }
    }

    pub(super) fn set_noise_attenuation(&mut self, maximum_db: f32) -> bool {
        self.voice.set_noise_attenuation(maximum_db)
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
        for (graph, native) in [(147, 160), (147, 80), (147, 40), (4, 1)] {
            let mono_left = Resampler::for_graph(graph, native, 1);
            let mono_right = Resampler::for_graph(graph, native, 1);
            let paired = Resampler::for_graph(graph, native, 2)
                .into_iter()
                .zip(mono_left)
                .zip(mono_right);
            for ((mut converter, mono_left), mono_right) in paired {
                let frames = left.len() * converter.output_rate / converter.input_rate;
                let mut output = vec![0.0; 2 * frames];
                assert_eq!(converter.convert(&stereo, &mut output), frames);
                for (channel, (input, mut converter)) in [(&left, mono_left), (&right, mono_right)]
                    .into_iter()
                    .enumerate()
                {
                    let mut expected = vec![0.0; frames];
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
    }

    #[test]
    fn downsampling_preserves_passband_and_rejects_an_alias() {
        fn magnitude_at(frequency: f32, sample_rate: usize, mut converter: Resampler) -> f64 {
            let input: Vec<_> = (0..sample_rate / 10)
                .map(|n| (std::f32::consts::TAU * frequency * n as f32 / sample_rate as f32).sin())
                .collect();
            let mut output = vec![0.0; input.len() * converter.output_rate / converter.input_rate];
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
            (88200, 20_000.0, 30_000.0),
            (96000, 20_000.0, 30_000.0),
            (176400, 20_000.0, 30_000.0),
            (192000, 20_000.0, 30_000.0),
        ] {
            let (graph, native) = direct_microphone_rate_ratio(graph_rate).unwrap();
            let direction = usize::from(graph < native);
            let rate = graph_rate.max(48000) as usize;
            let downsample = || {
                Resampler::for_graph(graph, native, 1)
                    .into_iter()
                    .nth(direction)
                    .unwrap()
            };
            let minimum = if graph > 3 * native { 0.64 } else { 0.69 };
            let rejection = if graph > native { 0.0022 } else { 0.015 };
            assert!((minimum..0.72).contains(&magnitude_at(passband, rate, downsample())));
            assert!(magnitude_at(stopband, rate, downsample()) < rejection);
        }
    }
}
