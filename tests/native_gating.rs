use logilux::dsp::bluevoice::{BlueVoiceStream, GatingCompressorSettings, presets};
use logilux::dsp::native_gating::{NativeGatingCompressor, NativeGatingCompressorStream};

fn fixture(name: &str) -> Vec<f32> {
    let path = format!(
        "{}/tests/fixtures/gating/{name}.f32le",
        env!("CARGO_MANIFEST_DIR")
    );
    std::fs::read(path)
        .unwrap()
        .as_chunks::<4>()
        .0
        .iter()
        .map(|b| f32::from_le_bytes(*b))
        .collect()
}
fn defaults() -> GatingCompressorSettings {
    GatingCompressorSettings {
        noise_gate_enabled: true,
        noise_gate_threshold: -48.,
        noise_gate_max_attenuation: -48.,
        noise_gate_attack: 5.,
        noise_gate_release: 250.,
        noise_gate_hold_time: 5.,
        compressor_enabled: true,
        compressor_threshold: 0.,
        compressor_ratio: 4.,
        compressor_pre_gain: 0.,
        compressor_post_gain: 0.,
        compressor_attack: 5.,
        compressor_release: 250.,
    }
}
fn compare(actual: &[f32], expected: &[f32], allowed_words: usize) {
    assert_eq!(actual.len(), expected.len());
    let mut differences = 0;
    for (i, (a, b)) in actual.iter().zip(expected).enumerate() {
        assert!(a.is_finite() && b.is_finite());
        if a.to_bits() != b.to_bits() {
            differences += 1;
            assert!((a - b).abs() <= 2e-8, "sample {i}: {a} versus {b}");
        }
    }
    assert!(
        differences <= allowed_words,
        "{differences} differing words; allowed {allowed_words}"
    );
}

// Wrong ratio, hold, detector, parameter order or pre/post gain breaks native output.
#[test]
fn factory_mono_captures_match() {
    assert_eq!(presets().len(), 12);
    for (i, preset) in presets().iter().enumerate() {
        let mut input = fixture("level_steps-mono-input");
        let mut core =
            NativeGatingCompressor::new(48000., 1, &preset.settings.gating_compressor).unwrap();
        core.process_blocks(&mut input).unwrap();
        compare(
            &input,
            &fixture(&format!("preset-{i:02}-mono-output")),
            if i == 0 { 75 } else { 0 },
        );
        assert_eq!(core.latency_frames(), 256);
    }
}

// Independent asymmetric stereo capture catches unlinked detectors and wrong delay.
#[test]
fn default_stereo_and_static_stage_captures_match() {
    for case in ["quiet_tone", "level_steps", "linked_stereo"] {
        let mut input = fixture(&format!("default-{case}-stereo-input"));
        NativeGatingCompressor::new(48000., 2, &defaults())
            .unwrap()
            .process_blocks(&mut input)
            .unwrap();
        compare(
            &input,
            &fixture(&format!("default-{case}-stereo-output")),
            0,
        );
    }
    for gate in [true, false] {
        let mut settings = presets()[0].settings.gating_compressor.clone();
        settings.noise_gate_enabled = gate;
        settings.compressor_enabled = !gate;
        let mut core = NativeGatingCompressor::new(48000., 1, &settings).unwrap();
        let mut input = fixture("level_steps-mono-input");
        core.process_blocks(&mut input).unwrap();
        compare(
            &input,
            &fixture(if gate {
                "gate-only-mono-output"
            } else {
                "compressor-only-mono-output"
            }),
            0,
        );
        assert_eq!(core.latency_frames(), 128);
    }
}

#[test]
fn core_partition_independence() {
    let mut actual = fixture("default-linked_stereo-stereo-input");
    let expected = fixture("default-linked_stereo-stereo-output");
    let mut core = NativeGatingCompressor::new(48000., 2, &defaults()).unwrap();
    let mut start = 0;
    for frames in [32, 96, 224, 160, 512].into_iter().cycle() {
        let end = (start + frames * 2).min(actual.len());
        core.process_blocks(&mut actual[start..end]).unwrap();
        start = end;
        if start == actual.len() {
            break;
        }
    }
    compare(&actual, &expected, 0);
}

#[test]
fn stream_partition_and_delay_match_native_capture() {
    let settings = &presets()[0].settings.gating_compressor;
    let input = fixture("quiet_tone-mono-input");
    let native = fixture("warm-quiet-mono-output");
    for irregular in [false, true] {
        let mut actual = input.clone();
        let mut stream = NativeGatingCompressorStream::new(48000., settings).unwrap();
        if irregular {
            let mut start = 0;
            for count in [1, 17, 31, 32, 63, 255, 13].into_iter().cycle() {
                let end = (start + count).min(actual.len());
                stream.process(&mut actual[start..end]).unwrap();
                start = end;
                if start == actual.len() {
                    break;
                }
            }
        } else {
            stream.process(&mut actual).unwrap();
        }
        assert!(actual[..32].iter().all(|v| v.to_bits() == 0));
        compare(&actual[32..], &native[..native.len() - 32], 0);
        assert_eq!(stream.buffering_latency_frames(), 32);
        assert_eq!(stream.latency_frames(), 288);
    }
}

#[test]
fn invalid_call_preserves_pcm_and_state() {
    let settings = defaults();
    let mut core = NativeGatingCompressor::new(48000., 1, &settings).unwrap();
    let mut control = NativeGatingCompressor::new(48000., 1, &settings).unwrap();
    core.process_blocks(&mut [0.2; 64]).unwrap();
    control.process_blocks(&mut [0.2; 64]).unwrap();
    for bad in [f32::NAN, f32::INFINITY, 16.01] {
        let mut input = vec![0.4; 96];
        input[95] = bad;
        let before: Vec<_> = input.iter().map(|v| v.to_bits()).collect();
        assert!(core.process_blocks(&mut input).is_err());
        assert_eq!(
            before,
            input.iter().map(|v| v.to_bits()).collect::<Vec<_>>()
        );
    }
    let mut malformed = vec![0.2; 33];
    assert!(core.process_blocks(&mut malformed).is_err());
    assert_eq!(malformed, vec![0.2; 33]);
    let mut actual = vec![0.1; 512];
    let mut expected = actual.clone();
    core.process_blocks(&mut actual).unwrap();
    control.process_blocks(&mut expected).unwrap();
    compare(&actual, &expected, 0);

    let mut stream = NativeGatingCompressorStream::new(48000., &settings).unwrap();
    let mut control = NativeGatingCompressorStream::new(48000., &settings).unwrap();
    stream.process(&mut [0.2; 17]).unwrap();
    control.process(&mut [0.2; 17]).unwrap();
    let mut bad = vec![0.7; 65];
    bad[64] = f32::NAN;
    let before: Vec<_> = bad.iter().map(|v| v.to_bits()).collect();
    assert!(stream.process(&mut bad).is_err());
    assert_eq!(before, bad.iter().map(|v| v.to_bits()).collect::<Vec<_>>());
    let mut actual = vec![0.1; 512];
    let mut expected = actual.clone();
    stream.process(&mut actual).unwrap();
    control.process(&mut expected).unwrap();
    compare(&actual, &expected, 0);
}

#[test]
fn disabled_preserves_finite_bits() {
    let mut settings = defaults();
    settings.noise_gate_enabled = false;
    settings.compressor_enabled = false;
    let mut input = vec![0.; 32];
    input[..4].copy_from_slice(&[-0., f32::MAX, -f32::MAX, f32::MIN_POSITIVE]);
    let original = input.clone();
    let mut core = NativeGatingCompressor::new(48000., 1, &settings).unwrap();
    core.process_blocks(&mut input).unwrap();
    core.process_blocks(&mut []).unwrap();
    compare(&input, &original, 0);
    assert_eq!(core.latency_frames(), 0);
    let mut stream = NativeGatingCompressorStream::new(48000., &settings).unwrap();
    stream.process(&mut input[..3]).unwrap();
    stream.process(&mut input[3..]).unwrap();
    stream.process(&mut []).unwrap();
    compare(&input, &original, 0);
    assert_eq!(stream.latency_frames(), 0);
    assert_eq!(stream.buffering_latency_frames(), 0);
    assert!(core.process_blocks(&mut [f32::NAN; 32]).is_err());
}

#[test]
fn invalid_formats_and_disabled_settings_are_rejected() {
    for rate in [0., 44100., 96000., f32::NAN] {
        assert!(NativeGatingCompressor::new(rate, 1, &defaults()).is_err());
    }
    for channels in [0, 3, usize::MAX] {
        assert!(NativeGatingCompressor::new(48000., channels, &defaults()).is_err());
    }
    for enabled in [false, true] {
        for value in [f32::NAN, f32::INFINITY, 0., 21.] {
            let mut s = defaults();
            s.noise_gate_enabled = enabled;
            s.compressor_enabled = enabled;
            s.compressor_ratio = value;
            assert!(s.validate().is_err());
            assert!(NativeGatingCompressor::new(48000., 1, &s).is_err());
        }
    }
}

// Extreme supported UI values must stay finite through long alternating peaks
// and quiet recovery; zero-attack factory behavior also has native goldens.
#[test]
fn extreme_valid_parameters_remain_finite() {
    for slow in [false, true] {
        let mut settings = defaults();
        settings.noise_gate_threshold = -80.;
        settings.noise_gate_max_attenuation = -60.;
        settings.noise_gate_attack = if slow { 200. } else { 0. };
        settings.noise_gate_release = if slow { 1000. } else { 50. };
        settings.noise_gate_hold_time = if slow { 200. } else { 0. };
        settings.compressor_threshold = -40.;
        settings.compressor_ratio = 20.;
        settings.compressor_pre_gain = 12.;
        settings.compressor_post_gain = 12.;
        settings.compressor_attack = if slow { 200. } else { 0. };
        settings.compressor_release = if slow { 1000. } else { 50. };
        let mut core = NativeGatingCompressor::new(48000., 2, &settings).unwrap();
        let mut input: Vec<_> = (0..65536)
            .map(|i| {
                if i > 32768 {
                    0.0001
                } else if i % 2 == 0 {
                    16.
                } else {
                    -16.
                }
            })
            .collect();
        core.process_blocks(&mut input).unwrap();
        assert!(input.iter().all(|v| v.is_finite() && v.abs() <= 256.));
    }
}

// The actual voice chain must use the measured component and its buffering,
// rather than passing only a standalone component test with unrelated routing.
#[test]
fn microphone_chain_matches_quiet_capture_and_rejects_before_mutation() {
    let mut settings = presets()[0].settings.clone();
    settings.high_pass_filter.enabled = false;
    settings.multi_band_eq.enabled = false;
    settings.noise_reduction.enabled = false;
    settings.de_popper.enabled = false;
    settings.de_esser.enabled = false;
    settings.hard_limiter.enabled = false;
    let input = fixture("quiet_tone-mono-input");
    let native = fixture("warm-quiet-mono-output");
    for irregular in [false, true] {
        let mut actual = input.clone();
        let mut stream = BlueVoiceStream::new(48000., &settings).unwrap();
        let mut start = 0;
        for count in if irregular {
            vec![1, 17, 31, 32, 63, 255, 13]
        } else {
            vec![input.len()]
        }
        .into_iter()
        .cycle()
        {
            let end = (start + count).min(actual.len());
            stream.process(&mut actual[start..end]).unwrap();
            start = end;
            if start == actual.len() {
                break;
            }
        }
        assert!(actual[..32].iter().all(|v| v.to_bits() == 0));
        compare(&actual[32..], &native[..native.len() - 32], 0);
    }
    let mut actual = BlueVoiceStream::new(48000., &settings).unwrap();
    let mut control = BlueVoiceStream::new(48000., &settings).unwrap();
    actual.process(&mut [0.2; 17]).unwrap();
    control.process(&mut [0.2; 17]).unwrap();
    let mut bad = vec![0.4; 65];
    bad[64] = f32::NAN;
    let original: Vec<_> = bad.iter().map(|v| v.to_bits()).collect();
    assert!(actual.process(&mut bad).is_err());
    assert_eq!(
        original,
        bad.iter().map(|v| v.to_bits()).collect::<Vec<_>>()
    );
    let mut a = vec![0.1; 512];
    let mut b = a.clone();
    actual.process(&mut a).unwrap();
    control.process(&mut b).unwrap();
    compare(&a, &b, 0);
}
