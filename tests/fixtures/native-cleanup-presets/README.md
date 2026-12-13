# Complete microphone cleanup captures

The PRO X 2 ClearVoice2 reference processed 48 kHz mono input in an isolated
Wine instance. The reference DLL has SHA-256
`21ab694f61b1558e092b5669c5564451065e9f3e81994e9c594562979763fc46`.
The run used 960 guarded 256-frame calls per case. Both native output channels
matched sample for sample in all three cases. This directory stores one channel
as 245,760 little-endian float32 samples per file.

The input uses ten consecutive 24,576-frame regions. Each region sums 120 Hz,
1 kHz and 6 kHz sinusoids at the amplitudes below. The phases use the absolute
sample index. White noise uses a 32-bit unsigned generator seeded with 712345.
Advance it by `state = 1664525 * state + 1013904223` with wrapping arithmetic for
each frame, then scale the upper 24 bits by `2^-23` and subtract 1. The noise
amplitude is 0.003 in the first five regions and 0.018 in the last five.

| Tone | Peak amplitudes by region |
| --- | --- |
| 120 Hz | 0, .015, .24, .002, .07, 0, .25, .001, .06, .004 |
| 1 kHz | 0, .06, .14, .01, .07, .003, .1, .08, .002, .001 |
| 6 kHz | 0, 0, .07, .004, .21, 0, .16, .04, .03, .002 |

| File | Configuration | SHA-256 |
| --- | --- | --- |
| `dry.f32le` | All stages disabled | `89346754a9764793f622fd8356c42845f36e2d69de012dce039646b68a7cc3c4` |
| `warm.f32le` | Warm and Vintage | `7ad3f8e534247383ed1f6818c23a008e8c947becbc3b2c9f349d6a56d567a00a` |
| `broadcaster.f32le` | Broadcaster 1 | `e24413b4f6fa96c2f53633708884385857ec231fc5a3ca15332c15c786e18868` |

The active presets use their [recorded settings](../../../assets/bluevoice/pro-x2-presets.json)
with all cleanup stages enabled. Both native captures start 1,280 samples
late. Logilux starts 1,632 samples late, so the test aligns the 352 extra
samples from its stream adapters. Warm and Vintage measured 0.000102 RMS
error and Broadcaster 1 measured 0.000088 RMS error. Both peaked below
0.00162 absolute sample error. The regression allows an RMS error below
0.00015 and a peak error at most 0.0022 on the shared window.

These comparisons cover two generated preset cases at 48 kHz mono. Speech,
other presets, sample rates and live parameter changes still require separate
validation.

```sh
cargo test --locked --test bluevoice complete_cleanup_matches_two_guarded_native_preset_captures
```

## AM factory recovery

`am-windows.f32le` contains three 4,096-frame windows from the guarded AM
capture, starting at native output frames 24,576, 49,152 and 196,608.
Its SHA-256 is `dd43c15eac48b43c1c1e252013ca908f61aa28080c8e46e0900da6ff63c0be8f`.
The original capture uses the same `dry.f32le` input and emits identical
left and right channel words for AM. Each window retains the original
output position and the test accounts for the Rust stream's 352 additional
frames. The test allows a peak sample error of 0.0022 and a window RMS
error below 0.00040. [Reference and full replay](../../../docs/research/2026-12-13-native-voice-multiband.md#am-factory-noise-recovery).

```sh
cargo test --locked --test bluevoice factory_am_voice_matches_captured_noise_recovery
```
