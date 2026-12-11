use logilux::dsp::{VoiceConfig, bluevoice, pipewire};
use std::path::PathBuf;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let plugin = PathBuf::from(
        std::env::args_os()
            .nth(1)
            .ok_or("Pass the built LADSPA module")?,
    )
    .canonicalize()?;
    let mut effects = bluevoice::presets()[0].settings.clone();
    effects.high_pass_filter.enabled = false;
    effects.multi_band_eq.enabled = false;
    effects.noise_reduction.enabled = false;
    effects.gating_compressor.noise_gate_enabled = false;
    effects.gating_compressor.compressor_enabled = false;
    effects.de_popper.enabled = false;
    effects.de_esser.enabled = false;
    effects.hard_limiter.enabled = true;
    effects.hard_limiter.boost = 6.;
    let microphone = VoiceConfig {
        blue_voice: Some(effects),
        ..VoiceConfig::default()
    };
    let mut gains = [0.; 10];
    gains[5] = 6.;
    println!("{}", pipewire::microphone_graph(&plugin, &microphone)?);
    println!(
        "{}",
        pipewire::equalizer_graph(&plugin, uuid::Uuid::new_v4(), gains)?
    );
    Ok(())
}
