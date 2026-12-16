# Complete microphone cleanup captures

The PRO X 2 ClearVoice2 reference processed 48 kHz mono input in an isolated
Wine instance. The reference DLL has SHA-256
`21ab694f61b1558e092b5669c5564451065e9f3e81994e9c594562979763fc46`.
The full factory run used 960 guarded 256-frame calls per case. Both native
output channels matched sample for sample in all 13 cases. This directory stores one channel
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
| `low-loud.f32le` | Low Voice - Loud | `27c84858fe79f0bae7ad6ffecaf2a0ac8b2adcada4fb93302e71d5afd01d9f05` |
| `low-soft.f32le` | Low Voice - Soft | `bf7c8aa2a0c375970b22f289bd848cfc1604f6c73caceb4180ba0c32c141be78` |
| `high-soft.f32le` | High Voice - Soft | `027eb28199a5c73b958faaf78918f0606dc2404f4d2083c35557653c83a468b7` |
| `high-loud.f32le` | High Voice - Loud | `d4b6f7893c8b1c2e5fa5186f1277e52608fbaa10dfab0b5e63c513e12e198e02` |
| `fm.f32le` | FM | `1bb3ac25a632bab5d7201f084a486972a6c7811b9284e649533245be7794a441` |
| `crisp-and-warm.f32le` | Crisp and Warm | `2567b544cae454bd0083eadb72a6490ceafa5a59ff9e4f71c8f8259e970914b3` |
| `classic-radio.f32le` | Classic Radio | `1612ec0340b7034fcb4a7e776f877169dba74fc357f78c1b497c2341446b4372` |
| `broadcaster-2.f32le` | Broadcaster 2 | `41341b5c3d3e3a0fb207daa425694391cdd523109afa681ca7a350f5578e51e2` |
| `broadcaster.f32le` | Broadcaster 1 | `e24413b4f6fa96c2f53633708884385857ec231fc5a3ca15332c15c786e18868` |
| `bass-boost.f32le` | Bass Boost | `7b2bc6f008c29f1a84e63d30536cb9e3927057a59ccd2740daa0149f92c35b56` |
| `am.f32le` | AM | `0664c270b3f979f6c0c382243ba25c2785d4b37e24793105b8865245450fa55c` |

The source JSONL has SHA-256
`ac6c522212c9763975ae3bef29cb0fbfa9883de3e3e95c229bd2f0eabf105807`.
Its cases are `dry` followed by `preset-01` through `preset-12` in table order.
To extract each capture, concatenate the first 1,024 decoded bytes of each
`pcm` record in `block` order, after checking `guards_intact` and verifying
that the two 1,024-byte channels are identical and finite.

The active presets use their [recorded settings](../../../assets/bluevoice/pro-x2-presets.json)
with all cleanup stages enabled. The native delay is 1,280 frames. Logilux's
delay is 1,632 frames, so the test aligns the 352 extra frames from its stream
adapters. The test replays the full dry input through the microphone processor
in 157-frame reads and scores all 245,408 aligned samples per preset.

The allowed RMS and peak sample errors are 0.00015 and 0.0022 for Warm and
Vintage and Broadcaster 1, 0.00008 and 0.0022 for AM, and 0.00022 and 0.003
for the other nine. These results cover the generated 48 kHz mono stimulus.
Physical speech, full-chain stereo, other sample rates and live parameter
changes require separate validation.

```sh
cargo test --locked --test bluevoice factory_cleanup_matches_all_guarded_native_preset_captures
```

## AM factory recovery

The focused recovery test takes three 4,096-frame windows from `am.f32le`,
starting at native output frames 24,576, 49,152 and 196,608. It processes
all prior frames and aligns the 352 additional application frames. Each window
allows a peak sample error of 0.0022 and an RMS error below 0.00040.
[Reference and full replay](../../../docs/research/2026-12-13-native-voice-multiband.md#am-factory-noise-recovery).

```sh
cargo test --locked --test bluevoice factory_am_voice_matches_captured_noise_recovery
```
