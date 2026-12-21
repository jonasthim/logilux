//! Feature 0x060b headset audio prompts. See the G522 protocol evidence.
use super::{Centurion, Feature, protocol};
use crate::{
    devices::transport::Transport,
    error::{Error, Result},
    model::{HeadsetPromptFrequency as Frequency, HeadsetPromptSound as Sound},
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct PromptSoundReading {
    pub current: Sound,
    pub available: Vec<Sound>,
}

fn frequency_from_byte(value: u8) -> Option<Frequency> {
    match value {
        0 => Some(Frequency::Disabled),
        1 => Some(Frequency::Enabled),
        2 => Some(Frequency::Partial),
        _ => None,
    }
}
fn frequency_byte(frequency: Frequency) -> u8 {
    match frequency {
        Frequency::Disabled => 0,
        Frequency::Enabled => 1,
        Frequency::Partial => 2,
    }
}
fn sound_from_id(value: u16) -> Option<Sound> {
    match value {
        0 => Some(Sound::Tones),
        1 => Some(Sound::EnglishVoice1),
        2 => Some(Sound::EnglishVoice2),
        _ => None,
    }
}
fn sound_id(sound: Sound) -> u16 {
    match sound {
        Sound::Tones => 0,
        Sound::EnglishVoice1 => 1,
        Sound::EnglishVoice2 => 2,
    }
}

impl<T: Transport> Centurion<T> {
    fn prompt_feature(&mut self) -> Result<Feature> {
        if !self.framing.is_g522() {
            return Err(Error::Unavailable(
                "Audio prompts are not supported on this headset".into(),
            ));
        }
        self.feature(0x060b)
    }

    fn prompt_frequency(&mut self, feature: Feature) -> Result<Frequency> {
        let reply = self.request(feature.index, 0, &[])?;
        let [value] = reply.as_slice() else {
            return Err(protocol("Invalid prompt frequency reply"));
        };
        frequency_from_byte(*value).ok_or_else(|| protocol("Unknown prompt frequency"))
    }

    fn prompt_sound(&mut self, feature: Feature) -> Result<PromptSoundReading> {
        let inventory = self.request(feature.index, 3, &[])?;
        let (count, records) = inventory
            .split_first()
            .ok_or_else(|| protocol("Missing prompt sound inventory"))?;
        if records.len() != usize::from(*count) * 2 {
            return Err(protocol("Incomplete prompt sound inventory"));
        }
        let mut available = Vec::new();
        let mut ids = std::collections::BTreeSet::new();
        for record in records.as_chunks::<2>().0 {
            let id = u16::from_be_bytes(*record);
            if !ids.insert(id) {
                return Err(protocol("Duplicate prompt sound ID"));
            }
            if let Some(sound) = sound_from_id(id) {
                available.push(sound);
            }
        }
        let reply = self.request(feature.index, 4, &[])?;
        let [high, low] = reply.as_slice() else {
            return Err(protocol("Invalid prompt sound reply"));
        };
        let current = sound_from_id(u16::from_be_bytes([*high, *low]))
            .filter(|sound| available.contains(sound))
            .ok_or_else(|| protocol("Current prompt sound is not recognised in the inventory"))?;
        Ok(PromptSoundReading { current, available })
    }

    pub(super) fn read_audio_prompts(
        &mut self,
        diagnostics: &mut Vec<String>,
    ) -> Result<(Option<Frequency>, Option<PromptSoundReading>)> {
        let feature = self.prompt_feature()?;
        let frequency = match self.prompt_frequency(feature) {
            Ok(value) => Some(value),
            Err(Error::HeadsetOffline) => return Err(Error::HeadsetOffline),
            Err(error) => {
                diagnostics.push(format!("Prompt frequency: {error}"));
                None
            }
        };
        let sound = match self.prompt_sound(feature) {
            Ok(value) => Some(value),
            Err(Error::HeadsetOffline) => return Err(Error::HeadsetOffline),
            Err(error) => {
                diagnostics.push(format!("Prompt sound: {error}"));
                None
            }
        };
        Ok((frequency, sound))
    }

    pub fn set_prompt_frequency(&mut self, frequency: Frequency) -> Result<()> {
        let feature = self.prompt_feature()?;
        if self.prompt_frequency(feature)? == frequency {
            return Ok(());
        }
        self.request(feature.index, 1, &[frequency_byte(frequency)])?;
        let returned = self.prompt_feature()?;
        if returned.index != feature.index
            || returned.version != feature.version
            || self.prompt_frequency(returned)? != frequency
        {
            return Err(protocol("Prompt frequency readback did not match"));
        }
        Ok(())
    }

    pub fn set_prompt_sound(&mut self, sound: Sound) -> Result<()> {
        let feature = self.prompt_feature()?;
        let before = self.prompt_sound(feature)?;
        if !before.available.contains(&sound) {
            return Err(Error::Unavailable(
                "The saved prompt sound is unavailable".into(),
            ));
        }
        if before.current == sound {
            return Ok(());
        }
        self.request(feature.index, 5, &sound_id(sound).to_be_bytes())?;
        let returned = self.prompt_feature()?;
        if returned.index != feature.index || returned.version != feature.version {
            return Err(protocol("Prompt sound feature changed"));
        }
        let after = self.prompt_sound(returned)?;
        if after.current != sound || after.available != before.available {
            return Err(protocol("Prompt sound readback did not match"));
        }
        Ok(())
    }
}
