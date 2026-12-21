//! Two-band microphone cleanup with measured 48 kHz dynamics and lookahead.
use super::BandCompressorSettings;
use crate::dsp::dynamics::{BLOCK, Level, Smooth, decibels, linear, peak};

const LOOKAHEAD_BLOCKS: usize = 4;
// The causal adapter consumes one complete control block before it emits PCM.
pub(super) const BUFFERED_LATENCY: usize = BLOCK * (LOOKAHEAD_BLOCKS + 1);
const COMPRESSION_SLOPE: f32 = 1.0 - 1.0 / 4.0;
// A 1.5 dB hysteresis interval for the release transition.
const RELEASE_THRESHOLD: f32 = 0.841_395_14;
// The measured reference retunes its band geometry once per 256-frame call
// using a 50 ms one-pole transition at an integer block rate of 187 Hz.
// A fixed internal cadence keeps the transition independent of caller reads.
const RETUNE_BLOCKS: usize = 256 / BLOCK;
const RETUNE_COEFFICIENT: f32 = f32::from_bits(0x3dcfbb18);
const RETUNE_SNAP: f32 = 0.01;

fn retune_step(current: f32, target: f32) -> f32 {
    if current == target {
        return current;
    }
    let next = target * RETUNE_COEFFICIENT + current * (1.0 - RETUNE_COEFFICIENT);
    if (target - next).abs() < RETUNE_SNAP {
        target
    } else {
        next
    }
}

struct Bandpass {
    b: f32,
    a1: f32,
    a2: f32,
    state: [f32; 2],
    frequency: f32,
    width: f32,
}

impl Bandpass {
    fn new(frequency: f32, width: f32) -> Self {
        let angle = std::f64::consts::TAU * f64::from(frequency) / 48_000.0;
        let alpha = angle.sin() / (2.0 * f64::from(width));
        let a0 = 1.0 + alpha;
        Self {
            b: (alpha / a0) as f32,
            a1: (-2.0 * angle.cos() / a0) as f32,
            a2: ((1.0 - alpha) / a0) as f32,
            state: [0.0; 2],
            frequency,
            width,
        }
    }

    fn retune(&mut self, target_frequency: f32, target_width: f32) {
        if self.frequency == target_frequency && self.width == target_width {
            return;
        }
        let frequency = retune_step(self.frequency, target_frequency);
        let width = retune_step(self.width, target_width);
        let updated = Self::new(frequency, width);
        self.b = updated.b;
        self.a1 = updated.a1;
        self.a2 = updated.a2;
        self.frequency = frequency;
        self.width = width;
    }

    fn sample(&mut self, input: f32) -> f32 {
        let output = self.b * input + self.state[0];
        self.state[0] = self.state[1] - self.a1 * output;
        self.state[1] = -self.b * input - self.a2 * output;
        output
    }
}

struct Band {
    detectors: [Bandpass; 2],
    filters: [Bandpass; 2],
    target_frequency: f32,
    target_width: f32,
    threshold: f32,
    floor: f32,
    level: Level,
    fast: Smooth,
    slow: Smooth,
    previous_gain: f32,
}

impl Band {
    fn new(settings: &BandCompressorSettings) -> Self {
        let attack = settings.attack;
        let release = settings.release;
        Self {
            detectors: std::array::from_fn(|_| {
                Bandpass::new(settings.frequency, settings.width * 2.0)
            }),
            filters: std::array::from_fn(|_| {
                Bandpass::new(settings.frequency, settings.width * 0.5)
            }),
            target_frequency: settings.frequency,
            target_width: settings.width,
            threshold: settings.threshold,
            floor: settings.max_attenuation,
            level: Level::new(),
            fast: Smooth::new((release * 0.2).max(5.0), attack),
            slow: Smooth::new(release, (attack * 5.0).max(5.0)),
            previous_gain: 1.0,
        }
    }

    fn update_parameters(&mut self, next: &BandCompressorSettings) {
        self.target_frequency = next.frequency;
        self.target_width = next.width;
        self.threshold = next.threshold;
        self.floor = next.max_attenuation;
        self.fast.retune((next.release * 0.2).max(5.0), next.attack);
        self.slow.retune(next.release, (next.attack * 5.0).max(5.0));
    }

    fn advance_filters(&mut self) {
        for detector in &mut self.detectors {
            detector.retune(self.target_frequency, self.target_width * 2.0);
        }
        for filter in &mut self.filters {
            filter.retune(self.target_frequency, self.target_width * 0.5);
        }
    }

    fn gain(&mut self, input: &[[f32; BLOCK]]) -> f32 {
        let strongest_peak = self
            .detectors
            .iter_mut()
            .zip(input)
            .map(|(detector, samples)| {
                let filtered: [f32; BLOCK] = std::array::from_fn(|i| detector.sample(samples[i]));
                peak(&filtered)
            })
            .fold(0.0, f32::max);
        let level = decibels(self.level.observe(strongest_peak));
        let attenuation = ((self.threshold - level).min(0.0) * COMPRESSION_SLOPE).max(self.floor);
        let fast = self
            .fast
            .apply_with_hysteresis(linear(attenuation), RELEASE_THRESHOLD);
        fast.min(self.slow.apply_with_hysteresis(fast, RELEASE_THRESHOLD))
    }

    fn apply(&mut self, output: &mut [[f32; BLOCK]], target: f32) {
        let increment = (target - self.previous_gain) / BLOCK as f32;
        for (samples, filter) in output.iter_mut().zip(&mut self.filters) {
            let mut gain = self.previous_gain;
            for sample in samples {
                let band = filter.sample(*sample);
                *sample += (gain - 1.0) * band;
                gain += increment;
            }
        }
        self.previous_gain = target;
    }
}

pub(super) struct Multiband {
    bands: [Option<Band>; 2],
    delay: [[[f32; BLOCK]; 2]; LOOKAHEAD_BLOCKS],
    input: [[f32; BLOCK]; 2],
    output: [[f32; BLOCK]; 2],
    slot: usize,
    frame: usize,
    retune_block: usize,
}

impl Multiband {
    pub fn new(low: &BandCompressorSettings, high: &BandCompressorSettings) -> Option<Self> {
        (low.enabled || high.enabled).then(|| Self {
            bands: [low, high].map(|settings| settings.enabled.then(|| Band::new(settings))),
            delay: [[[0.0; BLOCK]; 2]; LOOKAHEAD_BLOCKS],
            input: [[0.0; BLOCK]; 2],
            output: [[0.0; BLOCK]; 2],
            slot: 0,
            frame: 0,
            retune_block: 0,
        })
    }

    pub(super) fn update_parameters(
        &mut self,
        previous: [&BandCompressorSettings; 2],
        next: [&BandCompressorSettings; 2],
    ) {
        for (band, (previous, next)) in self.bands.iter_mut().zip(previous.into_iter().zip(next)) {
            if previous != next
                && let Some(band) = band
            {
                band.update_parameters(next);
            }
        }
    }

    pub fn process_frame(&mut self, samples: &mut [f32]) {
        let channels = samples.len();
        for (channel, sample) in samples.iter_mut().enumerate() {
            self.input[channel][self.frame] = *sample;
            *sample = self.output[channel][self.frame];
        }
        self.frame += 1;
        if self.frame == BLOCK {
            self.output = std::mem::replace(&mut self.delay[self.slot], self.input);
            for band in self.bands.iter_mut().flatten() {
                if self.retune_block == 0 {
                    band.advance_filters();
                }
                let gain = band.gain(&self.input[..channels]);
                band.apply(&mut self.output[..channels], gain);
            }
            self.slot = (self.slot + 1) % LOOKAHEAD_BLOCKS;
            self.retune_block = (self.retune_block + 1) % RETUNE_BLOCKS;
            self.frame = 0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retune_follows_measured_geometry_transition_without_resetting_state() {
        let mut filter = Bandpass::new(120., 2.);
        for frame in 0..1024 {
            filter.sample(0.35 * (frame as f32 * 0.0157).sin());
        }
        let state = filter.state;
        filter.retune(500., 8.);
        assert_eq!(filter.frequency, retune_step(120., 500.));
        assert_eq!(filter.width, retune_step(2., 8.));
        assert_eq!(filter.state, state);
        let frequency = filter.frequency;
        let width = filter.width;
        filter.retune(300., 0.5);
        assert_eq!(filter.frequency, retune_step(frequency, 300.));
        assert_eq!(filter.width, retune_step(width, 0.5));
        assert_eq!(filter.state, state);
        for _ in 0..256 {
            filter.retune(300., 0.5);
        }
        assert_eq!(filter.frequency, 300.);
        assert_eq!(filter.width, 0.5);
        assert_eq!(filter.state, state);
    }
}
