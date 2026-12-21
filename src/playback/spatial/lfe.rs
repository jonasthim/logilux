//! Independent centered LFE response fitted to aggregate PRO X 2 measurements.
use crate::dsp::Biquad;

pub(super) struct LfeResponse {
    sections: [Biquad; 5],
    state: [[f64; 2]; 5],
    gain: f64,
}

impl LfeResponse {
    pub(super) fn new(rate: u32) -> Self {
        let rate = f64::from(rate);
        // Standard biquads fitted to measured tone amplitudes, including a
        // bass resonance and the narrow attenuation near 140 Hz. Coefficients
        // are designed for the current graph rate, so the frequency response
        // stays in physical Hz when the graph clock changes.
        Self {
            sections: [
                high_pass(rate, 10.5, 0.668),
                low_pass(rate, 63.4, 1.354),
                Biquad::peaking_q(rate, 92.6, 35., 0.338),
                Biquad::peaking_q(rate, 140.75, -11.5, 11.25),
                high_shelf(rate, 417., 24.4, 0.931),
            ],
            state: [[0.; 2]; 5],
            gain: 10f64.powf(-26.5 / 20.),
        }
    }

    pub(super) fn sample(&mut self, input: f32) -> f32 {
        let mut sample = f64::from(input) * self.gain;
        for (section, state) in self.sections.iter().zip(&mut self.state) {
            sample = section.sample(sample, state);
        }
        sample as f32
    }
}

fn high_pass(rate: f64, frequency: f64, q: f64) -> Biquad {
    let (sin, cos) = (std::f64::consts::TAU * frequency / rate).sin_cos();
    let alpha = sin / (2. * q);
    Biquad::normalized(
        [(1. + cos) / 2., -(1. + cos), (1. + cos) / 2.],
        [1. + alpha, -2. * cos, 1. - alpha],
    )
}

fn low_pass(rate: f64, frequency: f64, q: f64) -> Biquad {
    let (sin, cos) = (std::f64::consts::TAU * frequency / rate).sin_cos();
    let alpha = sin / (2. * q);
    Biquad::normalized(
        [(1. - cos) / 2., 1. - cos, (1. - cos) / 2.],
        [1. + alpha, -2. * cos, 1. - alpha],
    )
}

fn high_shelf(rate: f64, frequency: f64, gain: f64, q: f64) -> Biquad {
    let (sin, cos) = (std::f64::consts::TAU * frequency / rate).sin_cos();
    let amplitude = 10f64.powf(gain / 40.);
    let sum = amplitude + 1.;
    let difference = amplitude - 1.;
    let slope = amplitude.sqrt() * sin / q;
    Biquad::normalized(
        [
            amplitude * (sum + difference * cos + slope),
            -2. * amplitude * (difference + sum * cos),
            amplitude * (sum + difference * cos - slope),
        ],
        [
            sum - difference * cos + slope,
            2. * (difference - sum * cos),
            sum - difference * cos - slope,
        ],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn measured_lfe_tones_hold_across_supported_graph_rates() {
        // Native tone measurements at two input amplitudes, including the
        // fitted attenuation near 140 Hz and independent validation tones.
        let reference = [
            (30., 0.4178),
            (50., 1.0756),
            (70., 1.7483),
            (90., 1.6049),
            (110., 0.8347),
            (140., 0.0713),
            (180., 0.1008),
            (300., 0.0283),
            (750., 0.0115),
            (1500., 0.00328),
        ];
        for rate in [44_100, 48_000, 88_200, 96_000, 176_400, 192_000] {
            for (frequency, measured) in reference {
                let mut filter = LfeResponse::new(rate);
                let mut input_energy = 0.;
                let mut output_energy = 0.;
                for frame in 0..rate {
                    let input = (0.1
                        * (std::f64::consts::TAU * frequency * f64::from(frame) / f64::from(rate))
                            .sin()) as f32;
                    let output = filter.sample(input);
                    assert!(output.is_finite());
                    if frame >= rate / 2 {
                        input_energy += f64::from(input).powi(2);
                        output_energy += f64::from(output).powi(2);
                    }
                }
                let amplitude = (output_energy / input_energy).sqrt();
                let error_db = 20. * (amplitude / measured).log10();
                assert!(
                    error_db.abs() < 2.5,
                    "{rate} Hz, {frequency} Hz: {amplitude}, {error_db} dB"
                );
            }
        }
    }
}
