use logilux::dsp::character::{CharacterProcessor, CharacterVoice};

const PRESETS: [CharacterVoice; 5] = [
    CharacterVoice::Off,
    CharacterVoice::Giant,
    CharacterVoice::Chipmunk,
    CharacterVoice::Robot,
    CharacterVoice::Radio,
];
fn tone(hz: f32, count: usize) -> Vec<f32> {
    (0..count)
        .map(|i| 0.25 * (std::f32::consts::TAU * hz * i as f32 / 48000.).sin())
        .collect()
}
fn processed(preset: CharacterVoice, input: &[f32]) -> Vec<f32> {
    let mut result = input.to_vec();
    CharacterProcessor::new(preset)
        .process(&mut result)
        .unwrap();
    result
}
fn rms(x: &[f32]) -> f64 {
    (x.iter().map(|x| f64::from(*x).powi(2)).sum::<f64>() / x.len() as f64).sqrt()
}
fn magnitude(samples: &[f32], hz: f64) -> f64 {
    let (mut real, mut imag) = (0., 0.);
    for (i, sample) in samples.iter().enumerate() {
        let angle = std::f64::consts::TAU * hz * i as f64 / 48000.;
        real += f64::from(*sample) * angle.cos();
        imag += f64::from(*sample) * angle.sin();
    }
    real.hypot(imag) / samples.len() as f64
}
#[test]
fn off_preserves_every_sample_bit_including_signed_zero_and_headroom() {
    let input = [-0.0, 0.0, 1.5, -4.0, f32::MIN_POSITIVE, 0.1234567];
    let output = processed(CharacterVoice::Off, &input);
    assert_eq!(
        output.iter().map(|x| x.to_bits()).collect::<Vec<_>>(),
        input.iter().map(|x| x.to_bits()).collect::<Vec<_>>()
    );
}
#[test]
fn character_pitch_changes_frequency_without_changing_duration() {
    let input = tone(220., 96000);
    for (preset, expected) in [
        (CharacterVoice::Giant, 146.8324),
        (CharacterVoice::Chipmunk, 329.6276),
    ] {
        let output = processed(preset, &input);
        assert_eq!(output.len(), 96000);
        let crossings = output[48000..]
            .windows(2)
            .filter(|w| w[0] <= 0. && w[1] > 0.)
            .count() as f64;
        assert!(
            (crossings - expected).abs() < expected * 0.02,
            "{preset:?}: {crossings} Hz"
        );
        assert!(rms(&output[48000..]) > 0.02, "audible output");
    }
}
#[test]
fn arbitrary_reads_produce_the_same_character_stream() {
    let input = tone(311., 8197);
    for preset in PRESETS {
        let expected = processed(preset, &input);
        let mut processor = CharacterProcessor::new(preset);
        let mut actual = input.clone();
        let mut offset = 0;
        for size in [1, 3, 127, 129, 511, 2, 2049, 13, 4096, 1266] {
            let end = (offset + size).min(actual.len());
            processor.process(&mut actual[offset..end]).unwrap();
            offset = end;
        }
        processor.process(&mut actual[offset..]).unwrap();
        assert_eq!(actual, expected, "chunk boundary changed {preset:?}");
    }
}
#[test]
fn silence_stays_silent_and_enabled_output_is_finite_and_bounded() {
    for preset in PRESETS {
        assert!(processed(preset, &vec![0.; 4097]).iter().all(|x| *x == 0.));
        let mut input = tone(173., 12000);
        for x in &mut input {
            *x *= 64.;
        }
        let output = processed(preset, &input);
        assert!(output.iter().all(|x| x.is_finite()));
        if preset != CharacterVoice::Off {
            assert!(output.iter().all(|x| x.abs() <= 1.));
        }
    }
}
#[test]
fn invalid_pcm_does_not_change_samples_or_processing_history() {
    for preset in PRESETS {
        let mut processor = CharacterProcessor::new(preset);
        let mut reference = CharacterProcessor::new(preset);
        let mut prefix = tone(211., 997);
        let mut same = prefix.clone();
        processor.process(&mut prefix).unwrap();
        reference.process(&mut same).unwrap();
        for invalid in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let mut bad = [0.1, invalid, -0.2];
            let before = bad.map(f32::to_bits);
            assert!(processor.process(&mut bad).is_err());
            assert_eq!(bad.map(f32::to_bits), before);
        }
        let mut following = tone(311., 1027);
        let mut expected = following.clone();
        processor.process(&mut following).unwrap();
        reference.process(&mut expected).unwrap();
        assert_eq!(
            following, expected,
            "invalid read advanced {preset:?} state"
        );
    }
}
#[test]
fn robot_adds_metallic_sidebands_while_retaining_speech_carrier() {
    let output = processed(CharacterVoice::Robot, &tone(220., 48000));
    assert!(magnitude(&output, 150.) > 0.03);
    assert!(magnitude(&output, 290.) > 0.03);
    assert!(magnitude(&output, 220.) > 0.015);
    assert!(magnitude(&output, 1000.) < 0.001);
}
#[test]
fn radio_attenuates_low_and_high_frequencies_relative_to_voice_band() {
    let low = processed(CharacterVoice::Radio, &tone(50., 48000));
    let voice = processed(CharacterVoice::Radio, &tone(1000., 48000));
    let high = processed(CharacterVoice::Radio, &tone(12000., 48000));
    assert!(rms(&low[4800..]) < rms(&voice[4800..]) * 0.15);
    assert!(rms(&high[4800..]) < rms(&voice[4800..]) * 0.15);
    assert!(rms(&voice[4800..]) > 0.08);
}

#[test]
fn a_sparse_transient_after_silence_never_poison_pitch_history() {
    for preset in [CharacterVoice::Giant, CharacterVoice::Chipmunk] {
        let mut processor = CharacterProcessor::new(preset);
        let mut signal = vec![0.0; 16384];
        signal[8192] = 0.5;
        processor.process(&mut signal).unwrap();
        assert!(
            signal.iter().all(|x| x.is_finite()),
            "{preset:?} transient produced invalid PCM"
        );
        assert!(signal.iter().any(|x| x.abs() > 0.001), "transient was lost");
        let mut following = tone(220., 48000);
        processor.process(&mut following).unwrap();
        assert!(following.iter().all(|x| x.is_finite()));
        assert!(rms(&following[4800..]) > 0.02);
    }
}

#[test]
fn full_voice_stream_applies_characters_after_both_existing_cleanup_paths() {
    use logilux::dsp::{VoiceConfig, VoiceStream};
    for blue_voice in [false, true] {
        let mut config = serde_json::to_value(VoiceConfig::default()).unwrap();
        config["character"] = "giant".into();
        config["gate_db"] = (-90.).into();
        config["threshold_db"] = 0.into();
        config["ratio"] = 1.into();
        if blue_voice {
            let mut effects = logilux::dsp::bluevoice::presets()[0].settings.clone();
            effects.high_pass_filter.enabled = false;
            effects.multi_band_eq.enabled = false;
            effects.noise_reduction.enabled = false;
            effects.gating_compressor.noise_gate_enabled = false;
            effects.gating_compressor.compressor_enabled = false;
            effects.de_popper.enabled = false;
            effects.de_esser.enabled = false;
            effects.hard_limiter.enabled = false;
            config["blue_voice"] = serde_json::to_value(effects).unwrap();
        }
        let config: VoiceConfig = serde_json::from_value(config).unwrap();
        let mut stream = VoiceStream::new(&config).unwrap();
        let pcm: Vec<u8> = tone(220., 96000)
            .iter()
            .flat_map(|x| x.to_le_bytes())
            .collect();
        let mut output = Vec::new();
        for chunk in pcm.chunks(257 * 4) {
            output.extend(stream.process_pcm(chunk).unwrap());
        }
        assert_eq!(output.len(), pcm.len());
        let samples: Vec<f32> = output
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| f32::from_le_bytes(*b))
            .collect();
        assert!(samples.iter().all(|x| x.is_finite() && x.abs() <= 1.));
        let crossings = samples[48000..]
            .windows(2)
            .filter(|w| w[0] <= 0. && w[1] > 0.)
            .count();
        assert!(
            (crossings as f64 - 146.8324).abs() < 3.,
            "full chain remained at {crossings}Hz (Blue VO!CE={blue_voice})"
        );
    }
}
#[test]
fn global_bypass_remains_bit_exact_with_a_character_selected() {
    use logilux::dsp::{VoiceConfig, VoiceStream};
    let mut json = serde_json::to_value(VoiceConfig::default()).unwrap();
    json["character"] = "chipmunk".into();
    json["bypass"] = true.into();
    let config = serde_json::from_value(json).unwrap();
    let pcm: Vec<u8> = [-0.0_f32, 0., 0.125, -4., 1.5]
        .into_iter()
        .flat_map(f32::to_le_bytes)
        .collect();
    assert_eq!(
        VoiceStream::new(&config)
            .unwrap()
            .process_pcm(&pcm)
            .unwrap(),
        pcm
    );
}
