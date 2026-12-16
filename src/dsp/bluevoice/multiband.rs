//! Two-band microphone cleanup with measured 48 kHz dynamics and lookahead.
use super::BandCompressorSettings;
use crate::dsp::dynamics::{BLOCK, Level, Smooth, decibels, linear, peak};

const LOOKAHEAD_BLOCKS: usize = 4;
// The causal adapter consumes one complete control block before it emits PCM.
pub(super) const BUFFERED_LATENCY: usize = BLOCK * (LOOKAHEAD_BLOCKS + 1);
const COMPRESSION_SLOPE: f32 = 1.0 - 1.0 / 4.0;
// A 1.5 dB hysteresis interval for the release transition.
const RELEASE_THRESHOLD: f32 = 0.841_395_14;

struct Bandpass {
    b: f32,
    a1: f32,
    a2: f32,
    state: [f32; 2],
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
        }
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
            threshold: settings.threshold,
            floor: settings.max_attenuation,
            level: Level::new(),
            fast: Smooth::new((release * 0.2).max(5.0), attack),
            slow: Smooth::new(release, (attack * 5.0).max(5.0)),
            previous_gain: 1.0,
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
        })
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
                let gain = band.gain(&self.input[..channels]);
                band.apply(&mut self.output[..channels], gain);
            }
            self.slot = (self.slot + 1) % LOOKAHEAD_BLOCKS;
            self.frame = 0;
        }
    }
}
