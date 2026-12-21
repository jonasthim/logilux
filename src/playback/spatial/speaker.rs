//! Independent surround speaker magnitude shaping, retaining the public HRTFs.
use crate::dsp::Biquad;

pub(super) struct SpeakerResponse {
    filters: [Biquad; 2],
    state: [[f64; 2]; 2],
    gain: f64,
}

impl SpeakerResponse {
    pub(super) fn new(position: usize, rate: u32) -> Self {
        // Broad input voicing fitted to aggregate native tone energies and
        // the open SADIE-II responses. Both ears and mirrored positions share
        // the same shaping, retaining the public directional information.
        let [gain, bass, midrange]: [f64; 3] = match position {
            0 | 1 => [3.2, 2.9, -0.5], // Front ±30°
            2 => [6.9, 4.0, -5.6],     // Center
            3 | 4 => [4.5, 5.9, -4.8], // 5.1 rear ±110°
            5 | 6 => [5.9, 8.8, -4.7], // 7.1 side ±90°
            7 | 8 => [3.7, 4.5, -2.2], // 7.1 rear ±150°
            _ => unreachable!("Unsupported SADIE speaker position"),
        };
        let rate = f64::from(rate);
        Self {
            filters: [
                Biquad::peaking_q(rate, 63., bass, 0.7),
                Biquad::peaking_q(rate, 500., midrange, 0.7),
            ],
            state: [[0.; 2]; 2],
            gain: 10f64.powf(gain / 20.),
        }
    }

    pub(super) fn sample(&mut self, input: f32) -> f32 {
        let mut sample = f64::from(input) * self.gain;
        for (filter, state) in self.filters.iter().zip(&mut self.state) {
            sample = filter.sample(sample, state);
        }
        sample as f32
    }
}

#[cfg(test)]
mod tests {
    use super::super::ear_responses;
    use super::*;

    fn tone_gain(position: usize, rate: u32, frequency: f64) -> f64 {
        let mut renderer = SpeakerResponse::new(position, rate);
        let mut input_energy = 0.;
        let mut output_energy = 0.;
        for frame in 0..rate / 2 {
            let phase = std::f64::consts::TAU * frequency * f64::from(frame) / f64::from(rate);
            let input = (0.07 * phase.sin()) as f32;
            let output = renderer.sample(input);
            assert!(output.is_finite());
            if frame >= rate / 4 {
                input_energy += f64::from(input).powi(2);
                output_energy += f64::from(output).powi(2);
            }
        }
        (output_energy / input_energy).sqrt()
    }

    fn original_energy(positions: &[usize], frequency: f64) -> f64 {
        let angle = std::f64::consts::TAU * frequency / 48_000.;
        let energy: f64 = positions
            .iter()
            .flat_map(|&position| ear_responses(position, 48_000))
            .map(|response| {
                let mut real = 0.;
                let mut imag = 0.;
                for (index, &tap) in response.iter().enumerate() {
                    let phase = index as f64 * angle;
                    real += f64::from(tap) * phase.cos();
                    imag += f64::from(tap) * phase.sin();
                }
                real * real + imag * imag
            })
            .sum();
        (energy / positions.len() as f64).sqrt() * 0.5
    }

    #[test]
    fn independent_validation_tones_improve_each_speaker_group_energy() {
        let frequencies = [
            50., 110., 220., 440., 880., 1760., 3520., 7040., 11000., 15000.,
        ];
        // Aggregate two-ear amplitude on a separate validation matrix. The
        // reference values average mirrored positions where present.
        let reference: [(&[usize], [f64; 10]); 5] = [
            (
                &[0, 1],
                [
                    1.15304, 0.62498, 0.52931, 0.49799, 0.83604, 0.64977, 0.88644, 0.85277,
                    0.63007, 0.62969,
                ],
            ),
            (
                &[2],
                [
                    1.19525, 0.75044, 0.49135, 0.71591, 0.63405, 0.75336, 0.97654, 0.59553,
                    0.35241, 1.01922,
                ],
            ),
            (
                &[3, 4],
                [
                    1.15382, 1.51006, 0.64252, 0.62405, 0.92875, 0.76893, 0.97024, 0.40533,
                    0.80008, 1.40298,
                ],
            ),
            (
                &[7, 8],
                [
                    1.21152, 1.12931, 0.66387, 0.48938, 0.77416, 0.85117, 0.8018, 0.36144, 0.51193,
                    0.86577,
                ],
            ),
            (
                &[5, 6],
                [
                    1.91722, 2.02379, 0.72117, 0.73053, 1.00882, 0.89541, 1.0166, 0.97752, 0.37379,
                    1.72214,
                ],
            ),
        ];
        for (positions, measured) in reference {
            let mut original_error = 0.;
            let mut shaped_error = 0.;
            for (frequency, target) in frequencies.into_iter().zip(measured) {
                let original = original_energy(positions, frequency);
                let shaped = original * tone_gain(positions[0], 48_000, frequency);
                original_error += (20. * (original / target).log10()).powi(2);
                shaped_error += (20. * (shaped / target).log10()).powi(2);
            }
            let previous = (original_error / frequencies.len() as f64).sqrt();
            let corrected = (shaped_error / frequencies.len() as f64).sqrt();
            assert!(
                corrected < previous && corrected < 5.0,
                "{positions:?}: {previous} -> {corrected} dB"
            );
        }
    }

    #[test]
    fn speaker_voicing_remains_rate_independent_in_the_audible_midrange() {
        for position in [0, 2, 3, 5, 7] {
            for frequency in [50., 440., 1760.] {
                let reference = tone_gain(position, 48_000, frequency);
                for rate in [44_100, 88_200, 96_000, 176_400, 192_000] {
                    let converted = tone_gain(position, rate, frequency);
                    let error_db = 20. * (converted / reference).log10();
                    assert!(
                        error_db.abs() < 0.2,
                        "{position}, {rate}, {frequency}: {error_db}"
                    );
                }
            }
        }
    }
}
