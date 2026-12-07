use super::MultiBandEqSettings;

/// RBJ peaking/band-pass biquads, f64 transposed direct form II. These are
/// independent standard filters, not recovered native coefficient routines.
pub(super) struct Biquad {
    b: [f64; 3],
    a: [f64; 2],
    state: [f64; 2],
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
        }
    }
    pub fn bandpass(rate: f32, frequency: f32, q: f32) -> Self {
        let w = std::f64::consts::TAU * f64::from(frequency) / f64::from(rate);
        let alpha = w.sin() / (2. * f64::from(q));
        let a0 = 1. + alpha;
        Self {
            b: [alpha / a0, 0., -alpha / a0],
            a: [-2. * w.cos() / a0, (1. - alpha) / a0],
            state: [0.; 2],
        }
    }
    pub fn sample(&mut self, x: f64) -> f64 {
        let y = self.b[0] * x + self.state[0];
        self.state[0] = self.b[1] * x - self.a[0] * y + self.state[1];
        self.state[1] = self.b[2] * x - self.a[1] * y;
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
    pub fn sample(&mut self, mut x: f64) -> f64 {
        if let Some(filters) = &mut self.filters {
            for filter in filters {
                x = filter.sample(x);
            }
        }
        x
    }
}
