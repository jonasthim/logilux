use logilux::dsp::{VoiceConfig, bluevoice, pipewire};
use std::path::PathBuf;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1);
    let plugin =
        PathBuf::from(args.next().ok_or("Pass the built LADSPA module")?).canonicalize()?;
    let print_control_order = match args.next() {
        None => false,
        Some(flag) if flag == "--with-control-order" && args.next().is_none() => true,
        Some(_) => return Err("Expected --with-control-order".into()),
    };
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
    if print_control_order {
        println!("{}", pipewire::VOICE_CONTROL_NAMES.join(","));
    }
    Ok(())
}
