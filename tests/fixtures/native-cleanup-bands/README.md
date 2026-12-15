# Native cleanup band captures

The comparison uses the PRO X 2 ClearVoice2 capture reference with SHA-256
`21ab694f61b1558e092b5669c5564451065e9f3e81994e9c594562979763fc46`.
A fresh isolated Wine instance processed generated audio at 48 kHz mono in
256-frame calls. The high-pass, noise reduction, gate, broadband compressor,
EQ and limiter were disabled. The reference does not require Logitech
hardware or a recording of anyone’s voice.
[Native measurements](https://github.com/jonasthim/logilux/pull/142).

Each file contains 73,728 little-endian float32 samples. The input combines
a 0.06-peak 1 kHz tone with nine successive 8,192-frame regions: no burst,
a 0.35-peak 120 Hz burst, no burst, a 0.35-peak 6 kHz burst, no burst,
both 0.35-peak bursts, both 0.03-peak tones, and two regions with only the
1 kHz tone. Tone phases use the absolute sample index. The dry result
provides the fixture’s exact input words. The guards stayed intact and
all PCM values were finite.

| File | Configuration | SHA-256 |
| --- | --- | --- |
| `dry.f32le` | Multiband disabled | `e94d49e639e3c8ac12f29e2006e5a223514f7014b47192a1cd55632ddda88e3b` |
| `reference.f32le` | 120 Hz and 4,500 Hz bands with width 1, threshold −20 dB, maximum attenuation −20 dB, attack 1 ms and release 80 ms | `1dbfe8dcfed9804cc5ce288c09b9f2276a33848b47a0f0189125dac09fdda170` |
| `high-attack.f32le` | Reference with a 40 ms high-band attack | `299d1eb5694e2c11d154c32faaa39ba8b52fe4333b7c14ba850f009203951609` |
| `low-release.f32le` | Reference with a 250 ms low-band release | `6790c6a72e921639084c67c0f45c669362fe93fcafb616b0bedc7d838ef2dff1` |

The enabled captures include the native 128-frame delay. The application
adds one causal 32-frame block. The test compares the shared output window
within 0.000015 peak sample amplitude and checks arbitrary read sizes.

```sh
cargo test --locked --test bluevoice multiband_cleanup_matches_guarded_native_mixed_transients_across_reads
```

## Linked stereo capture

The Classic Radio stereo case from the same reference uses different
generated waveforms on the left and right at 48 kHz. Only the de-popper
and de-esser are enabled. The dry replay contains 79,904 interleaved frames.
The expected 8,192-frame segment starts at frame 71,680 of the native output.
The Rust test uses 157-frame reads and accounts for its additional 32 frames
before checking both channels within 0.00002 peak sample amplitude.
[Stereo measurement](../../../docs/research/2026-12-15-linked-stereo-band-cleanup.md).

| File | SHA-256 |
| --- | --- |
| `classic-radio-stereo-dry.f32le` | `1cfe8e5426729515d780b14b87bdc7a6fbbfaa131ff8ab5205932e17b9a30805` |
| `classic-radio-stereo-bands.f32le` | `b3ee7eb7140fee512c496db77d39c6104c84877497b011d067e84472d36a8da7` |

```sh
cargo test --locked --test bluevoice stereo_band_cleanup_matches_the_linked_native_reference
```
