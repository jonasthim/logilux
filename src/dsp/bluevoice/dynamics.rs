use super::BandCompressorSettings;
use super::filters::Biquad;

fn decibels(amplitude: f64) -> f64 {
    20. * amplitude.max(1e-20).log10()
}
fn coefficient(rate: f32, ms: f32) -> f64 {
    if ms == 0. {
        0.
    } else {
        (-1000. / (f64::from(rate) * f64::from(ms))).exp()
    }
}
struct GainEnvelope {
    value: f64,
    attack: f64,
    release: f64,
}
impl GainEnvelope {
    fn new(rate: f32, attack: f32, release: f32, initial: f64) -> Self {
        Self {
            value: initial,
            attack: coefficient(rate, attack),
            release: coefficient(rate, release),
        }
    }
    fn follow(&mut self, target: f64, opening: bool) -> f64 {
        let c = if opening { self.attack } else { self.release };
        self.value = target + c * (self.value - target);
        self.value
    }
}
pub(super) struct BandReducer {
    band: Biquad,
    threshold: f64,
    floor: f64,
    detector: f64,
    decay: f64,
    gain_db: GainEnvelope,
}
impl BandReducer {
    pub fn new(rate: f32, s: &BandCompressorSettings) -> Self {
        Self {
            band: Biquad::bandpass(rate, s.frequency, s.width),
            threshold: f64::from(s.threshold),
            floor: f64::from(s.max_attenuation),
            detector: 0.,
            decay: coefficient(rate, 5.),
            gain_db: GainEnvelope::new(rate, s.attack, s.release, 0.),
        }
    }
    pub fn sample(&mut self, x: f64) -> f64 {
        let band = self.band.sample(x);
        self.detector = band.abs().max(self.detector * self.decay);
        let target = (self.threshold - decibels(self.detector)).clamp(self.floor, 0.);
        let gain = self.gain_db.follow(target, target < self.gain_db.value);
        // Only subtract the selected band. Out-of-band speech remains intact.
        x + (10f64.powf(gain / 20.) - 1.) * band
    }
}
