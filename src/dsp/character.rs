//! Original character presets for the existing mono 48 kHz microphone stream.
//! Pitch uses the pinned MIT `pitch_shift` Rust phase vocoder; other effects
//! are original ring-modulation and band-limited saturation implementations.
use crate::error::{Error, Result};
use pitch_shift::{Shifter, TOTAL_F32};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CharacterVoice {
    #[default]
    Off,
    Giant,
    Chipmunk,
    Robot,
    Radio,
}
impl CharacterVoice {
    pub fn is_off(&self) -> bool {
        *self == Self::Off
    }
}

pub struct CharacterProcessor {
    engine: Engine,
}
enum Engine {
    Off,
    Pitch(Box<Pitch>),
    Robot { phase: f64 },
    Radio { state: [f64; 4] },
}
struct Pitch {
    shifter: Shifter<Box<[f32; TOTAL_F32]>>,
    input: [f32; 128],
    output: [f32; 128],
    cursor: usize,
    semitones: f32,
}
impl Pitch {
    fn new(semitones: f32) -> Self {
        Self {
            shifter: Shifter::new(vec![0.; TOTAL_F32].try_into().expect("fixed pitch state")),
            input: [0.; 128],
            output: [0.; 128],
            cursor: 0,
            semitones,
        }
    }
    fn sample(&mut self, input: f32) -> f32 {
        let output = self.output[self.cursor];
        self.input[self.cursor] = input;
        self.cursor += 1;
        if self.cursor == 128 {
            self.output.copy_from_slice(self.shifter.shift(
                &self.input,
                self.semitones,
                128,
                48000.,
            ));
            self.cursor = 0;
        }
        output
    }
}
impl CharacterProcessor {
    pub fn new(voice: CharacterVoice) -> Self {
        let engine = match voice {
            CharacterVoice::Off => Engine::Off,
            CharacterVoice::Giant => Engine::Pitch(Box::new(Pitch::new(-7.))),
            CharacterVoice::Chipmunk => Engine::Pitch(Box::new(Pitch::new(7.))),
            CharacterVoice::Robot => Engine::Robot { phase: 0. },
            CharacterVoice::Radio => Engine::Radio { state: [0.; 4] },
        };
        Self { engine }
    }
    pub fn process(&mut self, samples: &mut [f32]) -> Result<()> {
        // Validate the full read before mutating samples or stage history.
        if samples.iter().any(|x| !x.is_finite()) {
            return Err(Error::Protocol(
                "Character PCM contains non-finite samples".into(),
            ));
        }
        if matches!(self.engine, Engine::Off) {
            return Ok(());
        }
        let hp = 1. - (-std::f64::consts::TAU * 300. / 48000.).exp();
        let lp = 1. - (-std::f64::consts::TAU * 3200. / 48000.).exp();
        for sample in samples {
            let input = sample.clamp(-1., 1.);
            let output = match &mut self.engine {
                Engine::Off => unreachable!("Off returned without processing"),
                Engine::Pitch(pitch) => pitch.sample(input),
                Engine::Robot { phase } => {
                    let value = f64::from(input) * (0.25 + 0.75 * phase.cos());
                    *phase += std::f64::consts::TAU * 70. / 48000.;
                    if *phase >= std::f64::consts::TAU {
                        *phase -= std::f64::consts::TAU;
                    }
                    value as f32
                }
                Engine::Radio { state } => {
                    let mut value = f64::from(input);
                    // Two high-pass poles, then two low-pass poles. No feedback
                    // from saturation; the stream stays stable through silence.
                    for low in &mut state[..2] {
                        *low += hp * (value - *low);
                        value -= *low;
                    }
                    for low in &mut state[2..] {
                        *low += lp * (value - *low);
                        value = *low;
                    }
                    ((2. * value).tanh() * 0.65) as f32
                }
            };
            *sample = output.clamp(-1., 1.);
        }
        Ok(())
    }
}
