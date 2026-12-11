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
#[doc(hidden)]
pub mod staged_surround;
pub mod target;
mod transfer;
pub(crate) use job::FollowProfile;
pub use job::{PlaybackJob, PlaybackOwner, PlaybackStatus, recover_orphans};
pub use spatial::SurroundStream;

#[derive(Clone, Copy, Default)]
pub(crate) struct PlaybackConfig {
    pub gains: [f32; 10],
    pub layout: crate::model::PlaybackLayout,
}

/// Internal wire acknowledgement. Packages must ship the matching helper.
pub const HELPER_READY: &str = concat!("READY ", env!("CARGO_PKG_VERSION"), " 1\n");
#[doc(hidden)]
pub const SURROUND_ACTIVATE: [u8; 1] = *b"A";
#[doc(hidden)]
pub const SURROUND_ACTIVE: &str = "ACTIVE\n";
#[doc(hidden)]
pub const SURROUND_CURVE_VERIFIED: &str = "Curve verified\n";
pub const EQ_POLICY: &str = concat!("EQ_POLICY ", env!("CARGO_PKG_VERSION"), " 1");

/// Installed binaries and the portable AppDir keep the helper beside the app.
pub fn audio_helper_path() -> crate::error::Result<std::path::PathBuf> {
    Ok(std::env::current_exe()?.with_file_name("logilux-audio"))
}
