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

The `fan-speech-clean.f32le` and `fan-speech-mix.f32le` fixtures each contain
68,000 mono float32 little-endian frames at 48 kHz. The clean track contains
the start of an original sentence spoken by eSpeak NG 1.50 with voice
`en-gb+f2`. The mix adds seeded filtered noise and 132 Hz and 264 Hz tones.
The sentence starts at frame 61,440. The test measures background attenuation
before that frame and projects the first 80 ms of output onto the clean voice.
The same test prepends 0.25, 0.6, 1, 1.3 and 3 seconds of digital silence
to exercise the startup calibration before the fan and speech.
[Speech fixture measurements](../../../docs/research/2026-12-13-native-voice-noise.md#generated-speech-and-background-levels).
