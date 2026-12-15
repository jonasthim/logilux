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
                let previous = std::mem::replace(&mut self.current, update.processor);
                self.fading = Some((previous, 0));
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
