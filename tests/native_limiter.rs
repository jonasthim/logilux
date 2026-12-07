use logilux::dsp::native_limiter::{NativeLimiter, NativeLimiterConfig, NativeLimiterStream};

fn floats(bytes: &[u8]) -> Vec<f32> {
    bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|b| f32::from_le_bytes(*b))
        .collect()
}
fn fixture(case: &str, mode: &str) -> Vec<f32> {
    let path = format!(
        "{}/tests/fixtures/limiter/{case}-{mode}.f32le",
        env!("CARGO_MANIFEST_DIR")
    );
    floats(&std::fs::read(path).unwrap())
}
fn same_bits(actual: &[f32], expected: &[f32]) {
    assert_eq!(actual.len(), expected.len());
    let differences: Vec<_> = actual
        .iter()
        .zip(expected)
        .enumerate()
        .filter(|(_, (a, b))| a.to_bits() != b.to_bits())
        .take(8)
        .map(|(i, (a, b))| (i, a.to_bits(), b.to_bits()))
        .collect();
    assert!(
        differences.is_empty(),
        "float32 word mismatches (first8): {differences:?}"
    );
}

// Catches a bypass/no-op, wrong detector, per-channel gain, clamp, delay, or
// float32 operation order using independently captured native output bytes.
#[test]
fn fresh_defaults_match_all_independent_native_capture_words() {
    for enabled in [false, true] {
        let config = NativeLimiterConfig {
            enabled,
            ..Default::default()
        };
        for case in ["control_impulse", "linked_step", "overload_tone"] {
            let mut input = fixture(case, "input");
            let expected = fixture(case, if enabled { "enabled" } else { "disabled" });
            let mut limiter = NativeLimiter::new(48000., 2, &config).unwrap();
            for block in input.as_chunks_mut::<512>().0 {
                limiter.process_blocks(block).unwrap();
            }
            same_bits(&input, &expected);
        }
    }
}

// Catches resetting 32-frame detector/ring state at caller read boundaries.
#[test]
fn full_subblock_partition_does_not_change_native_capture() {
    let mut input = fixture("overload_tone", "input");
    let expected = fixture("overload_tone", "enabled");
    let mut limiter = NativeLimiter::new(48000., 2, &Default::default()).unwrap();
    let mut start = 0;
    for frames in [32, 96, 224, 160, 512, 32, 992] {
        let end = start + frames * 2;
        limiter.process_blocks(&mut input[start..end]).unwrap();
        start = end;
    }
    assert_eq!(start, input.len());
    same_bits(&input, &expected);
}

// Catches broadening unproven format support, non-finite coefficients, and
// forgetting to validate disabled configurations.
#[test]
fn unsupported_formats_and_invalid_configuration_are_rejected() {
    let default = NativeLimiterConfig::default();
    for rate in [0., 44100., 96000., f32::NAN, f32::INFINITY] {
        assert!(NativeLimiter::new(rate, 2, &default).is_err());
    }
    for channels in [0, 3, 8, usize::MAX] {
        assert!(NativeLimiter::new(48000., channels, &default).is_err());
    }
    for enabled in [true, false] {
        for config in [
            NativeLimiterConfig {
                enabled,
                attack_ms: -0.01,
                ..Default::default()
            },
            NativeLimiterConfig {
                enabled,
                attack_ms: 10.01,
                ..Default::default()
            },
            NativeLimiterConfig {
                enabled,
                attack_ms: f32::NAN,
                ..Default::default()
            },
            NativeLimiterConfig {
                enabled,
                release_ms: 9.99,
                ..Default::default()
            },
            NativeLimiterConfig {
                enabled,
                release_ms: 500.01,
                ..Default::default()
            },
            NativeLimiterConfig {
                enabled,
                release_ms: f32::INFINITY,
                ..Default::default()
            },
            NativeLimiterConfig {
                enabled,
                boost_db: -20.01,
                ..Default::default()
            },
            NativeLimiterConfig {
                enabled,
                boost_db: 20.01,
                ..Default::default()
            },
            NativeLimiterConfig {
                enabled,
                boost_db: f32::NAN,
                ..Default::default()
            },
        ] {
            assert!(NativeLimiter::new(48000., 2, &config).is_err());
        }
    }
}

// Catches validating after partial mutation of output, envelope, or ring state.
#[test]
fn malformed_reads_leave_all_pcm_bits_and_history_unchanged() {
    for invalid in [
        vec![0.25; 63],
        vec![0.25; 65],
        {
            let mut v = vec![2.; 128];
            v[127] = f32::NAN;
            v
        },
        {
            let mut v = vec![2.; 128];
            v[127] = 17.;
            v
        },
        {
            let mut v = vec![2.; 128];
            v[127] = f32::INFINITY;
            v
        },
    ] {
        let mut limiter = NativeLimiter::new(48000., 2, &Default::default()).unwrap();
        let mut control = NativeLimiter::new(48000., 2, &Default::default()).unwrap();
        let prefix = fixture("linked_step", "input")[..512].to_vec();
        limiter.process_blocks(&mut prefix.clone()).unwrap();
        control.process_blocks(&mut prefix.clone()).unwrap();
        let mut invalid = invalid;
        let saved = invalid.clone();
        assert!(limiter.process_blocks(&mut invalid).is_err());
        same_bits(&invalid, &saved);
        let mut actual = fixture("linked_step", "input")[512..1024].to_vec();
        let mut expected = actual.clone();
        limiter.process_blocks(&mut actual).unwrap();
        control.process_blocks(&mut expected).unwrap();
        same_bits(&actual, &expected);
    }
}

// Catches a hidden clamp/delay in bypass, including negative zero and large
// finite dry input. Non-finite reads are rejected even in bypass.
#[test]
fn bypass_preserves_all_finite_bits_without_latency() {
    let config = NativeLimiterConfig {
        enabled: false,
        ..Default::default()
    };
    let mut limiter = NativeLimiter::new(48000., 1, &config).unwrap();
    let mut input: Vec<f32> = [0., -0., f32::MAX, -f32::MAX]
        .into_iter()
        .cycle()
        .take(64)
        .collect();
    let saved = input.clone();
    limiter.process_blocks(&mut input).unwrap();
    same_bits(&input, &saved);
    assert_eq!(limiter.latency_frames(), 0);
    assert!(limiter.process_blocks(&mut [f32::NAN; 32]).is_err());
    let mut stream = NativeLimiterStream::new(48000., &config).unwrap();
    stream.process(&mut input[..3]).unwrap();
    same_bits(&input, &saved);
    assert_eq!(stream.latency_frames(), 0);
}

// Catches limiting legal ±2 overload input at the API boundary, failing to
// clamp the final output, or producing non-finite output at supported extremes.
#[test]
fn source_backed_parameter_endpoints_remain_finite_and_unit_bounded() {
    for (attack_ms, release_ms, boost_db) in [(0., 10., 20.), (10., 500., -20.)] {
        let config = NativeLimiterConfig {
            enabled: true,
            attack_ms,
            release_ms,
            boost_db,
        };
        let mut limiter = NativeLimiter::new(48000., 2, &config).unwrap();
        let mut input: Vec<f32> = [16., -16., 0.125, -0.125]
            .into_iter()
            .cycle()
            .take(4096)
            .collect();
        limiter.process_blocks(&mut input).unwrap();
        assert!(input.iter().all(|x| x.is_finite() && x.abs() <= 1.));
    }
}

// Mono removes only the quiet probe; every input subblock has the same maximum
// as captured stereo. Catches channel-count arithmetic and shared state mistakes.
#[test]
fn mono_core_matches_captured_dominant_channel() {
    let mut input: Vec<f32> = fixture("overload_tone", "input")
        .as_chunks::<2>()
        .0
        .iter()
        .map(|f| f[0])
        .collect();
    let expected: Vec<f32> = fixture("overload_tone", "enabled")
        .as_chunks::<2>()
        .0
        .iter()
        .map(|f| f[0])
        .collect();
    let mut limiter = NativeLimiter::new(48000., 1, &Default::default()).unwrap();
    limiter.process_blocks(&mut input).unwrap();
    same_bits(&input, &expected);
    assert_eq!(limiter.latency_frames(), 128);
}

// Catches pretending that noncausal subblock detection can process arbitrary
// reads without transport latency, or altering history at split boundaries.
#[test]
fn mono_adapter_adds_exactly_32_frames_to_captured_native_output() {
    let mut input: Vec<f32> = fixture("linked_step", "input")
        .as_chunks::<2>()
        .0
        .iter()
        .map(|f| f[0])
        .collect();
    let native: Vec<f32> = fixture("linked_step", "enabled")
        .as_chunks::<2>()
        .0
        .iter()
        .map(|f| f[0])
        .collect();
    let mut expected = vec![0.; 32];
    expected.extend_from_slice(&native[..native.len() - 32]);
    let mut adapter = NativeLimiterStream::new(48000., &Default::default()).unwrap();
    let mut start = 0;
    for count in [1, 31, 8, 79, 256, 3, 121, 512, 1037] {
        let end = start + count;
        adapter.process(&mut input[start..end]).unwrap();
        start = end;
    }
    assert_eq!(start, input.len());
    same_bits(&input, &expected);
    assert_eq!(adapter.latency_frames(), 160);
    assert_eq!(adapter.buffering_latency_frames(), 32);
}

// Catches an adapter that rejects late invalid values after consuming earlier
// samples and changing its partial subblock or output queue.
#[test]
fn mono_adapter_rejects_complete_read_before_changing_buffer_phase() {
    let mut adapter = NativeLimiterStream::new(48000., &Default::default()).unwrap();
    let mut control = NativeLimiterStream::new(48000., &Default::default()).unwrap();
    adapter.process(&mut [0.25; 17]).unwrap();
    control.process(&mut [0.25; 17]).unwrap();
    let mut bad = [2.; 45];
    bad[44] = f32::NAN;
    let saved = bad;
    assert!(adapter.process(&mut bad).is_err());
    same_bits(&bad, &saved);
    let mut actual = [0.25; 383];
    let mut expected = actual;
    adapter.process(&mut actual).unwrap();
    control.process(&mut expected).unwrap();
    same_bits(&actual, &expected);
}
