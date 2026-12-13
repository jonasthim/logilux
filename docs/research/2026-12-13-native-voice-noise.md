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

The Rust estimator reaches the configured attenuation floor early in these
generated cases and reduces the later tone substantially more than the native
reference. This baseline does not justify a constant scaling factor or a
different production delay. Longer background periods, speech-like level
changes, and isolated sensitivity, bias and release sweeps are needed to
identify where the two responses diverge.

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

[Verified microphone EQ and gate order](2026-12-13-native-voice-eq.md).
