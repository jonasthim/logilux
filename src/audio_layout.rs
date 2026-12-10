//! Bounded ordered physical layouts shared by inventory, native formats and proofs.
use crate::error::{Error, Result};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChannelLayout {
    Mono,
    Stereo,
    AuxMono,
    AuxStereo,
}
impl ChannelLayout {
    pub fn from_inventory(row: &serde_json::Value) -> Result<Self> {
        let layout = Self::from_pulse(row["channel_map"].as_str())?;
        if let Some(spec) = row.get("sample_specification") {
            let count = spec
                .as_str()
                .and_then(|spec| spec.split_whitespace().nth(1))
                .and_then(|count| count.strip_suffix("ch"))
                .and_then(|count| count.parse::<usize>().ok());
            if count != Some(layout.channels().len()) {
                return Err(Error::Unavailable(
                    "Audio sample channel count disagrees with its channel layout; refresh the device profile".into(),
                ));
            }
        }
        Ok(layout)
    }
    pub fn from_pulse(map: Option<&str>) -> Result<Self> {
        match map {
            Some("mono") => Ok(Self::Mono),
            Some("front-left,front-right") => Ok(Self::Stereo),
            Some("aux0") => Ok(Self::AuxMono),
            Some("aux0,aux1") => Ok(Self::AuxStereo),
            _ => Err(Error::Unavailable(format!(
                "Audio channel layout '{}' is unsupported; choose a mono or stereo device profile",
                map.unwrap_or("missing")
                    .chars()
                    .take(128)
                    .collect::<String>()
            ))),
        }
    }
    pub fn channels(self) -> &'static [&'static str] {
        match self {
            Self::Mono => &["MONO"],
            Self::Stereo => &["FL", "FR"],
            Self::AuxMono => &["AUX0"],
            Self::AuxStereo => &["AUX0", "AUX1"],
        }
    }
    pub fn frame_bytes(self) -> usize {
        self.channels().len() * 4
    }
    pub fn require_stereo(self) -> Result<Self> {
        match self {
            Self::Stereo | Self::AuxStereo => Ok(self),
            _ => Err(Error::Unavailable(format!(
                "Playback channel layout '{}' is unsupported; choose a stereo device profile",
                if self == Self::Mono { "mono" } else { "aux0" }
            ))),
        }
    }
}
