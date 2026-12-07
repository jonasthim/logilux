use logilux::dsp::*;

#[test]
fn voice_stream_config_and_pcm_frames_are_validated() {
    let invalid = VoiceConfig {
        ratio: f32::NAN,
        ..Default::default()
    };
    assert!(VoiceStream::new(&invalid).is_err());
    let mut stream = VoiceStream::new(&VoiceConfig {
        bypass: true,
        ..Default::default()
    })
    .unwrap();
    let input: Vec<u8> = [0.25f32, -0.5, 0.]
        .into_iter()
        .flat_map(f32::to_le_bytes)
        .collect();
    assert_eq!(stream.process_pcm(&input).unwrap(), input);
    assert!(stream.process_pcm(&input[..3]).is_err());
    assert!(stream.process_pcm(&f32::NAN.to_le_bytes()).is_err());
}

#[test]
fn voice_stream_filters_real_pcm() {
    let mut stream = VoiceStream::new(&VoiceConfig::default()).unwrap();
    let silence = vec![0u8; 4096];
    assert_eq!(stream.process_pcm(&silence).unwrap(), silence);
    let input: Vec<u8> = (0..4800)
        .flat_map(|i| {
            (0.8f32 * (i as f32 * std::f32::consts::TAU * 1000. / 48000.).sin()).to_le_bytes()
        })
        .collect();
    let output = stream.process_pcm(&input).unwrap();
    assert!(
        input != output,
        "Processing did not change the synthetic signal"
    );
    assert!(
        output
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| f32::from_le_bytes(*b))
            .all(|v| v.is_finite() && v.abs() <= 1.)
    );
}
#[test]
fn flat_eq_is_transparent_for_stereo() {
    let mut eq = Equalizer::new(48000., 2, [0.; 10]).unwrap();
    let input = vec![0.1, -0.2, 0.3, -0.4];
    let mut out = vec![0.; 4];
    eq.process(&input, &mut out).unwrap();
    assert_eq!(out, input);
}
#[test]
fn center_frequency_gain_matches_decibels() {
    let mut gains = [0.; 10];
    gains[5] = 6.;
    let mut eq = Equalizer::new(48000., 1, gains).unwrap();
    let input: Vec<f32> = (0..48000)
        .map(|i| (0.1 * (std::f64::consts::TAU * 1000. * i as f64 / 48000.).sin()) as f32)
        .collect();
    let mut out = vec![0.; input.len()];
    eq.process(&input, &mut out).unwrap();
    let rms =
        |x: &[f32]| (x.iter().map(|x| f64::from(*x).powi(2)).sum::<f64>() / x.len() as f64).sqrt();
    let db = 20. * (rms(&out[24000..]) / rms(&input[24000..])).log10();
    assert!((db - 6.).abs() < 0.05, "measured {db} dB");
}
#[test]
fn invalid_audio_does_not_poison_filter_state() {
    let mut eq = Equalizer::new(48000., 1, [0.; 10]).unwrap();
    assert!(eq.process(&[f32::NAN], &mut [0.]).is_err());
    let mut out = [0.];
    eq.process(&[0.5], &mut out).unwrap();
    assert_eq!(out, [0.5]);
    assert!(Equalizer::new(0., 2, [0.; 10]).is_err());
}
#[test]
fn bypass_returns_original_samples() {
    let mut gains = [0.; 10];
    gains[4] = 12.;
    let mut eq = Equalizer::new(48000., 1, gains).unwrap();
    eq.set_bypass(true);
    let mut out = [0.; 3];
    eq.process(&[0.1, 0.2, 0.3], &mut out).unwrap();
    assert_eq!(out, [0.1, 0.2, 0.3]);
}
#[test]
fn voice_gate_and_compressor_have_measurable_effect() {
    let mut voice = VoiceProcessor::new(48000., -40., -20., 4.).unwrap();
    let mut quiet = vec![0.0001; 1000];
    voice.process(&mut quiet).unwrap();
    assert!(quiet.iter().all(|v| v.abs() < 1e-6));
    let mut loud = vec![1.; 48000];
    voice.process(&mut loud).unwrap();
    assert!((loud[47999] - 0.177828).abs() < 0.002);
}

#[test]
fn boosted_large_finite_input_cannot_overflow_output() {
    let mut eq = logilux::dsp::Equalizer::new(48000., 1, [12.; 10]).unwrap();
    let input = vec![f32::MAX; 1024];
    let mut output = vec![0.; input.len()];
    eq.process(&input, &mut output).unwrap();
    assert!(output.iter().all(|v| v.is_finite() && v.abs() <= 1.));
}

#[test]
fn legacy_voice_json_defaults_to_disabled_highpass_and_retains_saved_cutoff() {
    let mut json = serde_json::to_value(VoiceConfig::default()).unwrap();
    json.as_object_mut().unwrap().remove("high_pass");
    let legacy: VoiceConfig = serde_json::from_value(json.clone()).unwrap();
    assert_eq!(legacy.high_pass, HighPassConfig::default());
    assert!(
        serde_json::to_value(legacy)
            .unwrap()
            .get("high_pass")
            .is_none()
    );
    for enabled in [true, false, true] {
        json["high_pass"] = serde_json::json!({"enabled": enabled, "cutoff_hz": 135.});
        let saved: VoiceConfig = serde_json::from_value(json.clone()).unwrap();
        assert_eq!(
            serde_json::to_value(saved).unwrap()["high_pass"],
            json["high_pass"]
        );
    }
}
#[test]
fn voice_stream_runs_highpass_before_the_other_stages_and_global_bypass_skips_it() {
    let mut json = serde_json::to_value(VoiceConfig {
        gate_db: -90.,
        ratio: 1.,
        ..Default::default()
    })
    .unwrap();
    json["high_pass"] = serde_json::json!({"enabled": true, "cutoff_hz": 60.});
    let enabled: VoiceConfig = serde_json::from_value(json.clone()).unwrap();
    let mut hp = HighPass::new(
        48000.,
        1,
        &HighPassConfig {
            enabled: true,
            cutoff_hz: 60.,
        },
    )
    .unwrap();
    let mut input = vec![0.25f32; 24_000];
    let raw: Vec<_> = input.iter().flat_map(|x| x.to_le_bytes()).collect();
    hp.process(&mut input).unwrap();
    let prefiltered: Vec<_> = input.iter().flat_map(|x| x.to_le_bytes()).collect();
    json["high_pass"]["enabled"] = false.into();
    let plain: VoiceConfig = serde_json::from_value(json.clone()).unwrap();
    let expected = VoiceStream::new(&plain)
        .unwrap()
        .process_pcm(&prefiltered)
        .unwrap();
    let actual = VoiceStream::new(&enabled)
        .unwrap()
        .process_pcm(&raw)
        .unwrap();
    assert!(
        actual == expected,
        "VoiceStream skipped or misplaced high-pass"
    );
    json["bypass"] = true.into();
    json["high_pass"]["enabled"] = true.into();
    let bypass: VoiceConfig = serde_json::from_value(json).unwrap();
    let signed: Vec<_> = [-0.0f32, 0., 0.25, f32::MAX]
        .iter()
        .flat_map(|x| x.to_le_bytes())
        .collect();
    assert_eq!(
        VoiceStream::new(&bypass)
            .unwrap()
            .process_pcm(&signed)
            .unwrap(),
        signed
    );
}
#[test]
fn invalid_saved_cutoff_is_rejected_even_with_processing_bypassed() {
    for cutoff in [0., 401.] {
        let mut json = serde_json::to_value(VoiceConfig {
            bypass: true,
            ..Default::default()
        })
        .unwrap();
        json["high_pass"] = serde_json::json!({"enabled": false, "cutoff_hz": cutoff});
        let config: VoiceConfig = serde_json::from_value(json).unwrap();
        assert!(VoiceStream::new(&config).is_err());
    }
}

#[test]
fn full_voice_preset_runs_as_one_chain_and_survives_json() {
    use logilux::dsp::bluevoice::{BlueVoiceStream, presets};
    let settings = presets()
        .iter()
        .find(|p| p.name == "Broadcaster 1")
        .unwrap()
        .settings
        .clone();
    let mut json = serde_json::to_value(VoiceConfig {
        eq: [12.; 10],
        ratio: 20.,
        ..Default::default()
    })
    .unwrap();
    json["blue_voice"] = serde_json::to_value(&settings).unwrap();
    let config: VoiceConfig = serde_json::from_value(json.clone()).unwrap();
    assert_eq!(
        serde_json::to_value(&config).unwrap()["blue_voice"],
        json["blue_voice"]
    );
    let mut expected: Vec<f32> = (0..8192)
        .map(|i| (i as f32 * std::f32::consts::TAU * 1000. / 48000.).sin() * 0.1)
        .collect();
    let raw: Vec<_> = expected.iter().flat_map(|x| x.to_le_bytes()).collect();
    BlueVoiceStream::new(48000., &settings)
        .unwrap()
        .process(&mut expected)
        .unwrap();
    let mut stream = VoiceStream::new(&config).unwrap();
    let mut actual = vec![];
    for chunk in raw.chunks(148) {
        actual.extend(stream.process_pcm(chunk).unwrap());
    }
    let wanted: Vec<_> = expected.iter().flat_map(|x| x.to_le_bytes()).collect();
    assert!(
        actual == wanted,
        "Full preset was skipped or legacy DSP also ran"
    );
    json["bypass"] = true.into();
    let mut bypass = VoiceStream::new(&serde_json::from_value(json).unwrap()).unwrap();
    let signed: Vec<_> = [-0.0f32, 0., f32::MAX, -0.25]
        .iter()
        .flat_map(|x| x.to_le_bytes())
        .collect();
    assert_eq!(bypass.process_pcm(&signed).unwrap(), signed);
}
#[test]
fn invalid_full_voice_config_is_rejected_before_bypassed_stream_starts() {
    let mut json = serde_json::to_value(VoiceConfig {
        bypass: true,
        ..Default::default()
    })
    .unwrap();
    json["blue_voice"] =
        serde_json::to_value(&logilux::dsp::bluevoice::presets()[0].settings).unwrap();
    json["blue_voice"]["high_pass_filter"]["frequency"] = 0.into();
    let config: VoiceConfig = serde_json::from_value(json).unwrap();
    assert!(VoiceStream::new(&config).is_err());
}
