use super::{VoiceProfile, VoiceStatus};
use crate::{
    audio_update::Update,
    dsp::VoiceStream,
    error::{Error, Result},
};
use std::sync::{Mutex, mpsc::Receiver};

// Warm both lookahead and pitch processing at 48 kHz, then fade over 10 ms.
const WARM_FRAMES: usize = 2400;
const FADE_FRAMES: usize = 480;

pub(super) struct Switch {
    pub processor: VoiceStream,
    pub profile: Option<VoiceProfile>,
}

pub(super) struct Processing {
    pub current: VoiceStream,
    fading: Option<(VoiceStream, usize)>,
}

impl Processing {
    pub fn new(current: VoiceStream) -> Self {
        Self {
            current,
            fading: None,
        }
    }

    pub fn finish_fade(&mut self) {
        self.fading = None;
    }

    pub fn process(
        &mut self,
        pcm: &[u8],
        switches: &Receiver<Update<Switch>>,
        status: &Mutex<VoiceStatus>,
    ) -> Result<Vec<u8>> {
        if self.fading.is_none()
            && let Ok(update) = switches.try_recv()
        {
            update.commit(|update| {
                let mut status = status.lock().map_err(|_| {
                    Error::Unavailable("Microphone processing status is unavailable".into())
                })?;
                if !self.current.update_compatible(&update.processor) {
                    let previous = std::mem::replace(&mut self.current, update.processor);
                    self.fading = Some((previous, 0));
                }
                status.effects_bypassed = self.current.effects_bypassed();
                status.applied_character = Some(self.current.applied_character());
                status.followed_profile = update.profile;
                Ok(())
            });
        }
        let mut next = self.current.process_pcm(pcm)?;
        if let Some((previous, position)) = &mut self.fading {
            let old = previous.process_pcm(pcm)?;
            for (old, next) in old
                .as_chunks::<4>()
                .0
                .iter()
                .zip(next.as_chunks_mut::<4>().0)
            {
                if *position < WARM_FRAMES {
                    *next = *old;
                } else if *position < WARM_FRAMES + FADE_FRAMES {
                    let mix = (*position - WARM_FRAMES) as f32 / FADE_FRAMES as f32;
                    let from = f32::from_le_bytes(*old);
                    let to = f32::from_le_bytes(*next);
                    *next = (from * (1. - mix) + to * mix).to_le_bytes();
                }
                *position += 1;
            }
            if *position >= WARM_FRAMES + FADE_FRAMES {
                self.finish_fade();
            }
        }
        Ok(next)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        audio_update,
        dsp::{VoiceConfig, character::CharacterVoice},
    };
    use std::{sync::mpsc, time::Duration};

    #[test]
    fn identical_and_compatible_cleanup_switches_keep_the_current_processor() {
        let mut settings = crate::dsp::bluevoice::presets()[0].settings.clone();
        settings.noise_reduction.enabled = true;
        settings.multi_band_eq.enabled = true;
        settings.noise_reduction.max_attenuation = -10.;
        settings.hard_limiter.enabled = true;
        settings.gating_compressor.noise_gate_enabled = true;
        settings.gating_compressor.compressor_enabled = true;
        settings.de_popper.enabled = true;
        settings.de_esser.enabled = true;
        let mut config = VoiceConfig {
            blue_voice: Some(settings),
            ..Default::default()
        };
        let mut processing = Processing::new(VoiceStream::new(&config).unwrap());
        let mut reference = VoiceStream::new(&config).unwrap();
        let (send, receive) = mpsc::sync_channel(1);
        let status = Mutex::new(VoiceStatus::default());
        let input = |offset: usize| {
            (offset..offset + 4096)
                .flat_map(|i| {
                    (0.04 * (i as f32 * 0.051).sin() + 0.01 * (i as f32 * 1.33).sin()).to_le_bytes()
                })
                .collect::<Vec<_>>()
        };
        for block in 0..16 {
            if block == 8 || block == 12 {
                if block == 12 {
                    config
                        .blue_voice
                        .as_mut()
                        .unwrap()
                        .noise_reduction
                        .max_attenuation = -20.;
                    let noise = &mut config.blue_voice.as_mut().unwrap().noise_reduction;
                    noise.sensitivity = 25.;
                    noise.bias = 0.5;
                    noise.release = 800.;
                    let limiter = &mut config.blue_voice.as_mut().unwrap().hard_limiter;
                    limiter.attack = 1.;
                    limiter.release = 60.;
                    limiter.boost = 12.;
                    let dynamics = &mut config.blue_voice.as_mut().unwrap().gating_compressor;
                    dynamics.noise_gate_threshold = -45.;
                    dynamics.noise_gate_max_attenuation = -35.;
                    dynamics.noise_gate_attack = 1.;
                    dynamics.noise_gate_release = 60.;
                    dynamics.noise_gate_hold_time = 100.;
                    dynamics.compressor_threshold = -30.;
                    dynamics.compressor_ratio = 8.;
                    dynamics.compressor_pre_gain = 6.;
                    dynamics.compressor_post_gain = 6.;
                    dynamics.compressor_attack = 1.;
                    dynamics.compressor_release = 60.;
                    let settings = config.blue_voice.as_mut().unwrap();
                    for (band, frequency) in [
                        (&mut settings.de_popper, 500.),
                        (&mut settings.de_esser, 6000.),
                    ] {
                        band.frequency = frequency;
                        band.width = 4.;
                        band.max_attenuation = -3.;
                        band.attack = 40.;
                        band.release = 250.;
                        band.threshold = -30.;
                    }
                    config
                        .blue_voice
                        .as_mut()
                        .unwrap()
                        .multi_band_eq
                        .low_band_filter
                        .gain = -6.;
                    assert!(reference.update_live(&config));
                }
                let (command, pending) = audio_update::pair(Switch {
                    processor: VoiceStream::new(&config).unwrap(),
                    profile: None,
                });
                assert!(send.try_send(command).is_ok());
                let pcm = input(block * 4096);
                assert_eq!(
                    processing.process(&pcm, &receive, &status).unwrap(),
                    reference.process_pcm(&pcm).unwrap()
                );
                pending.wait(Duration::ZERO).unwrap();
                assert!(processing.fading.is_none());
            } else {
                let pcm = input(block * 4096);
                assert_eq!(
                    processing.process(&pcm, &receive, &status).unwrap(),
                    reference.process_pcm(&pcm).unwrap()
                );
            }
        }
    }

    #[test]
    fn warmup_preserves_samples_and_every_input_frame_is_emitted_once() {
        let baseline = VoiceConfig {
            bypass: true,
            ..Default::default()
        };
        let next = VoiceConfig {
            character: CharacterVoice::Radio,
            ..Default::default()
        };
        let old = VoiceStream::new(&baseline).unwrap();
        let next = VoiceStream::new(&next).unwrap();
        let mut processing = Processing::new(old);
        let (send, receive) = mpsc::sync_channel(1);
        let (command, pending) = audio_update::pair(Switch {
            processor: next,
            profile: None,
        });
        assert!(send.try_send(command).is_ok());
        let status = Mutex::new(VoiceStatus {
            effects_bypassed: true,
            ..Default::default()
        });
        let warm = vec![0.015_f32.to_le_bytes(); WARM_FRAMES - 1].concat();
        let measured = processing.process(&warm, &receive, &status).unwrap();
        assert_eq!(measured, warm);
        pending.wait(Duration::ZERO).unwrap();
        let applied = status.lock().unwrap().clone();
        assert!(!applied.effects_bypassed);
        assert_eq!(applied.applied_character, Some(CharacterVoice::Radio));
        let transition = vec![0.02_f32.to_le_bytes(); FADE_FRAMES + 1].concat();
        let output = processing.process(&transition, &receive, &status).unwrap();
        assert_eq!(output.len(), transition.len());
        assert_eq!(output[..4], transition[..4]);
        assert!(processing.fading.is_none());
    }
}
