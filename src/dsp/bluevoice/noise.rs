//! Original streaming spectral subtraction with a stationary-noise estimator.
//! 512 point sqrt-Hann STFT, 128 sample hop, fixed 512 sample algorithmic delay.
//! This is not a native ClearVoice2 algorithm reconstruction.
use super::NoiseReductionSettings;
const SIZE: usize = 512;
const HOP: usize = 128;
const BINS: usize = SIZE / 2 + 1;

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
fn fft(data: &mut [Complex; SIZE], inverse: bool) {
    let mut reversed = 0;
    for i in 1..SIZE {
        let mut bit = SIZE >> 1;
        while reversed & bit != 0 {
            reversed ^= bit;
            bit >>= 1;
        }
        reversed ^= bit;
        if i < reversed {
            data.swap(i, reversed);
        }
    }
    let mut size = 2;
    while size <= SIZE {
        let angle = std::f64::consts::TAU / size as f64 * if inverse { 1. } else { -1. };
        let step = Complex {
            re: angle.cos(),
            im: angle.sin(),
        };
        for base in (0..SIZE).step_by(size) {
            let mut phase = Complex { re: 1., im: 0. };
            for j in 0..size / 2 {
                let even = data[base + j];
                let odd = data[base + j + size / 2].multiply(phase);
                data[base + j] = Complex {
                    re: even.re + odd.re,
                    im: even.im + odd.im,
                };
                data[base + j + size / 2] = Complex {
                    re: even.re - odd.re,
                    im: even.im - odd.im,
                };
                phase = phase.multiply(step);
            }
        }
        size *= 2;
    }
    if inverse {
        for value in data {
            value.re /= SIZE as f64;
            value.im /= SIZE as f64;
        }
    }
}
pub(super) struct NoiseReducer {
    input: [f64; SIZE],
    output: [f64; SIZE],
    window: [f64; SIZE],
    spectrum: [Complex; SIZE],
    noise: [f64; BINS],
    power: [f64; BINS],
    gain: [f64; BINS],
    position: usize,
    samples: usize,
    frames: usize,
    subtraction: f64,
    attenuation_depth: f64,
    release: f64,
    onset_release: f64,
    broadband_release: f64,
    attack: f64,
    power_smoothing: f64,
    learn_down: f64,
    learn_up: f64,
}
impl NoiseReducer {
    pub fn new(rate: f32, s: &NoiseReductionSettings) -> Self {
        let coefficient = |ms: f64| {
            if ms == 0. {
                0.
            } else {
                (-(HOP as f64) * 1000. / (f64::from(rate) * ms)).exp()
            }
        };
        Self {
            input: [0.; SIZE],
            output: [0.; SIZE],
            window: std::array::from_fn(|i| {
                (0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / SIZE as f64).cos()).sqrt()
            }),
            spectrum: [Complex::default(); SIZE],
            noise: [0.; BINS],
            power: [0.; BINS],
            gain: [1.; BINS],
            position: 0,
            samples: 0,
            frames: 0,
            subtraction: 10f64.powf(f64::from(s.sensitivity) / 20. + f64::from(s.bias) / 10.),
            attenuation_depth: 1. - 10f64.powf(f64::from(s.max_attenuation) / 20.),
            release: coefficient(f64::from(s.release)),
            onset_release: coefficient(f64::from(s.release).min(18.)),
            broadband_release: coefficient(f64::from(s.release).min(100.)),
            attack: coefficient(10.),
            power_smoothing: coefficient(30.),
            learn_down: coefficient(200.),
            learn_up: coefficient(2000.),
        }
    }
    pub fn sample(&mut self, x: f64) -> f64 {
        let y = self.output[self.position];
        self.output[self.position] = 0.;
        self.input[self.position] = x;
        self.position = (self.position + 1) % SIZE;
        self.samples += 1;
        if self.samples.is_multiple_of(HOP) {
            self.frame();
        }
        y
    }
    fn frame(&mut self) {
        for i in 0..SIZE {
            self.spectrum[i] = Complex {
                re: self.input[(self.position + i) % SIZE] * self.window[i],
                im: 0.,
            };
        }
        fft(&mut self.spectrum, false);
        let peak_power = self.spectrum[..BINS]
            .iter()
            .map(|bin| bin.re * bin.re + bin.im * bin.im)
            .fold(0., f64::max);
        let has_signal = peak_power > 1e-20;
        // A sharp rise across most frequencies opens the gain gradually.
        // Ignore small FFT sidelobes so a single strong tone cannot be
        // counted as a broadband rise in otherwise quiet frequencies.
        let meaningful_power = peak_power * 0.01;
        let broadband_bins = self.spectrum[1..BINS - 1]
            .iter()
            .zip(&self.noise[1..BINS - 1])
            .filter(|(bin, noise)| {
                let power = bin.re * bin.re + bin.im * bin.im;
                power >= meaningful_power && power > 6. * **noise
            })
            .count();
        let onset_release = if broadband_bins * 3 >= (BINS - 2) * 2 {
            self.broadband_release
        } else {
            self.onset_release
        };
        for i in 0..BINS {
            let bin = self.spectrum[i];
            let observed = bin.re * bin.re + bin.im * bin.im;
            if self.frames == 0 {
                self.power[i] = observed;
                self.noise[i] = observed;
            } else {
                self.power[i] = observed + self.power_smoothing * (self.power[i] - observed);
                // Digital mute must not erase the noise profile: otherwise
                // resumed noise is rejected as a large spectral speech rise.
                if has_signal {
                    if self.frames < 32 {
                        // Brief noise-only calibration; later large spectral rises
                        // are treated as speech and do not enter the noise profile.
                        self.noise[i] += (observed - self.noise[i]) / (self.frames + 1) as f64;
                    } else if self.power[i] < self.noise[i] {
                        self.noise[i] =
                            self.power[i] + self.learn_down * (self.noise[i] - self.power[i]);
                    } else if self.power[i] < self.noise[i] * 4. {
                        self.noise[i] =
                            self.power[i] + self.learn_up * (self.noise[i] - self.power[i]);
                    }
                }
            }
            let target = (1. - self.subtraction * self.noise[i] / self.power[i].max(1e-30))
                .max(0.)
                .sqrt();
            // Recover a clear foreground band quickly after learning the
            // room noise. Use both the instantaneous and averaged power
            // so that ordinary background fluctuations use the saved release.
            let clear_onset = self.frames >= 32
                && observed > 12. * self.noise[i]
                && self.power[i] > 5. * self.noise[i];
            let c = if target < self.gain[i] {
                self.attack
            } else if clear_onset {
                onset_release
            } else {
                self.release
            };
            self.gain[i] = target + c * (self.gain[i] - target);
        }
        // Convert the learned spectrum to RMS using both halves of the FFT
        // and the square-root Hann window's mean power of one half.
        let noise_energy =
            self.noise[0] + self.noise[BINS - 1] + 2. * self.noise[1..BINS - 1].iter().sum::<f64>();
        let background_rms = (2. * noise_energy).sqrt() / SIZE as f64;
        // A soft knee keeps a louder background from remaining pinned to the
        // maximum cut. Weak speech can then emerge before a band exceeds the
        // fast onset threshold. The saved limit still scales the wet depth.
        let knee = 0.007 * background_rms + 0.000022;
        let depth = self.attenuation_depth * knee / (background_rms.powi(2) + knee);
        for i in 0..BINS {
            let gain = 1. - depth * (1. - self.gain[i]);
            self.spectrum[i].re *= gain;
            self.spectrum[i].im *= gain;
            if i > 0 && i < SIZE / 2 {
                self.spectrum[SIZE - i].re *= gain;
                self.spectrum[SIZE - i].im *= gain;
            }
        }
        fft(&mut self.spectrum, true);
        for i in 0..SIZE {
            self.output[(self.position + i) % SIZE] += self.spectrum[i].re * self.window[i] * 0.5;
        }
        if has_signal {
            self.frames += 1;
        }
    }
}
