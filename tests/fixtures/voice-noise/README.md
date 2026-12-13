# Synthetic microphone noise and onset fixtures

Both files contain 67,200 mono float32 little-endian frames at 48 kHz. They
are the first part of generated signals returned by the disabled native
reference component. No microphone, user audio or vendor executable is
included.

- `white-onset.f32le` contains stationary white noise and a 1 kHz onset at
  frame 61,440.
- `harmonic-onset.f32le` contains low-pass noise and fan-like tones, followed
  by a three-harmonic burst at frame 61,440. The burst starts with a 6 ms ramp.

The Rust tests align the 512-frame streaming delay. They check established
background attenuation, recovery over the first 10–30 ms of the burst and
proportional scaling when the attenuation limit changes.
[Reference method and provenance](../../../docs/research/2026-12-13-native-voice-noise.md#isolated-control-sweeps).
