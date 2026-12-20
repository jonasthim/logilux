//! Explicit independent Rust stereo playback over an owned PipeWire route.
mod export;
mod in_place;
mod job;
pub mod links;
pub mod pcm;
pub(crate) mod process;
pub mod processor;
mod resources;
mod route;
mod server;
mod spatial;
mod stereo_presentation;
pub mod target;
mod transfer;
pub(crate) use in_place::StereoCleanup;
pub(crate) use job::FollowProfile;
pub use job::{PlaybackJob, PlaybackOwner, PlaybackStatus, SurroundActivity, recover_orphans};
pub use spatial::SurroundStream;
pub use stereo_presentation::StereoPresentationStream;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum SurroundOutput {
    /// Use the regular output when a stream attaches during startup.
    #[default]
    Automatic,
    /// Keep a verified direct lease while waiting for the first stream.
    Headset,
    /// Open the multichannel export for software that queries sink formats.
    LogiluxHeadphones,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PlaybackMix {
    pub gains: [f32; 10],
    pub levels: crate::model::SurroundLevels,
    pub room: crate::model::SurroundRoom,
    pub stereo_presentation: crate::model::StereoPresentation,
}

impl From<[f32; 10]> for PlaybackMix {
    fn from(gains: [f32; 10]) -> Self {
        Self {
            gains,
            ..Self::default()
        }
    }
}

impl PlaybackMix {
    pub fn validate(self) -> crate::error::Result<()> {
        if self.levels.valid() && self.gains.iter().all(|gain| (-12. ..=12.).contains(gain)) {
            Ok(())
        } else {
            Err(crate::error::Error::Protocol("Invalid playback mix".into()))
        }
    }

    // The multichannel helper receives the active surround controls only.
    pub const FRAME_BYTES: usize = 49;

    pub fn encode(self) -> [u8; Self::FRAME_BYTES] {
        let mut frame = [0; Self::FRAME_BYTES];
        for (word, gain) in frame[..40]
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(self.gains)
        {
            *word = gain.to_le_bytes();
        }
        frame[40..48].copy_from_slice(&self.levels.0);
        frame[48] = self.room as u8;
        frame
    }

    pub fn decode(frame: [u8; Self::FRAME_BYTES]) -> crate::error::Result<Self> {
        let mix = Self {
            gains: std::array::from_fn(|band| {
                f32::from_le_bytes(frame[band * 4..band * 4 + 4].try_into().unwrap())
            }),
            levels: crate::model::SurroundLevels(frame[40..48].try_into().unwrap()),
            room: crate::model::SurroundRoom::from_selector(frame[48])
                .ok_or_else(|| crate::error::Error::Protocol("Invalid surround room".into()))?,
            stereo_presentation: crate::model::StereoPresentation::Off,
        };
        mix.validate()?;
        Ok(mix)
    }
}

#[derive(Clone, Copy, Default)]
pub(crate) struct PlaybackConfig {
    pub gains: [f32; 10],
    pub layout: crate::model::PlaybackLayout,
    pub levels: crate::model::SurroundLevels,
    pub room: crate::model::SurroundRoom,
    pub stereo_presentation: crate::model::StereoPresentation,
    pub surround_output: SurroundOutput,
}

impl PlaybackConfig {
    pub fn mix(self) -> PlaybackMix {
        PlaybackMix {
            gains: self.gains,
            levels: self.levels,
            room: self.room,
            stereo_presentation: self.stereo_presentation,
        }
    }
}

/// Internal wire acknowledgement. Packages must ship the matching helper.
pub const HELPER_READY: &str = concat!("READY ", env!("CARGO_PKG_VERSION"), " 1\n");
#[doc(hidden)]
pub const SURROUND_CURVE_VERIFIED: &str = "Curve verified\n";
#[doc(hidden)]
pub const SURROUND_CURVE_DEFERRED: &str = "Curve deferred\n";
#[doc(hidden)]
pub const PLAYBACK_UPDATE_BUDGET: std::time::Duration = std::time::Duration::from_millis(600);
pub const EQ_POLICY: &str = concat!("EQ_POLICY ", env!("CARGO_PKG_VERSION"), " 1");

/// Installed binaries and the portable AppDir keep the helper beside the app.
pub fn audio_helper_path() -> crate::error::Result<std::path::PathBuf> {
    Ok(std::env::current_exe()?.with_file_name("logilux-audio"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{StereoPresentation, SurroundLevels, SurroundRoom};

    #[test]
    fn multichannel_helper_frame_contains_only_active_surround_controls() {
        let mix = PlaybackMix {
            gains: [3.; 10],
            levels: SurroundLevels([1, 2, 3, 4, 5, 6, 7, 8]),
            room: SurroundRoom::Sports,
            stereo_presentation: StereoPresentation::Wide,
        };
        let surround_mix = PlaybackMix {
            stereo_presentation: StereoPresentation::Off,
            ..mix
        };
        assert_eq!(mix.encode(), surround_mix.encode());
        assert_eq!(PlaybackMix::decode(mix.encode()).unwrap(), surround_mix);
    }
}
