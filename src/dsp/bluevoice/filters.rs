use super::{EqBand, MultiBandEqSettings};

/// RBJ peaking biquads, f64 transposed direct form II. These are
/// independent standard filters, not recovered native coefficient routines.
pub(super) struct Biquad {
    b: [f64; 3],
    a: [f64; 2],
    state: [f64; 2],
    input_history: [f64; 2],
    output_history: [f64; 2],
}
impl Biquad {
    pub fn peaking(rate: f32, frequency: f32, gain: f32, q: f32) -> Self {
        let w = std::f64::consts::TAU * f64::from(frequency) / f64::from(rate);
        let amplitude = 10f64.powf(f64::from(gain) / 40.);
        let alpha = w.sin() / (2. * f64::from(q));
        let a0 = 1. + alpha / amplitude;
        Self {
            b: [
                (1. + alpha * amplitude) / a0,
                -2. * w.cos() / a0,
                (1. - alpha * amplitude) / a0,
            ],
            a: [-2. * w.cos() / a0, (1. - alpha / amplitude) / a0],
            state: [0.; 2],
            input_history: [0.; 2],
            output_history: [0.; 2],
        }
    }
    /// Reconstruct transposed state from the two previous input and output
    /// samples using the new coefficients. The running filter keeps its
    /// signal history when its parameters change.
    fn retune(&mut self, rate: f32, band: &EqBand) {
        let next = Self::peaking(rate, band.frequency, band.gain, band.q);
        self.b = next.b;
        self.a = next.a;
        let [x1, x2] = self.input_history;
        let [y1, y2] = self.output_history;
        self.state = [
            self.b[1] * x1 + self.b[2] * x2 - self.a[0] * y1 - self.a[1] * y2,
            self.b[2] * x1 - self.a[1] * y1,
        ];
    }

    pub fn sample(&mut self, x: f64) -> f64 {
        let y = self.b[0] * x + self.state[0];
        self.state[0] = self.b[1] * x - self.a[0] * y + self.state[1];
        self.state[1] = self.b[2] * x - self.a[1] * y;
        self.input_history = [x, self.input_history[0]];
        self.output_history = [y, self.output_history[0]];
        y
    }
}
pub(super) struct VoiceEq {
    filters: Option<[Biquad; 3]>,
}
impl VoiceEq {
    pub fn new(rate: f32, s: &MultiBandEqSettings) -> Self {
        Self {
            filters: s.enabled.then(|| {
                [&s.low_band_filter, &s.mid_band_filter, &s.high_band_filter]
                    .map(|band| Biquad::peaking(rate, band.frequency, band.gain, band.q))
            }),
        }
    }
    pub fn retune(&mut self, previous: &MultiBandEqSettings, next: &MultiBandEqSettings) {
        if let Some(filters) = &mut self.filters {
            for ((filter, old), new) in filters.iter_mut().zip(previous.bands()).zip(next.bands()) {
                if old != new {
                    filter.retune(48000., new);
                }
            }
        }
    }

    pub fn sample(&mut self, mut x: f64) -> f64 {
        if let Some(filters) = &mut self.filters {
            for filter in filters {
                x = filter.sample(x);
            }
        }
        x
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retuning_preserves_direct_form_input_and_output_history() {
        let initial = EqBand {
            frequency: 125.,
            gain: 7.,
            q: 1.,
        };
        let changes = [
            EqBand {
                frequency: 125.,
                gain: -6.,
                q: 1.,
            },
            EqBand {
                frequency: 180.,
                gain: -6.,
                q: 2.1,
            },
            EqBand {
                frequency: 500.,
                gain: 12.,
                q: 0.5,
            },
            EqBand {
                frequency: 5.,
                gain: -12.,
                q: 10.,
            },
        ];
        let mut filter = Biquad::peaking(48000., initial.frequency, initial.gain, initial.q);
        let (mut b, mut a) = (filter.b, filter.a);
        let (mut x, mut y) = ([0.; 2], [0.; 2]);
        for frame in 0..8192 {
            if frame > 0 && frame % 1536 == 0 && frame / 1536 <= changes.len() {
                let change = &changes[frame / 1536 - 1];
                filter.retune(48000., change);
                let next = Biquad::peaking(48000., change.frequency, change.gain, change.q);
                (b, a) = (next.b, next.a);
            }
            let input = (frame as f64 * 0.016).sin() * 0.08 + (frame as f64 * 0.49).sin() * 0.04;
            let expected = b[0] * input + b[1] * x[0] + b[2] * x[1] - a[0] * y[0] - a[1] * y[1];
            x = [input, x[0]];
            y = [expected, y[0]];
            let actual = filter.sample(input);
            assert!(
                actual.is_finite() && (expected - actual).abs() < 1e-8,
                "frame {frame}: {actual}, {expected}"
            );
        }
    }
}
