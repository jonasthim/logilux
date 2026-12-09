use logilux::playback::processor::StereoEqStream;
const RATE: f32 = 48_000.;
fn pcm(samples: &[f32]) -> Vec<u8> {
    samples.iter().flat_map(|x| x.to_le_bytes()).collect()
}
fn floats(bytes: &[u8]) -> Vec<f32> {
    bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|b| f32::from_le_bytes(*b))
        .collect()
}
fn tone(frames: usize) -> Vec<u8> {
    pcm(&(0..frames)
        .flat_map(|i| {
            [500., 2000.].map(|f| 0.1 * (std::f32::consts::TAU * f * i as f32 / RATE).sin())
        })
        .collect::<Vec<_>>())
}
fn feed(stream: &mut StereoEqStream, bytes: &[u8], chunk: usize) -> Vec<u8> {
    bytes
        .chunks(chunk)
        .flat_map(|part| stream.process_pcm(part).unwrap())
        .collect()
}
fn rms(samples: &[f32], channel: usize) -> f32 {
    let x: Vec<_> = samples
        .as_chunks::<2>()
        .0
        .iter()
        .skip(1500)
        .map(|f| f[channel])
        .collect();
    (x.iter().map(|x| x * x).sum::<f32>() / x.len() as f32).sqrt()
}
#[test]
fn flat_preserves_finite_bits_headroom_signed_zero_and_partial_frames() {
    let input = pcm(&[0., -0., 0.5, -0.5, 2., -3., f32::MAX, -f32::MAX]);
    for chunk in 1..=17 {
        let mut processor = StereoEqStream::new([0.; 10]).unwrap();
        assert_eq!(feed(&mut processor, &input, chunk), input, "chunk={chunk}");
        assert!(processor.process_pcm(&[]).unwrap().is_empty());
    }
}
#[test]
fn stereo_equalizer_changes_the_selected_frequency_without_channel_leakage() {
    let mut gains = [0.; 10];
    gains[4] = 6.;
    let mut processor = StereoEqStream::new(gains).unwrap();
    let input = tone(4800);
    let output = floats(&feed(&mut processor, &input, 4093));
    let input = floats(&input);
    let left = rms(&output, 0) / rms(&input, 0);
    let right = rms(&output, 1) / rms(&input, 1);
    assert!((1.9..2.1).contains(&left), "500Hz gain={left}");
    assert!((1.0..1.15).contains(&right), "2kHz gain={right}");
    let only_left = pcm(&(0..4800)
        .flat_map(|i| {
            [
                0.1 * (std::f32::consts::TAU * 500. * i as f32 / RATE).sin(),
                0.,
            ]
        })
        .collect::<Vec<_>>());
    let mut isolated = StereoEqStream::new(gains).unwrap();
    assert!(
        floats(&feed(&mut isolated, &only_left, 71))
            .as_chunks::<2>()
            .0
            .iter()
            .all(|f| f[1] == 0.)
    );
}
#[test]
fn arbitrary_byte_partitions_keep_filter_history_and_output_identical() {
    let mut gains = [0.; 10];
    gains[2] = -4.;
    gains[4] = 6.;
    gains[7] = -3.;
    let bytes = tone(4800);
    let expected = feed(
        &mut StereoEqStream::new(gains).unwrap(),
        &bytes,
        bytes.len(),
    );
    for chunk in [1, 3, 7, 8, 11, 127, 4093] {
        assert_eq!(
            feed(&mut StereoEqStream::new(gains).unwrap(), &bytes, chunk),
            expected,
            "chunk={chunk}"
        );
    }
}
#[test]
fn invalid_input_and_gain_updates_do_not_advance_history_or_consume_a_partial_frame() {
    let mut gains = [0.; 10];
    gains[4] = 6.;
    let mut actual = StereoEqStream::new(gains).unwrap();
    let mut control = StereoEqStream::new(gains).unwrap();
    let bytes = tone(4800);
    assert_eq!(
        actual.process_pcm(&bytes[..1003]).unwrap(),
        control.process_pcm(&bytes[..1003]).unwrap()
    );
    for invalid in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        // Complete the carried frame, then append an invalid float without a
        // right-channel pair. Validate it before processing any earlier frame.
        let mut block = bytes[1003..1008].to_vec();
        block.extend_from_slice(&invalid.to_le_bytes());
        assert!(actual.process_pcm(&block).is_err());
        let mut bad = gains;
        bad[3] = invalid;
        assert!(actual.update(bad).is_err());
    }
    let mut bad = gains;
    bad[9] = 12.01;
    assert!(actual.update(bad).is_err());
    assert!(actual.process_pcm(&vec![0; 65537]).is_err());
    assert_eq!(
        actual.process_pcm(&bytes[1003..]).unwrap(),
        control.process_pcm(&bytes[1003..]).unwrap()
    );
}
#[test]
fn gain_updates_fade_smoothly_and_coalesce_to_the_latest_valid_request() {
    let bytes = pcm(&vec![0.1; 9600]);
    let mut processor = StereoEqStream::new([0.; 10]).unwrap();
    processor.process_pcm(&bytes[..8000]).unwrap();
    let mut first = [0.; 10];
    first[0] = 6.;
    processor.update(first).unwrap();
    let first_output = floats(&processor.process_pcm(&bytes[..8000]).unwrap());
    assert!(
        (first_output[0] - 0.1).abs() < 0.002,
        "abrupt initial gain step"
    );
    assert!(first_output.windows(2).all(|x| (x[1] - x[0]).abs() < 0.005));
    let mut second = [0.; 10];
    second[4] = 6.;
    processor.update(second).unwrap();
    let mut discarded = [0.; 10];
    discarded[4] = 12.;
    processor.update(discarded).unwrap();
    let mut latest = [0.; 10];
    latest[4] = -6.;
    processor.update(latest).unwrap();
    let input = tone(7200);
    let output = floats(&feed(&mut processor, &input, 4093));
    let input = floats(&input);
    let ratio = rms(&output[4000..], 0) / rms(&input[4000..], 0);
    assert!(
        (0.45..0.55).contains(&ratio),
        "latest gain was not installed: {ratio}"
    );
}
#[test]
fn processed_extreme_finite_input_stays_bounded_and_invalid_constructor_is_rejected() {
    let mut gains = [12.; 10];
    let mut processor = StereoEqStream::new(gains).unwrap();
    let output = floats(
        &processor
            .process_pcm(&pcm(&[f32::MAX, -f32::MAX, 1., -1.]))
            .unwrap(),
    );
    assert!(output.iter().all(|x| x.is_finite() && x.abs() <= 1.));
    gains[2] = f32::NAN;
    assert!(StereoEqStream::new(gains).is_err());
    gains[2] = -12.01;
    assert!(StereoEqStream::new(gains).is_err());
}

#[test]
fn a_rejected_update_during_a_fade_keeps_the_latest_pending_config_and_partitioning() {
    let mut actual = StereoEqStream::new([0.; 10]).unwrap();
    let mut control = StereoEqStream::new([0.; 10]).unwrap();
    let mut first = [0.; 10];
    first[4] = 6.;
    let mut last = [0.; 10];
    last[4] = -6.;
    for processor in [&mut actual, &mut control] {
        processor.update(first).unwrap();
        processor.update(last).unwrap();
    }
    let mut invalid = [0.; 10];
    invalid[4] = f32::NAN;
    assert!(actual.update(invalid).is_err());
    let input = tone(4800);
    assert_eq!(
        feed(&mut actual, &input, 7),
        feed(&mut control, &input, input.len())
    );
    let mut flat = StereoEqStream::new([0.; 10]).unwrap();
    let largest = vec![0; 65536];
    assert_eq!(flat.process_pcm(&largest).unwrap(), largest);
}
