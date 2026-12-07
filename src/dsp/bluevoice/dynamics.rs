use super::filters::Biquad;
use super::{BandCompressorSettings, GatingCompressorSettings};

fn linear(db: f32) -> f64 {
    10f64.powf(f64::from(db) / 20.)
}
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
pub(super) struct Gate {
    threshold: f64,
    floor: f64,
    hold: usize,
    remaining: usize,
    detector: f64,
    decay: f64,
    gain: GainEnvelope,
}
impl Gate {
    pub fn new(rate: f32, s: &GatingCompressorSettings) -> Self {
        let floor = linear(s.noise_gate_max_attenuation);
        Self {
            threshold: linear(s.noise_gate_threshold),
            floor,
            hold: (f64::from(rate) * f64::from(s.noise_gate_hold_time) / 1000.).round() as usize,
            remaining: 0,
            detector: 0.,
            decay: coefficient(rate, 5.),
            gain: GainEnvelope::new(rate, s.noise_gate_attack, s.noise_gate_release, floor),
        }
    }
    pub fn sample(&mut self, x: f64) -> f64 {
        self.detector = x.abs().max(self.detector * self.decay);
        let open = if self.detector >= self.threshold {
            self.remaining = self.hold;
            true
        } else if self.remaining > 0 {
            self.remaining -= 1;
            true
        } else {
            false
        };
        let target = if open { 1. } else { self.floor };
        x * self.gain.follow(target, open)
    }
}
pub(super) struct Compressor {
    threshold: f64,
    ratio: f64,
    pre: f64,
    post: f64,
    detector: f64,
    decay: f64,
    gain_db: GainEnvelope,
}
impl Compressor {
    pub fn new(rate: f32, s: &GatingCompressorSettings) -> Self {
        Self {
            threshold: f64::from(s.compressor_threshold),
            ratio: f64::from(s.compressor_ratio),
            pre: linear(s.compressor_pre_gain),
            post: linear(s.compressor_post_gain),
            detector: 0.,
            decay: coefficient(rate, 5.),
            gain_db: GainEnvelope::new(rate, s.compressor_attack, s.compressor_release, 0.),
        }
    }
    pub fn sample(&mut self, x: f64) -> f64 {
        let x = x * self.pre;
        self.detector = x.abs().max(self.detector * self.decay);
        let level = decibels(self.detector);
        let target = -(level - self.threshold).max(0.) * (1. - 1. / self.ratio);
        let gain = self.gain_db.follow(target, target < self.gain_db.value);
        x * 10f64.powf(gain / 20.) * self.post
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
