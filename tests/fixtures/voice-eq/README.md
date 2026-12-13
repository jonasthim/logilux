# Synthetic native microphone EQ fixtures

All samples are mono float32 little-endian at 48 kHz. The fixtures retain the
first channel of guarded native Windows captures from a pinned vendor DLL
running offline. The DLL and decompiled implementation are outside the
repository.

| File | Frames | Capture |
|---|---:|---|
| `broadcaster-impulse.f32le` | 4,096 | Standalone EQ with the three exposed Broadcaster 1 bands and an impulse of +0.25 at frame 0 |
| `mid_only-impulse.f32le` | 4,096 | Standalone EQ with only the 400 Hz band, +10 dB, Q 2, using the same impulse |
| `dry-gate-order.f32le` | 12,288 | ClearVoice2 with cleanup and EQ bypassed, using a 400 Hz tone with peak amplitudes 0.020, 0.090 and 0.015 for 4,096 frames each |
| `both-gate-order.f32le` | 12,288 | The same signal through the native gate and +10 dB EQ band |

The combined case uses a −30 dB gate threshold, a −15 dB attenuation floor,
0 ms attack, 50 ms release and 0 ms hold. The compressor is bypassed.
The standalone EQ impulses use 1e-6 absolute sample tolerance. For the chain,
the test accounts for the native wrapper's 128 frames and the Rust gate
adapter's 32 frames before comparing at 2e-5 tolerance. The gate's measured
128-frame delay stays in both signals. See the [experiment, hashes and limits](../../../docs/research/2026-12-13-native-voice-eq.md).
