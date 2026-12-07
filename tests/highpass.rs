use ghub_linux::dsp::{HighPass, HighPassConfig};

fn config(enabled: bool, cutoff_hz: f32) -> HighPassConfig {
    HighPassConfig { enabled, cutoff_hz }
}
fn fixture(name: &str) -> Vec<f32> {
    let bytes = std::fs::read(format!("tests/fixtures/highpass/{name}.f32le")).unwrap();
    assert_eq!(bytes.len(), 16_384);
    let planar: Vec<_> = bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|b| f32::from_le_bytes(*b))
        .collect();
    planar
        .as_chunks::<512>()
        .0
        .iter()
        .flat_map(|block| (0..256).flat_map(move |i| [block[i], block[i + 256]]))
        .collect()
}
fn bits(samples: &[f32]) -> Vec<u32> {
    samples.iter().map(|x| x.to_bits()).collect()
}

#[test]
fn enabled_and_disabled_match_every_captured_native_sample_bit() {
    for enabled in [false, true] {
        let mode = if enabled { "enabled" } else { "disabled" };
        for case in ["silence", "impulse", "tone1000"] {
            let mut input = fixture(&format!("input-{case}"));
            let expected = fixture(&format!("stage-highpass-{mode}-output-{case}"));
            HighPass::new(48000., 2, &config(enabled, 60.))
                .unwrap()
                .process(&mut input)
                .unwrap();
            for (i, (actual, wanted)) in bits(&input).iter().zip(bits(&expected)).enumerate() {
                assert_eq!(*actual, wanted, "{mode}/{case} sample {i}");
            }
        }
    }
}
#[test]
fn arbitrary_reads_preserve_native_block_boundaries() {
    let mut input = fixture("input-impulse");
    input.extend(vec![0.; 16_000]);
    let mut whole = input.clone();
    HighPass::new(48000., 2, &config(true, 60.))
        .unwrap()
        .process(&mut whole)
        .unwrap();
    let mut processor = HighPass::new(48000., 2, &config(true, 60.)).unwrap();
    for chunk in input.chunks_mut(74) {
        processor.process(chunk).unwrap();
    }
    assert_eq!(bits(&input), bits(&whole));
    assert!(input[input.len() - 512..].iter().all(|x| x.to_bits() == 0));
}
#[test]
fn tiny_history_is_cleared_at_256_frames_and_never_at_a_read_boundary() {
    let mut hp = HighPass::new(48000., 1, &config(true, 60.)).unwrap();
    hp.process(&mut [1e-14]).unwrap();
    let mut tail = [0.; 255];
    hp.process(&mut tail).unwrap();
    assert!(
        tail.iter().all(|x| *x < 0.),
        "small state lost before native block end"
    );
    let mut next = [0.; 8];
    hp.process(&mut next).unwrap();
    assert_eq!(bits(&next), vec![0; 8]);
}
#[test]
fn channels_have_independent_history_at_both_supported_rates() {
    for rate in [44100., 48000.] {
        for channels in 1..=8 {
            let mut data = vec![0.; channels * 512];
            data[channels - 1] = 0.25;
            HighPass::new(rate, channels, &config(true, 70.))
                .unwrap()
                .process(&mut data)
                .unwrap();
            for frame in data.chunks_exact(channels) {
                assert!(frame[..channels - 1].iter().all(|x| *x == 0.));
            }
            assert_ne!(data[channels - 1], 0.25);
            assert!(data[2 * channels - 1] < 0.);
        }
    }
}
#[test]
fn rejected_blocks_do_not_mutate_samples_or_history() {
    let mut hp = HighPass::new(48000., 2, &config(true, 60.)).unwrap();
    let mut control = HighPass::new(48000., 2, &config(true, 60.)).unwrap();
    for p in [&mut hp, &mut control] {
        p.process(&mut [0.2, -0.3]).unwrap();
    }
    for mut bad in [
        vec![0.4, 0.5, 0.6],
        vec![0.2, 0., f32::NAN, 1.],
        vec![0., f32::INFINITY],
    ] {
        let before = bits(&bad);
        assert!(hp.process(&mut bad).is_err());
        assert_eq!(bits(&bad), before);
    }
    let mut a = vec![0.; 600];
    let mut b = a.clone();
    hp.process(&mut a).unwrap();
    control.process(&mut b).unwrap();
    assert_eq!(bits(&a), bits(&b));
}
#[test]
fn disabled_preserves_signed_zero_and_extreme_finite_values() {
    let mut samples = [-0., 0., f32::MAX, -f32::MAX, 0.2, -0.3];
    let before = bits(&samples);
    let mut hp = HighPass::new(48000., 2, &config(false, 400.)).unwrap();
    hp.process(&mut samples).unwrap();
    assert_eq!(bits(&samples), before);
    assert!(hp.process(&mut [f32::NAN, 0.]).is_err());
}
#[test]
fn enabled_normalizes_extreme_finite_input_before_filtering() {
    let mut huge = vec![f32::MAX; 1024];
    let mut normalized = vec![1.; 1024];
    for data in [&mut huge, &mut normalized] {
        HighPass::new(48000., 1, &config(true, 60.))
            .unwrap()
            .process(data)
            .unwrap();
    }
    assert_eq!(bits(&huge), bits(&normalized));
    assert!(huge.iter().all(|x| x.is_finite()));
}
#[test]
fn cutoff_is_three_db_and_dc_is_removed() {
    for (rate, cutoff) in [(44100., 20.), (48000., 60.), (48000., 400.)] {
        let count = rate as usize * 2;
        let mut sine: Vec<_> = (0..count)
            .map(|i| {
                (std::f64::consts::TAU * f64::from(cutoff) * i as f64 / f64::from(rate)).sin()
                    as f32
                    * 0.25
            })
            .collect();
        let before = sine.clone();
        HighPass::new(rate, 1, &config(true, cutoff))
            .unwrap()
            .process(&mut sine)
            .unwrap();
        let energy = |x: &[f32]| {
            x[count / 2..]
                .iter()
                .map(|v| f64::from(*v).powi(2))
                .sum::<f64>()
        };
        let db = 10. * (energy(&sine) / energy(&before)).log10();
        assert!((db + 3.0103).abs() < 0.01, "{rate}/{cutoff}: {db}");
        let mut dc = vec![0.25; count];
        HighPass::new(rate, 1, &config(true, cutoff))
            .unwrap()
            .process(&mut dc)
            .unwrap();
        assert!(dc[count - 100..].iter().all(|x| x.abs() < 1e-5));
    }
}
#[test]
fn invalid_configuration_is_rejected_even_when_disabled() {
    for rate in [0., 48001., 96000., f32::NAN, f32::INFINITY] {
        assert!(HighPass::new(rate, 1, &config(true, 60.)).is_err());
    }
    for channels in [0, 9] {
        assert!(HighPass::new(48000., channels, &config(true, 60.)).is_err());
    }
    for enabled in [false, true] {
        for cutoff in [19.9, 400.1, f32::NAN, f32::INFINITY] {
            assert!(HighPass::new(48000., 1, &config(enabled, cutoff)).is_err());
        }
    }
}
