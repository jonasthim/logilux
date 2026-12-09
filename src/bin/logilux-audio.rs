//! Internal unprivileged raw playback helper. No profiles, devices or UI.
#[path = "../native_audio.rs"]
mod native_audio;
fn main() {
    if let Err(error) = native_audio::run() {
        eprintln!("{error}");
        std::process::exit(1);
    }
}
