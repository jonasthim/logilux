# Native microphone noise reduction reference

The standalone noise reduction API in the pinned PRO X 2 ClearVoice2 capture
DLL was tested with generated PCM. Its SHA-256 is
`21ab694f61b1558e092b5669c5564451065e9f3e81994e9c594562979763fc46`.
The native configuration constructor copies 52 bytes and the parameter
getter returns 24. Zero is accepted for the maximum attenuation parameter.
Experiments used 48 kHz, 256-frame blocks, matched input and output channel
counts, a zero metering flag and readback after initialization.

An isolated Wine process ran five configurations in each layout, completing
240 guarded Process calls for one channel and 240 for two. No physical input,
output, audio server or ordinary Wine prefix was present. A +0.25 impulse
passed through the disabled component unchanged with zero reported delay.
With the effect enabled and attenuation capped at zero, the dominant response
was +0.249755859375 at frame 768. Native defaults lowered that peak to
+0.23119792342185974 at the same frame. Both enabled variants reported 768
frames and emitted smaller samples before the peak. Logilux currently uses
a separate 512-frame streaming spectral stage.

## Factory-setting comparison

A second run used generated broadband noise with a 1 kHz tone added from
frame 6,144. The Rust and native runs used the same captured bypass input.
The comparison accounts for the native and Rust latency difference.
For each configuration, levels are measured relative to an enabled run at
zero maximum attenuation using the same parameters. Broadband RMS is measured
over input frames 3,432–5,736. Tone amplitude is projected at 1 kHz over input
frames 8,832–11,232.

| Settings | Native broadband RMS change | Rust broadband RMS change | Native tone amplitude change | Rust tone amplitude change |
|---|---:|---:|---:|---:|
| Broadcaster 1 | −1.29 dB | −10.00 dB | −0.26 dB | −6.06 dB |
| AM | −1.79 dB | −29.98 dB | −0.36 dB | −6.57 dB |

## Longer background measurement

The same two settings were measured with 1.28 seconds of background before
the tone and 1.28 seconds with the tone. The native harness completed 2,400
guarded calls for mono and another 2,400 for stereo, retaining the first
channel. The Rust estimator still reached the attenuation floor during
the 1.0–1.2 second background window. The native attenuation remained
much smaller.

| Settings | Broadband dB at 1.0–1.2 s, native / Rust | Tone dB at 1.5–1.7 s, native / Rust | Tone dB at 2.2–2.4 s, native / Rust |
|---|---:|---:|---:|
| Broadcaster 1 | −1.98 / −10.00 | −0.31 / −2.07 | −0.31 / −0.16 |
| AM | −2.82 / −30.00 | −0.39 / −0.95 | −0.40 / −0.14 |

The Rust estimator cuts more background and takes longer to recover the
tone. Its later tone response loses less amplitude than the native response.
The results distinguish background attenuation from recovery at tone onset.
Isolated sensitivity, bias and release sweeps and speech-like level changes
remain open. Production noise reduction retains its current algorithm.

## Retained provenance

The original analysis harnesses, synthetic PCM, parameter readback and raw
outputs are retained under ignored `.analysis/rea-voice-noise-20261213`.
No vendor binary or decompiled implementation is distributed.

| Artifact | SHA-256 |
|---|---|
| Default-measurement harness C | `d8a8fa7e97c5f94fa1254396286c96d462fe56eca50cf88f2247c0404e33542a` |
| Default mono output | `9088961f333140a92d4a18d852742313049459ca0e833ab7be0f75758d9ca74f` |
| Default stereo output | `4846c5b2062866c087b9af082c2f57d1a020ed4ace29649f5183dd54495decaa` |
| Factory-setting harness C | `95e5e9157670656bd73c6cb992001479f75610f6c31534113db8974be065a1ef` |
| Factory-setting mono output | `0d4ffb4e7ae8f5dfb37dc6b0b2042016d232a1bac1c809a022c9f25330dd46af` |
| Factory-setting stereo output | `dde57e2d86077a9f1044f4e1ef7c4552e2f415639116751ea753903b5bc169f9` |
| Longer measurement harness C | `17847a58ad093fcc8b7cba6799b04e51d2c069ff3b49ec71e2b15332a143d72f` |
| Longer mono output | `3bda2ca2e0411b7e73e9f9664342af677edd0888f6ce11a74e7ef93b89e2f578` |
| Longer stereo output | `0e6586a47e88c7e44f88d45b4564d83e6f833e7dfb157197386a8542f681800d` |

[Verified microphone EQ and gate order](2026-12-13-native-voice-eq.md).
