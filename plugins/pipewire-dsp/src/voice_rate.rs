//! Keep the 48 kHz voice stages on their original clock inside a 44.1 kHz graph.
use logilux::{dsp::VoiceStream, error::Result};

const TAPS: usize = 64;
const BLOCK: usize = 128;
// 44,100 and 48,000 reduce to the exact ratio 147:160.
const NATIVE_RATE: usize = 160;
const GRAPH_RATE: usize = 147;
const NATIVE_BLOCK: usize = (BLOCK * NATIVE_RATE).div_ceil(GRAPH_RATE);

struct Resampler {
    input_rate: usize,
    output_rate: usize,
    phase: usize,
    cursor: usize,
    history: [[f32; TAPS]; 2],
    weights: Vec<[f32; TAPS]>,
}

impl Resampler {
    fn new(input_rate: usize, output_rate: usize) -> Self {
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
            history: [[0.0; TAPS]; 2],
            weights,
        }
    }

    fn convert(&mut self, channels: usize, input: &[f32], output: &mut [f32]) -> usize {
        let mut produced = 0;
        for frame in input.chunks_exact(channels) {
            for (history, &sample) in self.history.iter_mut().zip(frame) {
                history[self.cursor] = sample;
            }
            self.phase += self.output_rate;
            while self.phase >= self.input_rate {
                self.phase -= self.input_rate;
                for (channel, history) in self.history[..channels].iter().enumerate() {
                    output[produced * channels + channel] = self.weights[self.phase]
                        .iter()
                        .enumerate()
                        .map(|(tap, &weight)| weight * history[(self.cursor + TAPS - tap) % TAPS])
                        .sum();
                }
                produced += 1;
            }
            self.cursor = (self.cursor + 1) % TAPS;
        }
        produced
    }
}

pub(super) struct ResampledVoice {
    voice: VoiceStream,
    channels: usize,
    to_native: Resampler,
    to_graph: Resampler,
    pending: Option<[f32; 2]>,
}

impl ResampledVoice {
    pub(super) fn new(voice: VoiceStream, channels: usize) -> Self {
        Self {
            voice,
            channels,
            to_native: Resampler::new(GRAPH_RATE, NATIVE_RATE),
            to_graph: Resampler::new(NATIVE_RATE, GRAPH_RATE),
            // Two rounded frame counts can leave one output frame pending.
            pending: Some([0.0; 2]),
        }
    }

    pub(super) fn process(&mut self, samples: &mut [f32]) -> Result<()> {
        let channels = self.channels;
        let mut native = [0.0; NATIVE_BLOCK * 2];
        let mut graph = [0.0; (BLOCK + 1) * 2];
        for samples in samples.chunks_mut(BLOCK * channels) {
            let native_frames = self.to_native.convert(channels, samples, &mut native);
            let native = &mut native[..native_frames * channels];
            self.voice.process_samples(native)?;
            let prefix = if let Some(pending) = self.pending.take() {
                graph[..channels].copy_from_slice(&pending[..channels]);
                channels
            } else {
                0
            };
            let produced = prefix
                + self
                    .to_graph
                    .convert(channels, native, &mut graph[prefix..])
                    * channels;
            // Exact rational clocks leave either no surplus or one queued frame.
            debug_assert!(produced == samples.len() || produced == samples.len() + channels);
            // Reconstruction can overshoot even when the voice chain is bounded.
            for (sample, &converted) in samples.iter_mut().zip(&graph) {
                *sample = converted.clamp(-1.0, 1.0);
            }
            self.pending = (produced > samples.len()).then(|| {
                let mut pending = [0.0; 2];
                pending[..channels].copy_from_slice(&graph[samples.len()..produced]);
                pending
            });
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn downsampling_preserves_passband_and_rejects_an_alias() {
        fn magnitude_at(frequency: f32) -> f64 {
            let input: Vec<_> = (0..4800)
                .map(|n| (std::f32::consts::TAU * frequency * n as f32 / 48000.0).sin())
                .collect();
            let mut converter = Resampler::new(NATIVE_RATE, GRAPH_RATE);
            let mut output = [0.0; 4410];
            assert_eq!(converter.convert(1, &input, &mut output), output.len());
            let analysis = &output[441..];
            let power: f64 = analysis
                .iter()
                .map(|&sample| f64::from(sample).powi(2))
                .sum();
            (power / analysis.len() as f64).sqrt()
        }
        assert!((0.69..0.72).contains(&magnitude_at(12_000.0)));
        assert!(magnitude_at(23_000.0) < 0.015);
    }
}
