//! Independent stereo virtualization and Traditional voicing.
use super::spatial::{dot, ear_responses};
use crate::{dsp::Equalizer, error::Result, model::StereoPresentation};

// The two open SADIE-II speaker pairs are at ±30° and ±90°. Near/far
// gain fits use the geometric mean of the ten measured tone ratios.
const POSITIONS: [[usize; 2]; 2] = [[0, 1], [5, 6]];
const EAR_GAINS: [[f32; 2]; 2] = [[0.76, 0.89], [0.74, 1.36]];
// The independent Traditional profile uses the existing octave EQ and a
// fixed broadband gain. No vendor filter coefficients or responses are used.
const TRADITIONAL_EQ: [f32; 10] = [0.5, 2., 3.3125, -0.75, 0., 0., 0., 0., 0., 0.];
const TRADITIONAL_GAIN: f32 = 0.768;

pub struct StereoPresentationStream {
    taps: [[[Box<[f32]>; 2]; 2]; 2],
    history: [Box<[f32]>; 2],
    cursor: usize,
    traditional: Equalizer,
    weight: [f32; 4],
    target: StereoPresentation,
    transition_frames: u32,
    remaining: u32,
}

impl StereoPresentationStream {
    pub fn new(rate: u32, presentation: StereoPresentation) -> Result<Self> {
        let traditional = Equalizer::new(f64::from(rate), 2, TRADITIONAL_EQ)?;
        let taps =
            POSITIONS.map(|positions| positions.map(|position| ear_responses(position, rate)));
        let length = taps[0][0][0].len();
        let mut weight = [0.; 4];
        weight[presentation as usize] = 1.;
        Ok(Self {
            taps,
            history: std::array::from_fn(|_| vec![0.; length * 2].into_boxed_slice()),
            cursor: 0,
            traditional,
            weight,
            target: presentation,
            // Fade only transitions; a stable Off mode is sample-transparent.
            transition_frames: (rate / 100).max(1),
            remaining: 0,
        })
    }

    pub fn set_presentation(&mut self, presentation: StereoPresentation) {
        if self.target == presentation {
            return;
        }
        if presentation == StereoPresentation::Traditional
            && self.weight[StereoPresentation::Traditional as usize] == 0.
        {
            self.traditional.set_bypass(false);
        }
        self.target = presentation;
        self.remaining = self.transition_frames;
    }

    pub fn render_frame(&mut self, input: [f32; 2]) -> [f32; 2] {
        let length = self.taps[0][0][0].len();
        self.cursor = self.cursor.checked_sub(1).unwrap_or(length - 1);
        // Keep filter history bounded even while Off is warming the renderer.
        // The stable Off path still returns the original finite frame below.
        let bounded = input.map(|sample| sample.clamp(-8., 8.));
        for (history, sample) in self.history.iter_mut().zip(bounded) {
            history[self.cursor] = sample;
            history[self.cursor + length] = sample;
        }
        if self.remaining > 0 {
            for (index, weight) in self.weight.iter_mut().enumerate() {
                let target = if index == self.target as usize {
                    1.
                } else {
                    0.
                };
                *weight += (target - *weight) / self.remaining as f32;
            }
            self.remaining -= 1;
        }
        if self.weight[0] == 1. {
            return input;
        }

        let mut output = bounded.map(|sample| sample * self.weight[0]);
        for (mode, taps) in self.taps.iter().enumerate() {
            let weight = self.weight[mode + 1];
            if weight == 0. {
                continue;
            }
            let [near, far] = EAR_GAINS[mode];
            for (channel, (history, response)) in self.history.iter().zip(taps).enumerate() {
                let recent = &history[self.cursor..self.cursor + length];
                for (ear, sum) in output.iter_mut().enumerate() {
                    let gain = if ear == channel { near } else { far };
                    *sum += weight * gain * dot(recent, &response[ear]);
                }
            }
        }
        let traditional_weight = self.weight[StereoPresentation::Traditional as usize];
        if traditional_weight > 0. {
            let mut traditional = bounded.map(|sample| sample * TRADITIONAL_GAIN);
            // The input is a finite stereo frame as required by the audio adapter.
            let _ = self.traditional.process_in_place(&mut traditional);
            for (sum, sample) in output.iter_mut().zip(traditional) {
                *sum += traditional_weight * sample;
            }
        }
        let peak = output[0].abs().max(output[1].abs()).max(1.);
        output.map(|sample| sample / peak)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn off_remains_transparent_and_traditional_keeps_channels_separate() {
        for rate in [44_100, 48_000, 96_000, 192_000] {
            let mut renderer =
                StereoPresentationStream::new(rate, StereoPresentation::Off).unwrap();
            assert_eq!(renderer.render_frame([0.3, -0.6]), [0.3, -0.6]);
            renderer.set_presentation(StereoPresentation::Traditional);
            for _ in 0..rate / 100 {
                renderer.render_frame([0.; 2]);
            }
            let output: Vec<_> = (0..4096)
                .map(|frame| renderer.render_frame([if frame == 0 { 0.1 } else { 0. }, 0.]))
                .collect();
            assert!(output.iter().all(|sample| sample[1] == 0.));
            assert!(output.iter().any(|sample| sample[0] != 0.));
            renderer.set_presentation(StereoPresentation::Off);
            for _ in 0..rate / 100 {
                renderer.render_frame([0.; 2]);
            }
            assert_eq!(renderer.render_frame([0.3, -0.6]), [0.3, -0.6]);
        }
    }

    #[test]
    fn large_finite_pcm_stays_bounded_across_presentation_changes() {
        let overloads = [
            [f32::MAX, f32::MAX],
            [f32::MIN, f32::MAX],
            [f32::MAX, f32::MIN],
        ];
        for rate in [48_000, 192_000] {
            let mut renderer =
                StereoPresentationStream::new(rate, StereoPresentation::Off).unwrap();
            for frame in overloads.into_iter().cycle().take(2048) {
                assert_eq!(renderer.render_frame(frame), frame);
            }
            for mode in [
                StereoPresentation::Front,
                StereoPresentation::Wide,
                StereoPresentation::Traditional,
            ] {
                renderer.set_presentation(mode);
                for frame in overloads.into_iter().cycle().take(rate as usize / 50) {
                    assert!(
                        renderer
                            .render_frame(frame)
                            .into_iter()
                            .all(|sample| sample.is_finite() && sample.abs() <= 1.)
                    );
                }
            }
            renderer.set_presentation(StereoPresentation::Off);
            for _ in 0..rate / 100 {
                assert!(
                    renderer
                        .render_frame([0.; 2])
                        .into_iter()
                        .all(f32::is_finite)
                );
            }
            assert_eq!(renderer.render_frame(overloads[0]), overloads[0]);
        }
    }

    #[test]
    fn traditional_steadystate_voicing_matches_the_measured_low_and_midrange_balance() {
        let rate = 48_000;
        let ratios = [63., 125., 250., 1000., 8000.].map(|hz| {
            let mut renderer =
                StereoPresentationStream::new(rate, StereoPresentation::Traditional).unwrap();
            let mut input_energy = 0.;
            let mut output_energy = 0.;
            for frame in 0..24_000 {
                let sample = 0.1 * (std::f32::consts::TAU * hz * frame as f32 / rate as f32).sin();
                let output = renderer.render_frame([sample, 0.]);
                if frame >= 12_000 {
                    input_energy += sample * sample;
                    output_energy += output[0] * output[0];
                }
            }
            (output_energy / input_energy).sqrt()
        });
        for (observed, expected) in ratios.into_iter().zip([1.105, 1.194, 0.796, 0.768, 0.768]) {
            assert!(
                (observed / expected - 1.).abs() < 0.08,
                "{observed} vs {expected}"
            );
        }
    }

    #[test]
    fn front_and_wide_have_distinct_cross_ear_response() {
        for rate in [44_100, 48_000, 88_200, 96_000, 176_400, 192_000] {
            let energies = [StereoPresentation::Front, StereoPresentation::Wide].map(|mode| {
                let mut renderer = StereoPresentationStream::new(rate, mode).unwrap();
                let mut energy = [0.; 2];
                for frame in 0..2048 {
                    let result = renderer.render_frame([if frame == 0 { 0.1 } else { 0. }, 0.]);
                    for (energy, sample) in energy.iter_mut().zip(result) {
                        *energy += sample * sample;
                    }
                }
                assert!(energy[0] > energy[1] && energy[1] > 0.);
                energy
            });
            assert!(energies[1][0] / energies[1][1] > energies[0][0] / energies[0][1]);
        }
    }
}
