//! Shared 48 kHz peak tracking and gain smoothing for the measured cleanup stages.

pub(super) const BLOCK: usize = 32;
const HISTORY: usize = 37;

fn coefficient(ms: f32) -> f32 {
    if ms <= 0.0 {
        return 1.0;
    }
    let exponent = -1.0_f32 / ((1500.0_f32 * ms) / 1000.0_f32);
    1.0 - f64::from(exponent).exp() as f32
}
pub(super) fn decibels(peak: f32) -> f32 {
    // Round the logarithm before multiplying. The wider logarithm avoids the
    // extra glibc-dependent differences found by the Ubuntu 22.04 comparison.
    (f64::from(peak.max(f32::MIN_POSITIVE)).log10() as f32) * 20.0
}
pub(super) fn linear(db: f32) -> f32 {
    10.0_f64.powf(f64::from(db * 0.05_f32)) as f32
}
pub(super) fn peak(samples: &[f32]) -> f32 {
    samples.iter().copied().map(f32::abs).fold(0.0, f32::max)
}
pub(super) struct Level {
    peaks: [f32; HISTORY],
    write: usize,
    recent: usize,
}
impl Level {
    pub(super) fn new() -> Self {
        Self {
            peaks: [0.0; HISTORY],
            write: 0,
            recent: 0,
        }
    }
    pub(super) fn observe(&mut self, value: f32) -> f32 {
        self.peaks[self.write] = value;
        self.write = (self.write + 1) % HISTORY;
        let maximum = self.peaks.iter().copied().fold(0.0_f32, f32::max);
        // Keep physical ring order and separate float32 additions.
        let total = self.peaks.iter().copied().fold(0.0_f32, |a, b| a + b);
        let scaled = maximum * HISTORY as f32;
        if scaled > total * 3.0 {
            self.recent = 2;
        } else if scaled > total * 2.75 {
            self.recent = 4;
        } else if scaled > total * 2.5 {
            self.recent = 8;
        }
        if self.recent == 0 {
            return maximum;
        }
        let count = self.recent.min(HISTORY);
        let mut observed = 0.0_f32;
        for age in 0..count {
            observed = observed.max(self.peaks[(self.write + HISTORY - 1 - age) % HISTORY]);
        }
        self.recent = if count + 1 >= HISTORY { 0 } else { count + 1 };
        observed
    }
}
pub(super) struct Smooth {
    value: f32,
    up: f32,
    down: f32,
}
impl Smooth {
    pub(super) fn new(up_ms: f32, down_ms: f32) -> Self {
        Self {
            value: 1.0,
            up: coefficient(up_ms),
            down: coefficient(down_ms),
        }
    }
    pub(super) fn retune(&mut self, up_ms: f32, down_ms: f32) {
        self.up = coefficient(up_ms);
        self.down = coefficient(down_ms);
    }

    pub(super) fn apply(&mut self, target: f32) -> f32 {
        self.follow(target, target > self.value)
    }

    pub(super) fn apply_with_hysteresis(&mut self, target: f32, threshold: f32) -> f32 {
        self.follow(target, target >= self.value * threshold)
    }

    fn follow(&mut self, target: f32, opening: bool) -> f32 {
        let k = if opening { self.up } else { self.down };
        self.value = (1.0 - k) * self.value + k * target;
        self.value
    }
}
