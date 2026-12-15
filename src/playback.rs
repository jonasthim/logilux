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
pub mod target;
mod transfer;
pub(crate) use in_place::StereoCleanup;
pub(crate) use job::FollowProfile;
pub use job::{PlaybackJob, PlaybackOwner, PlaybackStatus, SurroundActivity, recover_orphans};
pub use spatial::SurroundStream;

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

#[derive(Clone, Copy, Default)]
pub(crate) struct PlaybackConfig {
    pub gains: [f32; 10],
    pub layout: crate::model::PlaybackLayout,
    pub surround_output: SurroundOutput,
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
