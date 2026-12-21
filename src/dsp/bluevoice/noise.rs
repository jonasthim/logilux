//! Original streaming implementation of the measured 48 kHz noise band model.
//! The sample adapter buffers one 256-frame block beyond the reference delay.
use super::NoiseReductionSettings;
use std::sync::OnceLock;
const SIZE: usize = 1024;
pub(super) const BUFFERED_LATENCY: usize = SIZE;
const HOP: usize = SIZE / 2;
const BLOCK: usize = 256;
const BANDS: usize = 32;
const RATE: usize = 48_000;
const STARTUP_GROUPS: usize = 8;
const STARTUP_WINDOW_HOPS: usize = 8;
const STARTUP_WINDOWS: usize = 3;
const BROADBAND_STARTUP_WINDOWS: usize = 2;
pub(super) const REFERENCE_RELEASE_MS: f32 = 270.;
#[derive(Clone, Copy, Default)]
struct Complex {
    re: f64,
    im: f64,
}
impl Complex {
    fn multiply(self, other: Self) -> Self {
        Self {
            re: self.re * other.re - self.im * other.im,
            im: self.re * other.im + self.im * other.re,
        }
    }
}
struct Transform {
    reversed: [usize; SIZE],
    phases: [[Complex; SIZE - 1]; 2],
}

impl Transform {
    fn new() -> Self {
        Self {
            reversed: std::array::from_fn(|i| i.reverse_bits() >> (usize::BITS - SIZE.ilog2())),
            phases: [Self::phases(false), Self::phases(true)],
        }
    }

    fn phases(inverse: bool) -> [Complex; SIZE - 1] {
        let mut phases = [Complex::default(); SIZE - 1];
        let mut half = 1;
        while half <= HOP {
            let size = half * 2;
            let angle = std::f64::consts::TAU / size as f64 * if inverse { 1. } else { -1. };
            let step = Complex {
                re: angle.cos(),
                im: angle.sin(),
            };
            let mut phase = Complex { re: 1., im: 0. };
            // Use the same recurrence and rounding as the original transform.
            for slot in &mut phases[half - 1..size - 1] {
                *slot = phase;
                phase = phase.multiply(step);
            }
            half = size;
        }
        phases
    }

    fn fft(&self, data: &mut [Complex; SIZE], inverse: bool) {
        for (i, &reversed) in self.reversed.iter().enumerate() {
            if i < reversed {
                data.swap(i, reversed);
            }
        }
        let phases = &self.phases[usize::from(inverse)];
        let mut half = 1;
        while half <= HOP {
            let size = half * 2;
            let factors = &phases[half - 1..size - 1];
            for group in data.chunks_mut(size) {
                let (evens, odds) = group.split_at_mut(half);
                for ((even, odd), &phase) in evens.iter_mut().zip(odds).zip(factors) {
                    let before = *even;
                    let rotated = odd.multiply(phase);
                    *even = Complex {
                        re: before.re + rotated.re,
                        im: before.im + rotated.im,
                    };
                    *odd = Complex {
                        re: before.re - rotated.re,
                        im: before.im - rotated.im,
                    };
                }
            }
            half = size;
        }
        if inverse {
            for value in data {
                value.re /= SIZE as f64;
                value.im /= SIZE as f64;
            }
        }
    }
}

#[derive(Clone, Copy)]
struct Weight {
    lower: usize,
    upper: usize,
    above: f64,
}

fn make_weights() -> [Weight; HOP] {
    let centers: [f64; BANDS] = std::array::from_fn(|i| {
        SIZE as f64 * 700. / 44_100.
            * ((i + 1) as f64 / 33. * (22_050.0_f64 / 700.).ln_1p()).exp_m1()
    });
    std::array::from_fn(|bin| {
        let position = bin as f64;
        let upper = centers.partition_point(|center| *center < position);
        let lower = upper.saturating_sub(1);
        let upper = upper.min(BANDS - 1);
        let above = if lower == upper {
            0.
        } else {
            (position - centers[lower]) / (centers[upper] - centers[lower])
        };
        Weight {
            lower,
            upper,
            above,
        }
    })
}

#[derive(Clone, Copy)]
struct Envelope {
    values: [f64; BANDS],
    up: f64,
    down: f64,
}

impl Envelope {
    fn coefficient(ms: f64) -> f64 {
        let frame_rate = (RATE / SIZE * 2) as f64;
        if ms == 0. {
            1.
        } else {
            -(-1000. / (frame_rate * ms)).exp_m1()
        }
    }

    fn new(initial: f64, up_ms: f64, down_ms: f64) -> Self {
        Self {
            values: [initial; BANDS],
            up: Self::coefficient(up_ms),
            down: Self::coefficient(down_ms),
        }
    }

    fn advance(&mut self, band: usize, target: f64) -> f64 {
        let value = &mut self.values[band];
        let coefficient = if target > *value { self.up } else { self.down };
        *value += coefficient * (target - *value);
        *value
    }
}

struct StartupNoise {
    warm_hold: Envelope,
    warm_quick: Envelope,
    power: [f64; STARTUP_GROUPS],
    minimum: [f64; STARTUP_GROUPS],
    maximum: [f64; STARTUP_GROUPS],
    hops: usize,
    active: bool,
}

impl StartupNoise {
    fn new(warm_hold: Envelope, warm_quick: Envelope) -> Self {
        Self {
            warm_hold,
            warm_quick,
            power: [0.; STARTUP_GROUPS],
            minimum: [f64::INFINITY; STARTUP_GROUPS],
            maximum: [0.; STARTUP_GROUPS],
            hops: 0,
            active: false,
        }
    }

    fn advance_estimate(&mut self, levels: &[f64; BANDS]) {
        for (i, &level) in levels.iter().enumerate() {
            self.warm_hold.advance(i, level);
            self.warm_quick.advance(i, level);
        }
    }

    fn observe(&mut self, energy: &[f64; BANDS]) -> bool {
        for (i, &band_energy) in energy.iter().enumerate() {
            self.power[i / (BANDS / STARTUP_GROUPS)] += band_energy;
        }
        self.hops += 1;
        if !self.hops.is_multiple_of(STARTUP_WINDOW_HOPS) {
            return false;
        }
        for (i, power) in self.power.iter_mut().enumerate() {
            self.minimum[i] = self.minimum[i].min(*power);
            self.maximum[i] = self.maximum[i].max(*power);
            *power = 0.;
        }
        let windows = self.hops / STARTUP_WINDOW_HOPS;
        // An early decision needs stable power across the entire spectrum.
        // Allow about 2 dB of variation in that case, or 4 dB after 256 ms.
        if windows == BROADBAND_STARTUP_WINDOWS && self.steady(1.6, STARTUP_GROUPS) {
            self.active = false;
            return true;
        }
        if windows < STARTUP_WINDOWS {
            return false;
        }
        self.active = false;
        self.steady(2.5, 1)
    }

    fn steady(&self, max_ratio: f64, min_groups: usize) -> bool {
        let peak = self.maximum.iter().copied().fold(0., f64::max);
        let mut significant = 0;
        for (low, high) in self.minimum.into_iter().zip(self.maximum) {
            if high > peak / 256. {
                if high > max_ratio * low {
                    return false;
                }
                significant += 1;
            }
        }
        significant >= min_groups
    }
}

pub(super) struct NoiseReducer {
    transform: &'static Transform,
    input: [f64; SIZE],
    window: [f64; SIZE],
    spectrum: [Complex; SIZE],
    output: [f64; HOP],
    overlap: [f64; HOP],
    weights: [Weight; HOP],
    written: usize,
    read: usize,
    muted_samples: usize,
    received_signal: bool,
    startup: StartupNoise,
    low_hold: Envelope,
    quick_fall: Envelope,
    quick_gain: Envelope,
    slow_gain: Envelope,
    last_limit: [f64; BANDS],
    sensitivity: f64,
    bias: f64,
    depth: f64,
}

impl NoiseReducer {
    pub fn new(rate: f32, settings: &NoiseReductionSettings) -> Self {
        debug_assert_eq!(rate, RATE as f32);
        static TRANSFORM: OnceLock<Transform> = OnceLock::new();
        let low_hold = Envelope::new(-60., 5000., 1250.);
        let quick_fall = Envelope::new(-60., 5000., 50.);
        Self {
            transform: TRANSFORM.get_or_init(Transform::new),
            input: [0.; SIZE],
            window: std::array::from_fn(|i| {
                (std::f64::consts::PI * (i as f64 + 0.5) / SIZE as f64).sin()
            }),
            spectrum: [Complex::default(); SIZE],
            output: [0.; HOP],
            overlap: [0.; HOP],
            weights: make_weights(),
            written: SIZE - BLOCK,
            read: HOP,
            muted_samples: SIZE,
            received_signal: false,
            startup: StartupNoise::new(low_hold, quick_fall),
            low_hold,
            quick_fall,
            quick_gain: Envelope::new(1., 0., 100.),
            // Keep the measured 100 ms opening time at the standard profile
            // value. Logilux also lets a profile adjust the gain recovery.
            slow_gain: Envelope::new(1., Self::opening_time_ms(settings.release), 1000.),
            last_limit: [0.; BANDS],
            sensitivity: f64::from(settings.sensitivity),
            bias: f64::from(settings.bias),
            depth: 1. - 10_f64.powf(f64::from(settings.max_attenuation) / 20.),
        }
    }

    fn opening_time_ms(release: f32) -> f64 {
        100. * f64::from(release) / f64::from(REFERENCE_RELEASE_MS)
    }

    /// Change the noise parameters without discarding the learned estimate,
    /// buffered PCM, overlap or the current gain envelopes.
    pub(super) fn update(&mut self, settings: &NoiseReductionSettings) {
        self.sensitivity = f64::from(settings.sensitivity);
        self.bias = f64::from(settings.bias);
        self.depth = 1. - 10_f64.powf(f64::from(settings.max_attenuation) / 20.);
        self.slow_gain.up = Envelope::coefficient(Self::opening_time_ms(settings.release));
    }

    pub fn sample(&mut self, value: f64, muted: bool) -> f64 {
        self.received_signal |= !muted;
        self.muted_samples = if muted {
            (self.muted_samples + 1).min(SIZE)
        } else {
            0
        };
        let output = self.output.get(self.read).copied().unwrap_or_default();
        self.read = (self.read + 1).min(HOP);
        self.input[self.written] = value;
        self.written += 1;
        if self.written == SIZE {
            self.frame();
            self.input.copy_within(HOP.., 0);
            self.written = HOP;
            self.read = 0;
        }
        output
    }

    fn frame(&mut self) {
        // Before the first signal, advance the trackers through digital silence.
        // After the first signal, keep the estimate during a mute, even while
        // filtering the tail from the high-pass stage.
        let muted = self.muted_samples == SIZE;
        let hold_estimate = muted && self.received_signal;
        if muted {
            self.startup.active = !hold_estimate;
        }
        if muted && self.input.iter().all(|&sample| sample == 0.) {
            if !hold_estimate {
                self.update_gains([-144.; BANDS]);
            }
            self.output.copy_from_slice(&self.overlap);
            self.overlap.fill(0.);
            return;
        }
        for (i, bin) in self.spectrum.iter_mut().enumerate() {
            *bin = Complex {
                re: self.input[i] * self.window[i],
                im: 0.,
            };
        }
        self.transform.fft(&mut self.spectrum, false);
        if !hold_estimate {
            let mut band_energy = [0.; BANDS];
            for (bin, weight) in self.spectrum.iter().zip(&self.weights) {
                let energy = bin.re * bin.re + bin.im * bin.im;
                band_energy[weight.lower] += (1. - weight.above) * energy;
                band_energy[weight.upper] += weight.above * energy;
            }
            let normalization = f64::from(20_f32 * (HOP as f32).log10());
            let levels = band_energy.map(|energy| {
                (10. * energy.max(f64::from(f32::MIN_POSITIVE)).log10() - normalization).max(-144.)
            });
            if !muted && self.startup.active {
                if self.startup.observe(&band_energy) {
                    // update_gains advances the copied estimates for this frame.
                    self.low_hold.values = self.startup.warm_hold.values;
                    self.quick_fall.values = self.startup.warm_quick.values;
                } else if self.startup.active {
                    self.startup.advance_estimate(&levels);
                }
            }
            self.update_gains(levels);
        }
        let gains: [f64; BANDS] = std::array::from_fn(|band| {
            self.quick_gain.values[band].min(self.slow_gain.values[band])
        });
        for (i, weight) in self.weights.iter().enumerate() {
            let scale =
                (1. - weight.above) * gains[weight.lower] + weight.above * gains[weight.upper];
            self.spectrum[i].re *= scale;
            self.spectrum[i].im *= scale;
            if i > 0 {
                self.spectrum[SIZE - i] = Complex {
                    re: self.spectrum[i].re,
                    im: -self.spectrum[i].im,
                };
            }
        }
        self.spectrum[HOP] = Complex::default();
        self.transform.fft(&mut self.spectrum, true);
        for i in 0..HOP {
            self.output[i] = self.overlap[i] + self.spectrum[i].re * self.window[i];
            self.overlap[i] = self.spectrum[HOP + i].re * self.window[HOP + i];
        }
    }

    fn update_gains(&mut self, levels: [f64; BANDS]) {
        for (band, level) in levels.into_iter().enumerate() {
            let held = self.low_hold.advance(band, level);
            let quick = self.quick_fall.advance(band, level);
            let threshold = quick + ((held - quick) * self.bias).min(self.sensitivity);
            let delta = if level > threshold {
                threshold - 1. - level
            } else {
                0.
            };
            let depth = self.depth * 10_f64.powf(delta.min(self.last_limit[band]) / 20.);
            self.last_limit[band] = delta;
            let target = 1. - depth;
            self.quick_gain.advance(band, target);
            self.slow_gain.advance(band, target);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn live_noise_update_retains_calibration_buffers_and_gain_history() {
        let mut settings = crate::dsp::bluevoice::presets()[0]
            .settings
            .noise_reduction
            .clone();
        settings.enabled = true;
        let mut reducer = NoiseReducer::new(48000., &settings);
        let mut rng = 21_u32;
        for frame in 0..65537 {
            rng = rng.wrapping_mul(1664525).wrapping_add(1013904223);
            let noise = (f64::from(rng >> 8) / 8388608. - 1.) * 0.02;
            let tone = if frame > 48000 {
                (frame as f64 * 0.13).sin() * 0.05
            } else {
                0.
            };
            reducer.sample(noise + tone, false);
        }
        let buffered = (
            reducer.input,
            reducer.output,
            reducer.overlap,
            reducer.written,
            reducer.read,
        );
        let estimates = (
            reducer.low_hold.values,
            reducer.quick_fall.values,
            reducer.startup.warm_hold.values,
            reducer.startup.warm_quick.values,
        );
        let gains = (
            reducer.quick_gain.values,
            reducer.slow_gain.values,
            reducer.last_limit,
        );
        let startup = (
            reducer.startup.active,
            reducer.startup.hops,
            reducer.startup.power,
            reducer.startup.minimum,
            reducer.startup.maximum,
        );
        settings.sensitivity = 40.;
        settings.bias = 0.5;
        settings.release = 800.;
        settings.max_attenuation = -30.;
        reducer.update(&settings);
        assert_eq!(
            buffered,
            (
                reducer.input,
                reducer.output,
                reducer.overlap,
                reducer.written,
                reducer.read
            )
        );
        assert_eq!(
            estimates,
            (
                reducer.low_hold.values,
                reducer.quick_fall.values,
                reducer.startup.warm_hold.values,
                reducer.startup.warm_quick.values
            )
        );
        assert_eq!(
            gains,
            (
                reducer.quick_gain.values,
                reducer.slow_gain.values,
                reducer.last_limit
            )
        );
        assert_eq!(
            startup,
            (
                reducer.startup.active,
                reducer.startup.hops,
                reducer.startup.power,
                reducer.startup.minimum,
                reducer.startup.maximum
            )
        );
        assert_eq!(reducer.sensitivity, 40.);
        assert_eq!(reducer.bias, 0.5);
        assert_eq!(
            reducer.slow_gain.up,
            Envelope::coefficient(NoiseReducer::opening_time_ms(800.))
        );
        assert_eq!(reducer.depth, 1. - 10_f64.powf(-30. / 20.));
    }

    #[test]
    fn initial_silence_advances_the_uncalibrated_noise_floor() {
        let settings = &crate::dsp::bluevoice::presets()[0].settings.noise_reduction;
        let mut reducer = NoiseReducer::new(RATE as f32, settings);
        for _ in 0..SIZE {
            assert_eq!(reducer.sample(0., true), 0.);
        }
        assert!(reducer.startup.active);
        assert!(reducer.quick_fall.values.iter().all(|&level| level < -60.));
    }

    #[test]
    fn narrow_startup_noise_requires_all_windows_to_be_stable() {
        for stable in [true, false] {
            let mut probe = StartupNoise::new(
                Envelope::new(-60., 5000., 1250.),
                Envelope::new(-60., 5000., 50.),
            );
            probe.active = true;
            let decision_at = STARTUP_WINDOW_HOPS * STARTUP_WINDOWS;
            for hop in 1..=decision_at {
                let mut energy = [0.; BANDS];
                energy[..4].fill(1.);
                if !stable && hop > STARTUP_WINDOW_HOPS {
                    energy[0] = 100.;
                }
                assert_eq!(probe.observe(&energy), stable && hop == decision_at);
            }
            assert!(!probe.active);
        }
    }

    #[test]
    fn steady_broadband_startup_noise_can_use_the_earlier_estimate() {
        let mut probe = StartupNoise::new(
            Envelope::new(-60., 5000., 1250.),
            Envelope::new(-60., 5000., 50.),
        );
        probe.active = true;
        let decision_at = STARTUP_WINDOW_HOPS * BROADBAND_STARTUP_WINDOWS;
        for hop in 1..=decision_at {
            assert_eq!(probe.observe(&[1.; BANDS]), hop == decision_at);
        }
        assert!(!probe.active);
    }

    #[test]
    fn steady_startup_handover_counts_the_decision_frame_once() {
        let settings = &crate::dsp::bluevoice::presets()[0].settings.noise_reduction;
        let mut after_silence = NoiseReducer::new(RATE as f32, settings);
        let mut immediate = NoiseReducer::new(RATE as f32, settings);
        for _ in 0..SIZE {
            after_silence.sample(0., true);
        }
        let mut seed = 21_u32;
        for _ in 0..(BLOCK + STARTUP_WINDOW_HOPS * STARTUP_WINDOWS * HOP) {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let white = (f64::from(seed >> 8) / 8388608. - 1.) * 0.02;
            after_silence.sample(white, false);
            immediate.sample(white, false);
            if !after_silence.startup.active {
                break;
            }
        }
        assert!(!after_silence.startup.active);
        assert!(after_silence.startup.hops > 0);
        assert_eq!(after_silence.low_hold.values, immediate.low_hold.values);
        assert_eq!(after_silence.quick_fall.values, immediate.quick_fall.values);
    }

    #[test]
    fn fully_muted_frames_filter_the_tail_without_updating_the_room_estimate() {
        let settings = crate::dsp::bluevoice::presets()[0]
            .settings
            .noise_reduction
            .clone();
        let mut reducer = NoiseReducer::new(RATE as f32, &settings);
        for i in 0..BLOCK + 48 * HOP {
            reducer.sample(0.02 * (i as f64 * 0.1).cos(), false);
        }
        // The first window still contains active input from before mute.
        for _ in 0..HOP {
            reducer.sample(0.01, true);
        }
        let tracker_values = |reducer: &NoiseReducer| {
            [
                reducer.low_hold.values,
                reducer.quick_fall.values,
                reducer.quick_gain.values,
                reducer.slow_gain.values,
                reducer.last_limit,
            ]
        };
        let learned = tracker_values(&reducer);
        for _ in 0..HOP {
            reducer.sample(0.00005, true);
        }
        assert_eq!(tracker_values(&reducer), learned);
        assert!(reducer.output.iter().any(|&value| value != 0.));

        for _ in 0..(2 * SIZE) {
            reducer.sample(0., true);
        }
        assert_eq!(tracker_values(&reducer), learned);
        assert!(reducer.output.iter().all(|&value| value == 0.));
    }
}
