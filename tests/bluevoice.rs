use logilux::dsp::bluevoice::{
    BandCompressorSettings, BlueVoiceSettings, BlueVoiceStream, presets,
};
use logilux::dsp::native_gating::NativeGatingCompressor;
use logilux::dsp::native_limiter::{NativeLimiterConfig, NativeLimiterStream};
use logilux::dsp::{HighPass, HighPassConfig, VoiceConfig, VoiceStream};

const NOISE_STREAM_DELAY: usize = 1024;

fn disabled() -> BlueVoiceSettings {
    let mut s = presets()
        .iter()
        .find(|p| p.name == "Broadcaster 1")
        .unwrap()
        .settings
        .clone();
    s.high_pass_filter.enabled = false;
    s.multi_band_eq.enabled = false;
    s.noise_reduction.enabled = false;
    s.gating_compressor.noise_gate_enabled = false;
    s.gating_compressor.compressor_enabled = false;
    s.de_popper.enabled = false;
    s.de_esser.enabled = false;
    s.hard_limiter.enabled = false;
    s
}
fn run(s: &BlueVoiceSettings, mut x: Vec<f32>) -> Vec<f32> {
    BlueVoiceStream::new(48000., s)
        .unwrap()
        .process(&mut x)
        .unwrap();
    x
}
fn tone(hz: f64, amplitude: f64, count: usize) -> Vec<f32> {
    (0..count)
        .map(|i| (amplitude * (std::f64::consts::TAU * hz * i as f64 / 48000.).sin()) as f32)
        .collect()
}
fn rms(x: &[f32]) -> f64 {
    (x.iter().map(|x| f64::from(*x).powi(2)).sum::<f64>() / x.len() as f64).sqrt()
}
fn bits(x: &[f32]) -> Vec<u32> {
    x.iter().map(|x| x.to_bits()).collect()
}

fn captured_pcm(pcm: &[u8]) -> Vec<f32> {
    let (words, rest) = pcm.as_chunks::<4>();
    assert!(rest.is_empty());
    words.iter().map(|&word| f32::from_le_bytes(word)).collect()
}

fn compare_pcm(actual: &[f32], expected: &[f32], tolerance: f32) {
    assert_eq!(actual.len(), expected.len());
    assert!(actual.iter().chain(expected).all(|value| value.is_finite()));
    let worst = actual
        .iter()
        .zip(expected)
        .map(|(a, b)| (a - b).abs())
        .fold(0., f32::max);
    assert!(
        worst <= tolerance,
        "worst error {worst}, tolerance {tolerance}"
    );
}

#[test]
fn stereo_voice_chain_matches_gating_core_across_read_boundaries() {
    let input: Vec<f32> = (0..32768)
        .flat_map(|frame| {
            let left = if frame % 8192 < 6144 { 0.45 } else { 0.001 };
            let right = if frame % 16384 < 12288 { 0.001 } else { 0.12 };
            [
                if frame % 32 < 16 { left } else { -left },
                if frame % 50 < 25 { right } else { -right },
            ]
        })
        .collect();
    const ADAPTER_SAMPLES: usize = 32 * 2;
    for (gate, compressor) in [(true, false), (false, true), (true, true)] {
        let mut settings = disabled();
        settings.gating_compressor.noise_gate_enabled = gate;
        settings.gating_compressor.compressor_enabled = compressor;
        let mut core = NativeGatingCompressor::new(48000., 2, &settings.gating_compressor).unwrap();
        let mut expected = input.clone();
        core.process_blocks(&mut expected).unwrap();

        let mut independent_right: Vec<_> = input.iter().copied().skip(1).step_by(2).collect();
        NativeGatingCompressor::new(48000., 1, &settings.gating_compressor)
            .unwrap()
            .process_blocks(&mut independent_right)
            .unwrap();
        assert!(
            expected
                .iter()
                .skip(1)
                .step_by(2)
                .zip(independent_right)
                .any(|(linked, independent)| (linked - independent).abs() > 0.0001)
        );

        let config = VoiceConfig {
            blue_voice: Some(settings),
            ..VoiceConfig::default()
        };
        for chunk_sizes in [&[input.len() / 2][..], &[1, 17, 63, 31, 255, 13][..]] {
            let mut stream = VoiceStream::for_channels(&config, 2).unwrap();
            let mut actual = input.clone();
            let mut offset = 0;
            for frames in chunk_sizes.iter().cycle() {
                let end = (offset + frames * 2).min(actual.len());
                stream.process_samples(&mut actual[offset..end]).unwrap();
                offset = end;
                if offset == actual.len() {
                    break;
                }
            }
            assert!(
                actual[..ADAPTER_SAMPLES]
                    .iter()
                    .all(|sample| sample.to_bits() == 0)
            );
            compare_pcm(
                &actual[ADAPTER_SAMPLES..],
                &expected[..expected.len() - ADAPTER_SAMPLES],
                0.,
            );
        }
    }
}

#[test]
fn microphone_eq_matches_native_impulses() {
    let mut broadcaster = disabled();
    broadcaster.multi_band_eq.enabled = true;
    let mut mid_only = broadcaster.clone();
    let eq = &mut mid_only.multi_band_eq;
    eq.low_band_filter.gain = 0.;
    eq.mid_band_filter.gain = 10.;
    eq.mid_band_filter.q = 2.;
    eq.high_band_filter.gain = 0.;
    for (settings, pcm) in [
        (
            broadcaster,
            include_bytes!("fixtures/voice-eq/broadcaster-impulse.f32le").as_slice(),
        ),
        (
            mid_only,
            include_bytes!("fixtures/voice-eq/mid_only-impulse.f32le").as_slice(),
        ),
    ] {
        let expected = captured_pcm(pcm);
        let mut input = vec![0.; expected.len()];
        input[0] = 0.25;
        compare_pcm(&run(&settings, input), &expected, 1e-6);
    }
}

#[test]
fn microphone_gate_tracks_input_before_voice_eq() {
    let dry = captured_pcm(include_bytes!("fixtures/voice-eq/dry-gate-order.f32le"));
    let native = captured_pcm(include_bytes!("fixtures/voice-eq/both-gate-order.f32le"));
    // The full reference wrapper has 128 frames of overhead. The Rust gate
    // uses 32 frames to adapt arbitrary reads to its DSP block. The core
    // gate's 128-frame delay is present on both sides.
    let mut actual = dry[128..].to_vec();
    let expected = &native[96..96 + actual.len()];
    let mut settings = disabled();
    let eq = &mut settings.multi_band_eq;
    eq.enabled = true;
    eq.low_band_filter.gain = 0.;
    eq.mid_band_filter.gain = 10.;
    eq.mid_band_filter.q = 2.;
    eq.high_band_filter.gain = 0.;
    let gate = &mut settings.gating_compressor;
    gate.noise_gate_enabled = true;
    gate.noise_gate_threshold = -30.;
    gate.noise_gate_max_attenuation = -15.;
    gate.noise_gate_attack = 0.;
    gate.noise_gate_release = 50.;
    gate.noise_gate_hold_time = 0.;
    let mut stream = BlueVoiceStream::new(48000., &settings).unwrap();
    for block in actual.chunks_mut(157) {
        stream.process(block).unwrap();
    }
    compare_pcm(&actual, expected, 2e-5);
}

#[test]
fn all_stages_off_preserves_every_finite_pcm_bit() {
    let x = vec![-0., 0., f32::from_bits(1), -0.5, 0.125, f32::MAX, f32::MIN];
    assert_eq!(bits(&run(&disabled(), x.clone())), bits(&x));
}

#[test]
fn highpass_is_the_measured_stage_including_read_phase() {
    let mut s = disabled();
    s.high_pass_filter.enabled = true;
    s.high_pass_filter.frequency = 60.;
    let mut expected = tone(17., 0.2, 17003);
    let mut actual = expected.clone();
    HighPass::new(
        48000.,
        1,
        &HighPassConfig {
            enabled: true,
            cutoff_hz: 60.,
        },
    )
    .unwrap()
    .process(&mut expected)
    .unwrap();
    BlueVoiceStream::new(48000., &s)
        .unwrap()
        .process(&mut actual)
        .unwrap();
    assert_eq!(bits(&actual), bits(&expected));
}

#[test]
fn eq_uses_frequency_gain_and_q_in_three_independent_bands() {
    for (band, frequency, gain) in [(0, 150., 6.), (1, 1000., -9.), (2, 6200., 8.)] {
        let mut s = disabled();
        s.multi_band_eq.enabled = true;
        for b in [
            &mut s.multi_band_eq.low_band_filter,
            &mut s.multi_band_eq.mid_band_filter,
            &mut s.multi_band_eq.high_band_filter,
        ] {
            b.gain = 0.;
        }
        let b = match band {
            0 => &mut s.multi_band_eq.low_band_filter,
            1 => &mut s.multi_band_eq.mid_band_filter,
            _ => &mut s.multi_band_eq.high_band_filter,
        };
        b.frequency = frequency;
        b.gain = gain;
        b.q = 2.;
        let input = tone(f64::from(frequency), 0.02, 48000);
        let out = run(&s, input.clone());
        let measured = 20. * (rms(&out[24000..]) / rms(&input[24000..])).log10();
        assert!(
            (measured - f64::from(gain)).abs() < 0.08,
            "band {band}: measured {measured}dB"
        );
        let offset = tone(f64::from(frequency) * 1.5, 0.02, 48000);
        let narrow = rms(&run(&s, offset.clone())[24000..]);
        let b = match band {
            0 => &mut s.multi_band_eq.low_band_filter,
            1 => &mut s.multi_band_eq.mid_band_filter,
            _ => &mut s.multi_band_eq.high_band_filter,
        };
        b.q = 0.5;
        let wide = rms(&run(&s, offset)[24000..]);
        assert!(
            (wide - narrow).abs() > 0.0005,
            "Q did not change off-center response"
        );
    }
}

#[test]
fn gate_holds_then_releases_to_configured_attenuation() {
    let mut s = disabled();
    let g = &mut s.gating_compressor;
    g.noise_gate_enabled = true;
    g.noise_gate_threshold = -30.;
    g.noise_gate_attack = 0.;
    g.noise_gate_release = 50.;
    g.noise_gate_hold_time = 100.;
    g.noise_gate_max_attenuation = -40.;
    let mut x = vec![0.2; 4800];
    x.extend(vec![0.001; 24000]);
    let y = run(&s, x);
    assert!(
        (y[4800 + 2400] - 0.001).abs() < 0.00002,
        "gate closed during hold"
    );
    assert!(y[28000] < 0.000011, "gate did not reach -40dB attenuation");
    let mut no_hold = s.clone();
    no_hold.gating_compressor.noise_gate_hold_time = 0.;
    let mut x = vec![0.2; 4800];
    x.extend(vec![0.001; 24000]);
    let z = run(&no_hold, x);
    assert!(z[7200] < y[7200] * 0.55, "hold time had no effect");
}

#[test]
fn gate_attack_release_and_floor_each_control_the_envelope() {
    let mut s = disabled();
    let g = &mut s.gating_compressor;
    g.noise_gate_enabled = true;
    g.noise_gate_hold_time = 0.;
    g.noise_gate_attack = 0.;
    g.noise_gate_release = 50.;
    g.noise_gate_max_attenuation = -40.;
    // Native gate starts open. Let the quiet prefix close it before testing
    // opening attack, and account for the 128 + 32 frame signal delay.
    let mut opening = vec![0.00001; 32768];
    opening.extend(vec![0.2; 4800]);
    let fast = run(&s, opening.clone());
    s.gating_compressor.noise_gate_attack = 200.;
    let slow = run(&s, opening);
    let opening_probe = 32768 + 160 + 480;
    assert!(
        fast[opening_probe] > slow[opening_probe] * 10.,
        "opening attack was ignored"
    );
    s.gating_compressor.noise_gate_attack = 0.;
    let mut x = vec![0.2; 4800];
    x.extend(vec![0.00001; 24000]);
    let fast = run(&s, x.clone());
    s.gating_compressor.noise_gate_release = 1000.;
    let slow = run(&s, x.clone());
    assert!(
        slow[24000] > fast[24000] * 5.,
        "closing release was ignored"
    );
    s.gating_compressor.noise_gate_max_attenuation = 0.;
    let open = run(&s, x.clone());
    assert!(open[..160].iter().all(|v| v.to_bits() == 0));
    assert_eq!(
        bits(&open[160..]),
        bits(&x[..x.len() - 160]),
        "0dB floor changed gain beyond the measured signal delay"
    );
}

#[test]
fn compressor_follows_ratio_pre_post_gain_and_attack_release() {
    let mut s = disabled();
    let g = &mut s.gating_compressor;
    g.compressor_enabled = true;
    g.compressor_threshold = -20.;
    g.compressor_ratio = 4.;
    g.compressor_pre_gain = 0.;
    g.compressor_post_gain = 0.;
    g.compressor_attack = 100.;
    g.compressor_release = 100.;
    let y = run(&s, vec![1.; 48000]);
    assert!(y[..160].iter().all(|v| v.to_bits() == 0));
    assert!(
        y[160] > 0.9,
        "attack must not instantly jump to steady reduction after signal delay"
    );
    let mut instantaneous = s.clone();
    instantaneous.gating_compressor.compressor_attack = 0.;
    let zero_attack = run(&instantaneous, vec![1.; 48000]);
    assert!(
        y[160] > zero_attack[160] * 4.,
        "compressor attack had no effect"
    );
    assert!(
        (y[47999] - 0.177828).abs() < 0.002,
        "ratio/threshold wrong: {}",
        y[47999]
    );
    let mut gain = s.clone();
    gain.gating_compressor.compressor_ratio = 1.;
    gain.gating_compressor.compressor_pre_gain = 6.;
    gain.gating_compressor.compressor_post_gain = 6.;
    let y = run(&gain, vec![0.01; 48000]);
    assert!(
        (y[47999] - 0.0398107).abs() < 0.0001,
        "pre/post gain not applied"
    );
    let mut x = vec![1.; 24000];
    x.extend(vec![0.01; 24000]);
    let slow = run(&s, x.clone());
    let mut fast = s.clone();
    fast.gating_compressor.compressor_release = 1000.;
    let slower = run(&fast, x);
    assert!(
        slow[30000] > slower[30000] * 1.3,
        "release time did not affect gain recovery"
    );
}

#[test]
fn multiband_cleanup_matches_guarded_native_mixed_transients_across_reads() {
    fn filter(frequency: f32) -> BandCompressorSettings {
        BandCompressorSettings {
            enabled: true,
            frequency,
            width: 1.0,
            threshold: -20.0,
            max_attenuation: -20.0,
            attack: 1.0,
            release: 80.0,
        }
    }

    let input = captured_pcm(include_bytes!("fixtures/native-cleanup-bands/dry.f32le"));
    for (low_release, high_attack, native) in [
        (
            80.0,
            1.0,
            include_bytes!("fixtures/native-cleanup-bands/reference.f32le"),
        ),
        (
            80.0,
            40.0,
            include_bytes!("fixtures/native-cleanup-bands/high-attack.f32le"),
        ),
        (
            250.0,
            1.0,
            include_bytes!("fixtures/native-cleanup-bands/low-release.f32le"),
        ),
    ] {
        let mut settings = disabled();
        settings.de_popper = filter(120.0);
        settings.de_popper.release = low_release;
        settings.de_esser = filter(4500.0);
        settings.de_esser.attack = high_attack;
        let mut stream = BlueVoiceStream::new(48000.0, &settings).unwrap();
        let mut output = input.clone();
        let mut remaining = output.as_mut_slice();
        for length in [1, 157, 3, 509].into_iter().cycle() {
            if remaining.is_empty() {
                break;
            }
            let (read, rest) = remaining.split_at_mut(length.min(remaining.len()));
            stream.process(read).unwrap();
            remaining = rest;
        }
        let expected = captured_pcm(native);
        assert!(output[..160].iter().all(|&sample| sample == 0.0));
        compare_pcm(&output[32..], &expected[..expected.len() - 32], 1.5e-5);
        assert_eq!(bits(&output), bits(&run(&settings, input.clone())));
    }
}

#[test]
fn stereo_band_cleanup_matches_the_linked_native_reference() {
    let preset = presets()
        .iter()
        .find(|preset| preset.name == "Classic Radio")
        .unwrap();
    let mut settings = disabled();
    settings.de_popper = preset.settings.de_popper.clone();
    settings.de_esser = preset.settings.de_esser.clone();
    let config = VoiceConfig {
        blue_voice: Some(settings),
        ..VoiceConfig::default()
    };
    let mut samples = captured_pcm(include_bytes!(
        "fixtures/native-cleanup-bands/classic-radio-stereo-dry.f32le"
    ));
    let expected = captured_pcm(include_bytes!(
        "fixtures/native-cleanup-bands/classic-radio-stereo-bands.f32le"
    ));
    let mut stream = VoiceStream::for_channels(&config, 2).unwrap();
    for read in samples.chunks_mut(157 * 2) {
        stream.process_samples(read).unwrap();
    }

    // The Rust adapter adds 32 frames to the native band stage's delay.
    let offset = (71_680 + 32) * 2;
    compare_pcm(&samples[offset..], &expected, 0.00002);
}

#[test]
fn factory_cleanup_matches_all_guarded_native_preset_captures() {
    // The delay difference is one noise input block and one block in each
    // of the gate/compressor, band cleanup and limiter adapters.
    const ADAPTER_FRAMES: usize = 256 + 3 * 32;
    let input = captured_pcm(include_bytes!("fixtures/native-cleanup-presets/dry.f32le"));
    let captures = [
        (
            "Warm and Vintage",
            include_bytes!("fixtures/native-cleanup-presets/warm.f32le"),
        ),
        (
            "Low Voice - Loud",
            include_bytes!("fixtures/native-cleanup-presets/low-loud.f32le"),
        ),
        (
            "Low Voice - Soft",
            include_bytes!("fixtures/native-cleanup-presets/low-soft.f32le"),
        ),
        (
            "High Voice - Soft",
            include_bytes!("fixtures/native-cleanup-presets/high-soft.f32le"),
        ),
        (
            "High Voice - Loud",
            include_bytes!("fixtures/native-cleanup-presets/high-loud.f32le"),
        ),
        (
            "FM",
            include_bytes!("fixtures/native-cleanup-presets/fm.f32le"),
        ),
        (
            "Crisp and Warm",
            include_bytes!("fixtures/native-cleanup-presets/crisp-and-warm.f32le"),
        ),
        (
            "Classic Radio",
            include_bytes!("fixtures/native-cleanup-presets/classic-radio.f32le"),
        ),
        (
            "Broadcaster 2",
            include_bytes!("fixtures/native-cleanup-presets/broadcaster-2.f32le"),
        ),
        (
            "Broadcaster 1",
            include_bytes!("fixtures/native-cleanup-presets/broadcaster.f32le"),
        ),
        (
            "Bass Boost",
            include_bytes!("fixtures/native-cleanup-presets/bass-boost.f32le"),
        ),
        (
            "AM",
            include_bytes!("fixtures/native-cleanup-presets/am.f32le"),
        ),
    ];
    assert_eq!(presets().len(), captures.len());
    for (name, native) in captures {
        let preset = presets()
            .iter()
            .find(|preset| preset.name == name)
            .unwrap_or_else(|| panic!("No factory preset named {name}"));
        let config = VoiceConfig {
            blue_voice: Some(preset.settings.clone()),
            ..VoiceConfig::default()
        };
        let mut output = input.clone();
        let mut stream = VoiceStream::new(&config).unwrap();
        for read in output.chunks_mut(157) {
            stream.process_samples(read).unwrap();
        }
        let expected = captured_pcm(native);
        assert_eq!(output.len(), expected.len());
        let output = &output[ADAPTER_FRAMES..];
        let expected = &expected[..expected.len() - ADAPTER_FRAMES];
        let mut squared_error = 0.0;
        let mut peak_error = 0.0_f64;
        for (&actual, &reference) in output.iter().zip(expected) {
            let difference = (f64::from(actual) - f64::from(reference)).abs();
            assert!(difference.is_finite(), "{name} output must be finite");
            squared_error += difference * difference;
            peak_error = peak_error.max(difference);
        }
        let rms_error = (squared_error / expected.len() as f64).sqrt();
        let (rms_limit, peak_limit) = match name {
            "Warm and Vintage" | "Broadcaster 1" => (0.00015, 0.0022),
            "AM" => (0.00008, 0.0022),
            _ => (0.00022, 0.003),
        };
        eprintln!("{name}: RMS error {rms_error:.8}, peak error {peak_error:.8}");
        assert!(
            rms_error < rms_limit && peak_error <= peak_limit,
            "{name}: expected RMS below {rms_limit} and peak at most {peak_limit}"
        );
    }
}

#[test]
fn factory_am_voice_matches_captured_noise_recovery() {
    // All enabled stages add 352 more frames than the native capture.
    const ADAPTER_FRAMES: usize = 352;
    const WINDOW: usize = 4096;
    let preset = presets().iter().find(|preset| preset.name == "AM").unwrap();
    let config = VoiceConfig {
        blue_voice: Some(preset.settings.clone()),
        ..VoiceConfig::default()
    };
    let mut output = captured_pcm(include_bytes!("fixtures/native-cleanup-presets/dry.f32le"));
    let mut stream = VoiceStream::new(&config).unwrap();
    for read in output.chunks_mut(157) {
        stream.process_samples(read).unwrap();
    }
    let reference = captured_pcm(include_bytes!("fixtures/native-cleanup-presets/am.f32le"));
    for offset in [24_576, 49_152, 196_608] {
        let expected = &reference[offset..offset + WINDOW];
        let start = offset + ADAPTER_FRAMES;
        let actual = &output[start..start + WINDOW];
        compare_pcm(actual, expected, 0.0022);
        let error = actual
            .iter()
            .zip(expected)
            .map(|(&actual, &reference)| (f64::from(actual) - f64::from(reference)).powi(2))
            .sum::<f64>();
        let rms = (error / WINDOW as f64).sqrt();
        assert!(
            rms < 0.00040,
            "AM reference window {offset} RMS error {rms}"
        );
    }
}

#[test]
fn either_cleanup_band_or_both_add_one_160_frame_delay() {
    for (low, high) in [(true, false), (false, true), (true, true)] {
        let mut settings = disabled();
        settings.de_popper.enabled = low;
        settings.de_popper.max_attenuation = 0.0;
        settings.de_esser.enabled = high;
        settings.de_esser.max_attenuation = 0.0;
        let mut input = vec![0.0; 512];
        input[0] = 0.5;
        let output = run(&settings, input);
        assert_eq!(impulse_peak(&output), Some(160));
        assert_eq!(output[160], 0.5);
    }
}

#[test]
fn band_reducers_favor_configured_deesser_and_depopper_ranges() {
    for (de_esser, center, outside) in [(true, 5500., 300.), (false, 170., 5000.)] {
        let mut s = disabled();
        let b = if de_esser {
            &mut s.de_esser
        } else {
            &mut s.de_popper
        };
        b.enabled = true;
        b.frequency = center as f32;
        b.width = 2.;
        b.threshold = -30.;
        b.max_attenuation = -20.;
        b.attack = 0.;
        b.release = 100.;
        let x = tone(center, 0.3, 48000);
        let y = run(&s, x.clone());
        let inside = rms(&y[24000..]) / rms(&x[24000..]);
        let x = tone(outside, 0.3, 48000);
        let y = run(&s, x.clone());
        let outside_gain = rms(&y[24000..]) / rms(&x[24000..]);
        assert!(inside < 0.3, "target band was not reduced: {inside}");
        assert!(
            outside_gain > 0.85,
            "unrelated frequencies were reduced: {outside_gain}"
        );
    }
}

fn amplitude_at(x: &[f32], frequency: f64) -> f64 {
    let (mut real, mut imaginary) = (0., 0.);
    for (i, x) in x.iter().enumerate() {
        let phase = std::f64::consts::TAU * frequency * i as f64 / 48000.;
        real += f64::from(*x) * phase.cos();
        imaginary += f64::from(*x) * phase.sin();
    }
    2. * real.hypot(imaginary) / x.len() as f64
}

#[test]
fn band_reduction_preserves_other_frequencies_in_the_same_signal() {
    for (esser, center, outside) in [(true, 5500., 300.), (false, 170., 5000.)] {
        let mut s = disabled();
        let b = if esser {
            &mut s.de_esser
        } else {
            &mut s.de_popper
        };
        b.enabled = true;
        b.frequency = center as f32;
        b.width = 2.;
        b.threshold = -35.;
        b.max_attenuation = -20.;
        b.attack = 0.;
        let mut x = tone(center, 0.2, 96000);
        for (x, other) in x.iter_mut().zip(tone(outside, 0.1, 96000)) {
            *x += other;
        }
        let y = run(&s, x);
        assert!(
            amplitude_at(&y[48000..], center) < 0.04,
            "selected component survived"
        );
        assert!(
            amplitude_at(&y[48000..], outside) > 0.09,
            "band reduction became broadband compression"
        );
    }
}

#[test]
fn band_reducer_width_floor_and_timing_change_only_the_selected_dynamics() {
    let mut s = disabled();
    let b = &mut s.de_esser;
    b.enabled = true;
    b.frequency = 5500.;
    b.width = 0.25;
    b.threshold = -35.;
    b.max_attenuation = -20.;
    b.attack = 0.;
    b.release = 20.;
    let x = tone(7700., 0.2, 48000);
    let wide = run(&s, x.clone());
    s.de_esser.width = 20.;
    let narrow = run(&s, x);
    assert!(
        rms(&wide[24000..]) < rms(&narrow[24000..]) * 0.6,
        "band width was ignored"
    );
    s.de_esser.width = 2.;
    let x = tone(5500., 0.2, 48000);
    let reference = rms(&x[24000..]);
    for attenuation in [-12.0, -3.0] {
        s.de_esser.max_attenuation = attenuation;
        let output = run(&s, x.clone());
        let measured = (20.0 * (rms(&output[24000..]) / reference).log10()) as f32;
        assert!(
            (measured - attenuation).abs() < 0.02,
            "expected the band to reach its {attenuation} dB limit, measured {measured} dB"
        );
    }
    s.de_esser.max_attenuation = -20.;
    let x = tone(5500., 0.2, 48000);
    let fast = run(&s, x.clone());
    s.de_esser.attack = 200.;
    let slow = run(&s, x);
    assert!(
        rms(&slow[1000..2400]) > rms(&fast[1000..2400]) * 3.,
        "band attack was ignored"
    );
    s.de_esser.attack = 0.;
    let mut x = tone(5500., 0.2, 48000);
    x.extend(tone(5500., 0.001, 24000));
    let fast = run(&s, x.clone());
    s.de_esser.release = 1000.;
    let slow = run(&s, x);
    assert!(
        rms(&fast[56000..60000]) > rms(&slow[56000..60000]) * 3.,
        "band release was ignored"
    );
}

fn noise(count: usize, seed: &mut u32, amplitude: f32) -> Vec<f32> {
    (0..count)
        .map(|_| {
            *seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            ((*seed >> 8) as f32 / 8388608. - 1.) * amplitude
        })
        .collect()
}

#[test]
fn noise_reduction_matches_measured_onsets_while_reducing_background() {
    fn harmonic_amplitude(signal: &[f32], frequencies: &[f64]) -> f64 {
        frequencies
            .iter()
            .map(|&frequency| {
                let step = std::f64::consts::TAU * frequency / 48_000.;
                let (real, imaginary) =
                    signal
                        .iter()
                        .enumerate()
                        .fold((0., 0.), |(real, imaginary), (i, &sample)| {
                            let (sin, cos) = (step * i as f64).sin_cos();
                            (
                                real + f64::from(sample) * cos,
                                imaginary + f64::from(sample) * sin,
                            )
                        });
                real.powi(2) + imaginary.powi(2)
            })
            .sum::<f64>()
            .sqrt()
    }

    let mut settings = disabled();
    settings.noise_reduction.enabled = true;
    settings.noise_reduction.sensitivity = 5.;
    settings.noise_reduction.bias = 2.;
    settings.noise_reduction.max_attenuation = -30.;
    settings.noise_reduction.release = 270.;

    for (name, fixture, frequencies, reference_gain) in [
        (
            "broadband noise then a tone",
            include_bytes!("fixtures/voice-noise/white-onset.f32le").as_slice(),
            &[1000.][..],
            0.665,
        ),
        (
            "fan-like noise then a harmonic onset",
            include_bytes!("fixtures/voice-noise/harmonic-onset.f32le").as_slice(),
            &[500., 1000., 1500.][..],
            0.520,
        ),
    ] {
        let input = captured_pcm(fixture);
        let mut output = input.clone();
        let mut stream = BlueVoiceStream::new(48000., &settings).unwrap();
        for block in output.chunks_mut(157) {
            stream.process(block).unwrap();
        }
        let delay = NOISE_STREAM_DELAY;
        let noise_gain = rms(&output[48_000 + delay..57_600 + delay]) / rms(&input[48_000..57_600]);
        assert!(noise_gain < 0.75, "{name} background gain {noise_gain}");
        let start = 61_920;
        let end = 62_880;
        let onset_gain = harmonic_amplitude(&output[start + delay..end + delay], frequencies)
            / harmonic_amplitude(&input[start..end], frequencies);
        assert!(
            (onset_gain - reference_gain).abs() < 0.025,
            "{name} onset gain {onset_gain} differs from native {reference_gain}"
        );
    }
}

#[test]
fn noise_attenuation_cap_scales_the_same_reduction() {
    let source = captured_pcm(include_bytes!("fixtures/voice-noise/harmonic-onset.f32le"));
    let mut settings = disabled();
    let noise = &mut settings.noise_reduction;
    noise.enabled = true;
    noise.sensitivity = 5.;
    noise.bias = 2.;
    noise.release = 270.;
    noise.max_attenuation = 0.;
    let dry = run(&settings, source.clone());
    settings.noise_reduction.max_attenuation = -30.;
    let capped = run(&settings, source.clone());
    assert!(dry.iter().zip(&capped).any(|(a, b)| (a - b).abs() > 0.015));

    let cap_depth = |db: f32| 1. - 10_f32.powf(db / 20.);
    for limit in [-3., -60.] {
        settings.noise_reduction.max_attenuation = limit;
        let actual = run(&settings, source.clone());
        let scale = cap_depth(limit) / cap_depth(-30.);
        let expected = dry
            .iter()
            .zip(&capped)
            .map(|(&dry, &wet)| dry + scale * (wet - dry))
            .collect::<Vec<_>>();
        compare_pcm(&actual, &expected, 1e-6);
    }
}

#[test]
fn native_noise_band_stream_matches_a_falling_background_across_reads() {
    let mut settings = disabled();
    let noise = &mut settings.noise_reduction;
    noise.enabled = true;
    noise.sensitivity = 5.;
    noise.bias = 2.;
    noise.release = 270.;
    noise.max_attenuation = -30.;
    let mut input = captured_pcm(include_bytes!(
        "fixtures/native-noise-band/falling-white-input.f32le"
    ));
    let expected = captured_pcm(include_bytes!(
        "fixtures/native-noise-band/falling-white-native.f32le"
    ));
    // The sample-stream adapter holds one reference block before the first output.
    let adapter = 256;
    input.resize(input.len() + adapter, 0.);
    let contiguous = run(&settings, input.clone());
    let mut stream = BlueVoiceStream::new(48000., &settings).unwrap();
    for block in input.chunks_mut(157) {
        stream.process(block).unwrap();
    }
    assert_eq!(bits(&input), bits(&contiguous));
    assert!(input[..adapter].iter().all(|sample| *sample == 0.));
    compare_pcm(&input[adapter..], &expected, 1e-6);
}

#[test]
fn native_noise_reduction_keeps_each_stereo_channel_independent() {
    let mut settings = disabled();
    let noise = &mut settings.noise_reduction;
    noise.enabled = true;
    noise.sensitivity = 5.;
    noise.bias = 2.;
    noise.release = 270.;
    noise.max_attenuation = -30.;
    let input = captured_pcm(include_bytes!(
        "fixtures/native-noise-band/falling-white-input.f32le"
    ));
    let mut other: Vec<_> = input.iter().rev().map(|sample| sample * 0.33).collect();
    other[20481..55015].fill(0.);
    let expected_left = run(&settings, input.clone());
    let expected_right = run(&settings, other.clone());
    let mut interleaved: Vec<_> = input
        .iter()
        .zip(&other)
        .flat_map(|(&l, &r)| [l, r])
        .collect();
    let mut stereo = VoiceStream::for_channels(
        &VoiceConfig {
            blue_voice: Some(settings),
            ..Default::default()
        },
        2,
    )
    .unwrap();
    for block in interleaved.chunks_mut(157 * 2) {
        stereo.process_samples(block).unwrap();
    }
    let (frames, remainder) = interleaved.as_chunks::<2>();
    assert!(remainder.is_empty());
    for (index, ([left, right], (expected_left, expected_right))) in frames
        .iter()
        .zip(expected_left.into_iter().zip(expected_right))
        .enumerate()
    {
        assert_eq!(
            left.to_bits(),
            expected_left.to_bits(),
            "left frame {index}"
        );
        assert_eq!(
            right.to_bits(),
            expected_right.to_bits(),
            "right frame {index}"
        );
    }
}

#[test]
fn noise_reduction_tracks_background_level() {
    let mut settings = disabled();
    let noise_settings = &mut settings.noise_reduction;
    noise_settings.enabled = true;
    noise_settings.sensitivity = 5.;
    noise_settings.bias = 2.;
    noise_settings.release = 270.;
    noise_settings.max_attenuation = -30.;

    for (amplitude, minimum, maximum) in [
        (0.003, 0.060, 0.145),
        (0.009, 0.20, 0.39),
        (0.03, 0.59, 0.77),
        (0.09, 0.80, 0.93),
    ] {
        let input = noise(96_000, &mut 42, amplitude);
        let output = run(&settings, input.clone());
        let gain = rms(&output[72_000 + NOISE_STREAM_DELAY..91_200 + NOISE_STREAM_DELAY])
            / rms(&input[72_000..91_200]);
        assert!(
            (minimum..maximum).contains(&gain),
            "background gain {gain} at amplitude {amplitude}"
        );
    }
}

#[test]
fn noise_reduction_matches_the_native_tonal_onset_over_hum() {
    let mut settings = disabled();
    let noise = &mut settings.noise_reduction;
    noise.enabled = true;
    noise.sensitivity = 5.;
    noise.bias = 2.;
    noise.release = 270.;
    noise.max_attenuation = -30.;
    let start = 61_440;
    let mut input = tone(562.5, 0.003, start + 9_600);
    let foreground = tone(1500., 0.03, 9_600);
    for (sample, tone) in input[start..].iter_mut().zip(&foreground) {
        *sample += tone;
    }
    let output = run(&settings, input);
    let delay = NOISE_STREAM_DELAY;
    let first = 960;
    let last = 1_920;
    let gain = amplitude_at(&output[start + first + delay..start + last + delay], 1500.)
        / amplitude_at(&foreground[first..last], 1500.);
    assert!(
        (0.54..0.58).contains(&gain),
        "localized onset gain over hum {gain}"
    );
}

#[test]
fn noise_reduction_releases_more_gradually_on_a_broadband_rise() {
    let mut settings = disabled();
    let noise_settings = &mut settings.noise_reduction;
    noise_settings.enabled = true;
    noise_settings.sensitivity = 5.;
    noise_settings.bias = 2.;
    noise_settings.release = 270.;
    noise_settings.max_attenuation = -30.;
    let mut seed = 68;
    let mut input = noise(96_000, &mut seed, 0.009);
    input.extend(noise(48_000, &mut seed, 0.090));
    let output = run(&settings, input.clone());
    let gain = |start: usize, end: usize| {
        let delay = NOISE_STREAM_DELAY;
        let step = 96_000;
        rms(&output[step + start + delay..step + end + delay])
            / rms(&input[step + start..step + end])
    };
    let early = gain(1_440, 3_840);
    let later = gain(4_800, 12_000);
    assert!(
        (0.52..0.70).contains(&early),
        "early broadband rise gain {early}"
    );
    assert!(
        (0.74..0.92).contains(&later),
        "later broadband rise gain {later}"
    );
}

#[test]
fn noise_reduction_preserves_a_soft_speech_onset_over_fan_noise() {
    let mut settings = disabled();
    let noise_settings = &mut settings.noise_reduction;
    noise_settings.enabled = true;
    noise_settings.sensitivity = 5.;
    noise_settings.bias = 2.;
    noise_settings.release = 270.;
    noise_settings.max_attenuation = -30.;
    let mix = captured_pcm(include_bytes!("fixtures/voice-noise/fan-speech-mix.f32le"));
    let clean = captured_pcm(include_bytes!(
        "fixtures/voice-noise/fan-speech-clean.f32le"
    ));
    let delay = NOISE_STREAM_DELAY;
    let before = 46_080..57_600;
    let start = 61_440;
    let end = start + 3_840;
    let projection = |signal: &[f32]| -> f64 {
        signal
            .iter()
            .zip(&clean[start..end])
            .map(|(&x, &y)| f64::from(x) * f64::from(y))
            .sum()
    };
    for lead in [0, 12_000, 28_800, 48_000, 62_400, 144_000] {
        let mut input = vec![0.; lead];
        input.extend_from_slice(&mix);
        let output = run(&settings, input);
        let offset = lead + delay;
        let background_gain =
            rms(&output[before.start + offset..before.end + offset]) / rms(&mix[before.clone()]);
        assert!(
            (0.32..0.75).contains(&background_gain),
            "steady fan gain {background_gain} after {lead} silent frames"
        );
        let onset_gain =
            projection(&output[start + offset..end + offset]) / projection(&mix[start..end]);
        assert!(
            onset_gain >= 0.55 && onset_gain >= background_gain * 0.95,
            "soft speech gain {onset_gain}, fan gain {background_gain}, after {lead} silent frames"
        );
    }
}

#[test]
fn noise_reduction_learns_stationary_noise_and_preserves_a_new_tone() {
    let mut s = disabled();
    s.noise_reduction.enabled = true;
    s.noise_reduction.sensitivity = 15.;
    s.noise_reduction.bias = 2.;
    s.noise_reduction.max_attenuation = -25.;
    s.noise_reduction.release = 100.;
    let mut seed = 42;
    let mut x = noise(96000, &mut seed, 0.02);
    let tone = tone(1500., 0.15, 48000);
    let mut mixture = noise(48000, &mut seed, 0.02);
    for (v, t) in mixture.iter_mut().zip(&tone) {
        *v += *t;
    }
    x.extend(mixture);
    let y = run(&s, x.clone());
    let noise_gain = rms(&y[72000..95000]) / rms(&x[72000..95000]);
    assert!(
        noise_gain < 0.60,
        "stationary noise not learned/attenuated: {noise_gain}"
    );
    let level = rms(&y[120000..140000]);
    assert!(level > 0.07, "new desired tone was suppressed: rms {level}");
    // This stage must work independently of gate thresholds and broadband level.
    assert!(noise_gain < level / rms(&x[120000..140000]) * 0.8);
}

#[test]
fn noise_estimation_can_start_after_initial_silence() {
    let mut s = disabled();
    s.noise_reduction.enabled = true;
    s.noise_reduction.sensitivity = 15.;
    s.noise_reduction.max_attenuation = -25.;
    let mut x = vec![0.; 48000];
    let mut seed = 21;
    x.extend(noise(96000, &mut seed, 0.02));
    let y = run(&s, x.clone());
    let gain = rms(&y[120_000 + NOISE_STREAM_DELAY..140_000 + NOISE_STREAM_DELAY])
        / rms(&x[120_000..140_000]);
    assert!(
        gain < 0.625,
        "startup silence prevented noise learning: {gain}"
    );
}

#[test]
fn zero_noise_attenuation_matches_the_native_spectral_path() {
    let mut settings = disabled();
    settings.noise_reduction.enabled = true;
    settings.noise_reduction.max_attenuation = 0.;
    let expected = captured_pcm(include_bytes!(
        "fixtures/native-noise-band/falling-white-unity.f32le"
    ));
    let mut input = captured_pcm(include_bytes!(
        "fixtures/native-noise-band/falling-white-input.f32le"
    ));
    input.resize(expected.len(), 0.);
    // The sample-stream adapter delays the native spectral output by a block.
    let adapter = 256;
    input.resize(input.len() + adapter, 0.);
    let output = run(&settings, input);
    assert!(output[..adapter].iter().all(|sample| *sample == 0.));
    compare_pcm(&output[adapter..], &expected, 1e-6);
}

#[test]
fn noise_sensitivity_bias_and_release_are_independent_controls() {
    let mut settings = disabled();
    let noise = &mut settings.noise_reduction;
    noise.enabled = true;
    noise.sensitivity = 0.;
    noise.bias = 2.;
    noise.max_attenuation = -30.;
    noise.release = 270.;
    let input = captured_pcm(include_bytes!("fixtures/voice-noise/harmonic-onset.f32le"));
    let background = 48_000 + NOISE_STREAM_DELAY..57_600 + NOISE_STREAM_DELAY;
    let lower_sensitivity = run(&settings, input.clone());
    settings.noise_reduction.sensitivity = 40.;
    let higher_sensitivity = run(&settings, input.clone());
    assert!(
        rms(&higher_sensitivity[background.clone()])
            < rms(&lower_sensitivity[background.clone()]) * 0.87
    );

    settings.noise_reduction.sensitivity = 5.;
    settings.noise_reduction.bias = 0.;
    let lower_bias = run(&settings, input.clone());
    settings.noise_reduction.bias = 5.;
    let higher_bias = run(&settings, input.clone());
    assert!(rms(&higher_bias[background.clone()]) < rms(&lower_bias[background]) * 0.80);

    // Logilux lets profiles vary gain opening around the measured reference timing.
    settings.noise_reduction.bias = 2.;
    settings.noise_reduction.release = 0.;
    let fast = run(&settings, input.clone());
    settings.noise_reduction.release = 1000.;
    let slow = run(&settings, input);
    let onset = 61_920 + NOISE_STREAM_DELAY..62_880 + NOISE_STREAM_DELAY;
    let fast_gain = amplitude_at(&fast[onset.clone()], 500.);
    let slow_gain = amplitude_at(&slow[onset], 500.);
    assert!(
        fast_gain > slow_gain * 1.08,
        "fast release {fast_gain}, slow release {slow_gain}"
    );
}

#[test]
fn live_noise_sensitivity_bias_and_release_change_the_running_signal() {
    let input = captured_pcm(include_bytes!("fixtures/voice-noise/harmonic-onset.f32le"));
    let mut settings = disabled();
    settings.noise_reduction.enabled = true;
    settings.noise_reduction.max_attenuation = -30.;
    let update_frame = 32768;
    let compare = |base: &BlueVoiceSettings, changed: &BlueVoiceSettings| {
        let config = VoiceConfig {
            blue_voice: Some(base.clone()),
            ..Default::default()
        };
        let mut reference = VoiceStream::new(&config).unwrap();
        let mut live = VoiceStream::new(&config).unwrap();
        let mut baseline = input.clone();
        let mut edited = input.clone();
        reference.process_samples(&mut baseline).unwrap();
        live.process_samples(&mut edited[..update_frame]).unwrap();
        assert!(live.update_live(&VoiceConfig {
            blue_voice: Some(changed.clone()),
            ..config
        }));
        live.process_samples(&mut edited[update_frame..]).unwrap();
        assert!(
            baseline[..update_frame + 256] == edited[..update_frame + 256],
            "a live edit changed the buffered output before the next transform"
        );
        (baseline, edited)
    };
    settings.noise_reduction.sensitivity = 0.;
    settings.noise_reduction.bias = 2.;
    settings.noise_reduction.release = 270.;
    let mut edited = settings.clone();
    edited.noise_reduction.sensitivity = 40.;
    let (baseline, live) = compare(&settings, &edited);
    let background = 48_000 + NOISE_STREAM_DELAY..57_600 + NOISE_STREAM_DELAY;
    assert!(rms(&live[background.clone()]) < rms(&baseline[background.clone()]) * 0.94);
    settings.noise_reduction.sensitivity = 5.;
    settings.noise_reduction.bias = 0.;
    edited = settings.clone();
    edited.noise_reduction.bias = 5.;
    let (baseline, live) = compare(&settings, &edited);
    assert!(rms(&live[background.clone()]) < rms(&baseline[background]) * 0.90);
    settings.noise_reduction.bias = 2.;
    settings.noise_reduction.release = 1000.;
    edited = settings.clone();
    edited.noise_reduction.release = 0.;
    let (baseline, live) = compare(&settings, &edited);
    let onset = 61_920 + NOISE_STREAM_DELAY..62_880 + NOISE_STREAM_DELAY;
    assert!(amplitude_at(&live[onset.clone()], 500.) > amplitude_at(&baseline[onset], 500.) * 1.08);
}

#[test]
fn limiter_boost_is_audible_but_never_exceeds_full_scale() {
    let mut s = disabled();
    s.hard_limiter.enabled = true;
    s.hard_limiter.boost = 10.;
    let mut x = tone(1000., 0.02, 48000);
    x.extend(tone(1000., 0.8, 48000));
    x.push(f32::MAX);
    let y = run(&s, x);
    assert!(rms(&y[24000..47000]) > 0.04, "limiter boost was ignored");
    assert!(
        y.iter().all(|v| v.is_finite() && v.abs() <= 1.),
        "limiter exceeded full scale"
    );
}

#[test]
fn limiter_attack_and_release_shape_gain_after_overload() {
    let mut s = disabled();
    s.hard_limiter.enabled = true;
    s.hard_limiter.boost = 20.;
    s.hard_limiter.attack = 0.;
    s.hard_limiter.release = 10.;
    // Let native boost smoothing settle before measuring the attack envelope.
    // Its subblock lookahead and startup drive differ from the former original
    // zero-lookahead limiter; align observations with the 160 sample transport.
    let mut x = vec![0.001; 48000];
    x.extend(vec![0.8; 100]);
    x.extend(vec![0.01; 4800]);
    let fast = run(&s, x.clone());
    s.hard_limiter.attack = 10.;
    let slow = run(&s, x);
    assert!(
        slow[48260] > fast[48260] * 1.5,
        "limiter attack had no envelope effect after 160 sample delay: fast={}, slow={}",
        fast[48260],
        slow[48260]
    );
    s.hard_limiter.attack = 0.;
    let mut x = vec![0.001; 48000];
    x.extend(vec![0.8; 4800]);
    x.extend(vec![0.01; 4800]);
    let fast = run(&s, x.clone());
    s.hard_limiter.release = 500.;
    let slow = run(&s, x);
    assert!(
        fast[56160] > slow[56160] * 3.,
        "limiter release had no envelope effect after 160 sample delay: fast={}, slow={}",
        fast[56160],
        slow[56160]
    );
}

#[test]
fn limiter_only_chain_matches_the_measured_adapter_across_arbitrary_reads() {
    let mut s = disabled();
    s.hard_limiter.enabled = true;
    s.hard_limiter.attack = 5.;
    s.hard_limiter.release = 250.;
    s.hard_limiter.boost = 0.;
    let mut seed = 89;
    let input = noise(17003, &mut seed, 0.8);
    let mut expected = input.clone();
    let mut adapter = NativeLimiterStream::new(48000., &NativeLimiterConfig::default()).unwrap();
    for read in expected.chunks_mut(97) {
        adapter.process(read).unwrap();
    }
    let mut actual = input;
    let mut stream = BlueVoiceStream::new(48000., &s).unwrap();
    let mut start = 0;
    for count in [1, 31, 33, 255, 1, 511, 3, 4097, 7, 29] {
        let end = (start + count).min(actual.len());
        stream.process(&mut actual[start..end]).unwrap();
        start = end;
    }
    stream.process(&mut actual[start..]).unwrap();
    let different = actual
        .iter()
        .zip(&expected)
        .position(|(a, b)| a.to_bits() != b.to_bits());
    assert!(
        different.is_none(),
        "limiter-only chain diverged from measured adapter at {different:?}"
    );
}

#[test]
fn limiter_only_chain_has_the_adapters_160_sample_impulse_latency() {
    let mut s = disabled();
    s.hard_limiter.enabled = true;
    s.hard_limiter.attack = 5.;
    s.hard_limiter.release = 250.;
    s.hard_limiter.boost = 0.;
    let mut input = vec![0.; 1024];
    input[0] = 0.5;
    let output = run(&s, input);
    let first = output.iter().position(|sample| sample.abs() > 1e-8);
    assert_eq!(
        first,
        Some(160),
        "native 128 sample lookahead plus 32 sample adapter buffering was lost"
    );
}

// The native spectral path emits small leading samples when it removes the
// Nyquist bin. The position of the principal impulse marks its delay.
fn impulse_peak(samples: &[f32]) -> Option<usize> {
    samples
        .iter()
        .enumerate()
        .max_by(|(_, a), (_, b)| a.abs().total_cmp(&b.abs()))
        .map(|(index, _)| index)
}

#[test]
fn noise_and_measured_limiting_add_1184_samples_of_peak_latency() {
    let mut s = disabled();
    s.noise_reduction.enabled = true;
    s.noise_reduction.max_attenuation = 0.;
    s.hard_limiter.enabled = true;
    s.hard_limiter.attack = 5.;
    s.hard_limiter.release = 250.;
    s.hard_limiter.boost = 0.;
    let mut input = vec![0.; 2048];
    input[0] = 0.5;
    let output = run(&s, input);
    assert_eq!(
        impulse_peak(&output),
        Some(NOISE_STREAM_DELAY + 160),
        "spectral delay and limiter delay must add"
    );
}

#[test]
fn all_buffered_cleanup_stages_add_1632_samples_of_peak_latency() {
    let mut s = disabled();
    s.noise_reduction.enabled = true;
    s.noise_reduction.max_attenuation = 0.;
    s.gating_compressor.noise_gate_enabled = true;
    s.gating_compressor.noise_gate_max_attenuation = 0.;
    s.gating_compressor.compressor_enabled = true;
    s.gating_compressor.compressor_ratio = 1.;
    s.gating_compressor.compressor_pre_gain = 0.;
    s.gating_compressor.compressor_post_gain = 0.;
    s.de_esser.enabled = true;
    s.de_esser.max_attenuation = 0.0;
    s.hard_limiter.enabled = true;
    s.hard_limiter.attack = 5.;
    s.hard_limiter.release = 250.;
    s.hard_limiter.boost = 0.;
    let mut input = vec![0.; 2048];
    input[0] = 0.5;
    let output = run(&s, input);
    assert_eq!(
        impulse_peak(&output),
        Some(NOISE_STREAM_DELAY + 288 + 160 + 160),
        "the enabled cleanup delays must add"
    );
}

#[test]
fn limiter_nondefault_controls_map_exactly_to_the_source_based_adapter() {
    let mut seed = 12;
    let input = noise(17003, &mut seed, 0.8);
    for (attack, release, boost) in [
        (0., 10., 20.),
        (10., 10., 20.),
        (0., 500., 20.),
        (5., 250., -20.),
    ] {
        let mut s = disabled();
        s.hard_limiter.enabled = true;
        s.hard_limiter.attack = attack;
        s.hard_limiter.release = release;
        s.hard_limiter.boost = boost;
        let mut expected = input.clone();
        NativeLimiterStream::new(
            48000.,
            &NativeLimiterConfig {
                enabled: true,
                attack_ms: attack,
                release_ms: release,
                boost_db: boost,
            },
        )
        .unwrap()
        .process(&mut expected)
        .unwrap();
        let actual = run(&s, input.clone());
        assert!(
            bits(&actual) == bits(&expected),
            "attack/release/boost were incorrectly mapped: {attack}/{release}/{boost}"
        );
    }
}

#[test]
fn live_band_cleanup_controls_preserve_delayed_pcm() {
    type Edit = (&'static str, fn(&mut BandCompressorSettings));
    let edits: [Edit; 5] = [
        ("threshold", |band| band.threshold = -30.),
        ("width", |band| band.width = 4.),
        ("attenuation", |band| band.max_attenuation = -3.),
        ("attack", |band| band.attack = 40.),
        ("release", |band| band.release = 250.),
    ];
    let update_frame = 24_577;
    for low_enabled in [true, false] {
        let mut settings = disabled();
        let (initial, changed) = if low_enabled {
            (120., 500.)
        } else {
            (4500., 6000.)
        };
        let band = if low_enabled {
            &mut settings.de_popper
        } else {
            &mut settings.de_esser
        };
        *band = BandCompressorSettings {
            enabled: true,
            frequency: initial,
            width: 1.,
            max_attenuation: -20.,
            attack: 1.,
            release: 80.,
            threshold: -20.,
        };
        let config = VoiceConfig {
            blue_voice: Some(settings),
            ..Default::default()
        };
        for channels in [1, 2] {
            let input = (0..49_152)
                .flat_map(|frame| {
                    let (low, high) = match frame % 12_000 {
                        0..2000 => (0.015, 0.015),
                        2000..5000 => (0.35, 0.03),
                        5000..7000 => (0.015, 0.35),
                        7000..10000 => (0.2, 0.2),
                        _ => (0.03, 0.015),
                    };
                    let phase = std::f32::consts::TAU * frame as f32 / 48000.;
                    let signal = low * ((phase * 120.).sin() + 0.4 * (phase * 500.).sin())
                        + high * ((phase * 4500.).sin() + 0.4 * (phase * 6000.).sin())
                        + 0.03 * (phase * 1000.).sin();
                    [signal, signal * 0.45].into_iter().take(channels)
                })
                .collect::<Vec<_>>();
            let mut baseline = input.clone();
            VoiceStream::for_channels(&config, channels)
                .unwrap()
                .process_samples(&mut baseline)
                .unwrap();
            let mut cases = Vec::new();
            for (field, edit) in edits {
                let mut next = config.clone();
                let settings = next.blue_voice.as_mut().unwrap();
                edit(if low_enabled {
                    &mut settings.de_popper
                } else {
                    &mut settings.de_esser
                });
                cases.push((field, next));
            }
            let mut next = config.clone();
            let settings = next.blue_voice.as_mut().unwrap();
            let band = if low_enabled {
                &mut settings.de_popper
            } else {
                &mut settings.de_esser
            };
            band.frequency = changed;
            cases.push(("frequency", next));
            for (field, next) in cases {
                let mut stream = VoiceStream::for_channels(&config, channels).unwrap();
                let mut actual = input.clone();
                let offset = update_frame * channels;
                stream.process_samples(&mut actual[..offset]).unwrap();
                assert!(stream.update_live(&next));
                stream.process_samples(&mut actual[offset..]).unwrap();
                let buffered = offset + 31 * channels;
                assert_eq!(actual[..buffered], baseline[..buffered]);
                assert!(rms(&actual[offset..offset + 128 * channels]) > 0.005);
                let difference = actual[offset..]
                    .iter()
                    .zip(&baseline[offset..])
                    .map(|(a, b)| a - b)
                    .collect::<Vec<_>>();
                assert!(
                    rms(&difference) > 0.0001,
                    "low={low_enabled}, {field}, {channels} channels"
                );
                assert!(
                    actual
                        .iter()
                        .all(|sample| sample.is_finite() && sample.abs() <= 1.)
                );
                let mut chunked = input.clone();
                let mut stream = VoiceStream::for_channels(&config, channels).unwrap();
                for chunk in chunked[..offset].chunks_mut(157 * channels) {
                    stream.process_samples(chunk).unwrap();
                }
                assert!(stream.update_live(&next));
                for chunk in chunked[offset..].chunks_mut(157 * channels) {
                    stream.process_samples(chunk).unwrap();
                }
                assert!(
                    chunked == actual,
                    "read-size-dependent band transition: {field}"
                );
            }
        }
    }
}

#[test]
fn live_gate_and_compressor_controls_preserve_delayed_pcm() {
    use logilux::dsp::bluevoice::GatingCompressorSettings;
    type Edit = (&'static str, fn(&mut GatingCompressorSettings));
    let gate_edits: [Edit; 5] = [
        ("threshold", |s| s.noise_gate_threshold = -45.),
        ("attenuation", |s| s.noise_gate_max_attenuation = -35.),
        ("attack", |s| s.noise_gate_attack = 1.),
        ("release", |s| s.noise_gate_release = 60.),
        ("hold", |s| s.noise_gate_hold_time = 100.),
    ];
    let compressor_edits: [Edit; 6] = [
        ("threshold", |s| s.compressor_threshold = -30.),
        ("ratio", |s| s.compressor_ratio = 8.),
        ("pre gain", |s| s.compressor_pre_gain = 6.),
        ("post gain", |s| s.compressor_post_gain = 6.),
        ("attack", |s| s.compressor_attack = 1.),
        ("release", |s| s.compressor_release = 60.),
    ];
    let update_frame = 24_577;
    for (gate_enabled, edits) in [
        (true, gate_edits.as_slice()),
        (false, compressor_edits.as_slice()),
    ] {
        let mut settings = disabled();
        settings.gating_compressor = GatingCompressorSettings {
            noise_gate_enabled: gate_enabled,
            noise_gate_threshold: -35.,
            noise_gate_max_attenuation: -20.,
            noise_gate_attack: 5.,
            noise_gate_release: 200.,
            noise_gate_hold_time: 50.,
            compressor_enabled: !gate_enabled,
            compressor_threshold: -18.,
            compressor_ratio: 4.,
            compressor_pre_gain: 0.,
            compressor_post_gain: 0.,
            compressor_attack: 5.,
            compressor_release: 130.,
        };
        let config = VoiceConfig {
            blue_voice: Some(settings),
            ..Default::default()
        };
        for channels in [1, 2] {
            let input = (0..49_152)
                .flat_map(|frame| {
                    let amplitude = match frame % 12_000 {
                        0..2000 => 0.003,
                        2000..5000 => 0.08,
                        5000..7000 => 0.012,
                        7000..10000 => 0.5,
                        _ => 0.004,
                    };
                    let left = amplitude * (frame as f32 * 0.13).sin();
                    let right = amplitude * 0.25 * (frame as f32 * 0.098).sin();
                    [left, right].into_iter().take(channels)
                })
                .collect::<Vec<_>>();
            let mut baseline = input.clone();
            VoiceStream::for_channels(&config, channels)
                .unwrap()
                .process_samples(&mut baseline)
                .unwrap();
            for (field, edit) in edits {
                let mut next = config.clone();
                edit(&mut next.blue_voice.as_mut().unwrap().gating_compressor);
                let mut stream = VoiceStream::for_channels(&config, channels).unwrap();
                let mut actual = input.clone();
                let offset = update_frame * channels;
                stream.process_samples(&mut actual[..offset]).unwrap();
                assert!(stream.update_live(&next));
                stream.process_samples(&mut actual[offset..]).unwrap();
                let buffered = offset + 31 * channels;
                assert_eq!(actual[..buffered], baseline[..buffered]);
                assert!(rms(&actual[offset..offset + 128 * channels]) > 0.0001);
                let difference = actual[offset..]
                    .iter()
                    .zip(&baseline[offset..])
                    .map(|(a, b)| a - b)
                    .collect::<Vec<_>>();
                assert!(
                    rms(&difference) > 0.00001,
                    "gate={gate_enabled}, {field}, {channels} channels"
                );
                assert!(
                    actual
                        .iter()
                        .all(|sample| sample.is_finite() && sample.abs() <= 1.)
                );
            }
        }
    }
}

#[test]
fn live_limiter_controls_change_gain_without_discarding_delayed_pcm() {
    let mut settings = disabled();
    settings.hard_limiter.enabled = true;
    settings.hard_limiter.attack = 5.;
    settings.hard_limiter.release = 250.;
    settings.hard_limiter.boost = 6.;
    let config = VoiceConfig {
        blue_voice: Some(settings),
        ..Default::default()
    };
    let update_frame = 24_577; // Leave a partial 32-frame stream block in flight.
    for channels in [1, 2] {
        let input = (0..49_152)
            .flat_map(|frame| {
                let phase = frame % 12_000;
                let amplitude = match phase {
                    0..3000 => 0.12,
                    3000..6500 => 0.95,
                    6500..9000 => 0.35,
                    _ => 0.06,
                };
                let left = amplitude * (frame as f32 * 0.13).sin();
                let right = 0.11 * (frame as f32 * 0.098).sin();
                [left, right].into_iter().take(channels)
            })
            .collect::<Vec<_>>();
        let mut baseline = input.clone();
        VoiceStream::for_channels(&config, channels)
            .unwrap()
            .process_samples(&mut baseline)
            .unwrap();
        for (attack, release, boost) in [(1., 250., 6.), (5., 60., 6.), (5., 250., 12.)] {
            let mut next = config.clone();
            let limiter = &mut next.blue_voice.as_mut().unwrap().hard_limiter;
            limiter.attack = attack;
            limiter.release = release;
            limiter.boost = boost;
            let mut stream = VoiceStream::for_channels(&config, channels).unwrap();
            let mut actual = input.clone();
            let offset = update_frame * channels;
            stream.process_samples(&mut actual[..offset]).unwrap();
            assert!(stream.update_live(&next));
            stream.process_samples(&mut actual[offset..]).unwrap();
            let buffered = offset + 31 * channels;
            assert_eq!(actual[..buffered], baseline[..buffered]);
            assert!(rms(&actual[offset..offset + 128 * channels]) > 0.01);
            let difference = actual[offset..]
                .iter()
                .zip(&baseline[offset..])
                .map(|(a, b)| a - b)
                .collect::<Vec<_>>();
            assert!(
                rms(&difference) > 0.001,
                "{attack}/{release}/{boost} with {channels} channels"
            );
            assert!(
                actual
                    .iter()
                    .all(|sample| sample.is_finite() && sample.abs() <= 1.)
            );
        }
    }
}

#[test]
fn effects_boosts_are_bounded_to_the_native_adapter_input_domain() {
    let mut s = disabled();
    s.multi_band_eq.enabled = true;
    for band in [
        &mut s.multi_band_eq.low_band_filter,
        &mut s.multi_band_eq.mid_band_filter,
        &mut s.multi_band_eq.high_band_filter,
    ] {
        band.gain = 12.;
        band.q = 0.5;
    }
    s.multi_band_eq.low_band_filter.frequency = 500.;
    s.multi_band_eq.mid_band_filter.frequency = 500.;
    s.multi_band_eq.high_band_filter.frequency = 1000.;
    let compressor = &mut s.gating_compressor;
    compressor.compressor_enabled = true;
    compressor.compressor_ratio = 1.;
    compressor.compressor_pre_gain = 12.;
    compressor.compressor_post_gain = 12.;
    s.hard_limiter.enabled = true;
    s.hard_limiter.boost = 20.;
    let output = run(&s, tone(500., 0.9, 48000));
    assert!(
        output
            .iter()
            .all(|sample| sample.is_finite() && sample.abs() <= 1.),
        "boosted effects escaped the adapter input bound"
    );
    assert!(
        rms(&output[24000..]) > 0.1,
        "bounding muted the effect chain instead of limiting it"
    );
}

#[test]
fn every_preset_bounds_extreme_finite_input_before_native_limiting() {
    let input: Vec<_> = (0..20003)
        .map(|i| match i % 5 {
            0 => f32::MAX,
            1 => f32::MIN,
            2 => -0.,
            3 => 0.25,
            _ => -0.125,
        })
        .collect();
    for preset in presets() {
        let output = run(&preset.settings, input.clone());
        assert!(
            output
                .iter()
                .all(|sample| sample.is_finite() && sample.abs() <= 1.),
            "{} generated invalid normalized PCM",
            preset.name
        );
    }
}

#[test]
fn every_preset_processes_chunk_independently_and_rejects_nonfinite_blocks_atomically() {
    assert_eq!(presets().len(), 12);
    let mut seed = 7;
    let x = noise(17003, &mut seed, 0.2);
    for p in presets() {
        let expected = run(&p.settings, x.clone());
        let mut actual = x.clone();
        let mut stream = BlueVoiceStream::new(48000., &p.settings).unwrap();
        let mut pos = 0;
        for count in [1, 17, 255, 1, 512, 97, 163, 4097, 3, 11857] {
            let end = (pos + count).min(actual.len());
            stream.process(&mut actual[pos..end]).unwrap();
            pos = end;
        }
        if pos < actual.len() {
            stream.process(&mut actual[pos..]).unwrap();
        }
        assert_eq!(
            bits(&actual),
            bits(&expected),
            "{} depended on caller chunks",
            p.name
        );
        assert!(actual.iter().all(|v| v.is_finite() && v.abs() <= 1.));
        let mut stream = BlueVoiceStream::new(48000., &p.settings).unwrap();
        let mut bad = vec![0.2, f32::NAN, -0.1];
        let saved = bits(&bad);
        assert!(stream.process(&mut bad).is_err());
        assert_eq!(bits(&bad), saved);
        let mut after = x.clone();
        stream.process(&mut after).unwrap();
        assert_eq!(
            bits(&after),
            bits(&expected),
            "invalid block poisoned {} state",
            p.name
        );
    }
}

#[test]
fn configuration_ranges_are_validated_even_when_stages_are_disabled() {
    let s = disabled();
    for rate in [0., 44100., 48001., f32::NAN] {
        assert!(BlueVoiceStream::new(rate, &s).is_err());
    }
    for (group, field, value) in [
        ("high_pass_filter", "frequency", 401.),
        ("multi_band_eq.low_band_filter", "frequency", 0.),
        ("multi_band_eq.mid_band_filter", "gain", 13.),
        ("multi_band_eq.high_band_filter", "q", 0.),
        ("noise_reduction", "sensitivity", 41.),
        ("noise_reduction", "bias", 6.),
        ("noise_reduction", "release", -1.),
        ("noise_reduction", "max_attenuation", -61.),
        ("gating_compressor", "noise_gate_threshold", -81.),
        ("gating_compressor", "noise_gate_attack", 201.),
        ("gating_compressor", "noise_gate_release", 49.),
        ("gating_compressor", "noise_gate_hold_time", 201.),
        ("gating_compressor", "noise_gate_max_attenuation", -61.),
        ("gating_compressor", "compressor_ratio", 0.),
        ("gating_compressor", "compressor_pre_gain", 13.),
        ("gating_compressor", "compressor_post_gain", -13.),
        ("gating_compressor", "compressor_threshold", -41.),
        ("gating_compressor", "compressor_attack", 201.),
        ("gating_compressor", "compressor_release", 1001.),
        ("de_esser", "frequency", 999.),
        ("de_esser", "width", 0.),
        ("de_esser", "attack", -1.),
        ("de_esser", "release", 19.),
        ("de_esser", "threshold", 1.),
        ("de_esser", "max_attenuation", -61.),
        ("de_popper", "frequency", 59.),
        ("hard_limiter", "boost", 21.),
        ("hard_limiter", "attack", 11.),
        ("hard_limiter", "release", 9.),
    ] {
        let mut json = serde_json::to_value(&s).unwrap();
        let mut node = &mut json;
        for part in group.split('.') {
            node = &mut node[part];
        }
        node[field] = value.into();
        let invalid: BlueVoiceSettings = serde_json::from_value(json).unwrap();
        assert!(
            BlueVoiceStream::new(48000., &invalid).is_err(),
            "accepted {group}.{field}={value}"
        );
    }
    let mut s = s;
    s.de_popper.width = f32::NAN;
    assert!(BlueVoiceStream::new(48000., &s).is_err());
}

#[test]
fn calibrated_noise_reduction_survives_mute_and_return_of_the_same_noise() {
    let mut s = disabled();
    s.noise_reduction.enabled = true;
    s.noise_reduction.sensitivity = 15.;
    s.noise_reduction.max_attenuation = -25.;
    let mut seed = 21;
    let segment = noise(96_000, &mut seed, 0.02);
    let control = segment.repeat(5);
    let gain_at = |wet: &[f32], dry: &[f32], second: usize| {
        let start = second * 48_000;
        let end = start + 24_000;
        rms(&wet[start + NOISE_STREAM_DELAY..end + NOISE_STREAM_DELAY]) / rms(&dry[start..end])
    };
    for high_pass_enabled in [false, true] {
        s.high_pass_filter.enabled = high_pass_enabled;
        s.high_pass_filter.frequency = 20.;
        let control_output = run(&s, control.clone());
        for mute_residue in [0., 1e-9] {
            let mut input = segment.clone();
            input.resize(input.len() + 144_000, mute_residue);
            for _ in 0..4 {
                input.extend(&segment);
            }
            let output = run(&s, input.clone());
            assert!(
                output[3 * 48_000..4 * 48_000]
                    .iter()
                    .all(|&sample| sample.abs() <= 2. * mute_residue)
            );
            for second in [6, 9, 12] {
                let gain = gain_at(&output, &input, second);
                // Compare equal amounts of active noise. The room estimate
                // keeps adapting, so it need not match startup.
                let control_gain = gain_at(&control_output, &control, second - 3);
                assert!(
                    gain < 0.75 && (gain - control_gain).abs() < 0.025,
                    "high pass {high_pass_enabled}, residue {mute_residue}: resumed gain at {second}s was {gain}, uninterrupted gain was {control_gain}"
                );
            }
        }
    }
}
