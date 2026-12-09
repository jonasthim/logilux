//! Explicit independent Rust stereo playback over an owned PipeWire route.
mod export;
mod job;
pub mod links;
pub mod pcm;
pub(crate) mod process;
pub mod processor;
mod resources;
mod route;
mod server;
pub mod target;
mod transfer;
mod updates;
pub use job::{PlaybackJob, PlaybackOwner, PlaybackStatus, recover_orphans};
/// Internal wire acknowledgement. Packages must ship the matching helper.
pub const HELPER_READY: &str = concat!("READY ", env!("CARGO_PKG_VERSION"), " 1\n");

/// Installed binaries and the portable AppDir keep the helper beside the app.
pub fn audio_helper_path() -> crate::error::Result<std::path::PathBuf> {
    Ok(std::env::current_exe()?.with_file_name("logilux-audio"))
}
