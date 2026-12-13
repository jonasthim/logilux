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

Before the onset change, the Rust estimator cut more background and took
longer to recover the tone. Its later tone response lost less amplitude than
the native response. That separates background attenuation from the
recovery at tone onset.

## Isolated control sweeps

Two generated mono signals ran on the same guarded reference at 48 kHz with
256-frame blocks. One used white noise with 1 kHz bursts. The other used
fan-like tones and colored noise with ramped 500, 1,000 and 1,500 Hz bursts.
Each completed 5,280 Process calls across 11 fresh configurations. One
control changed per configuration. Native outputs below are relative to the
effect enabled at zero maximum attenuation.

| Input | Configuration | Stationary RMS change | Voice onset change | Later voice change |
|---|---|---:|---:|---:|
| White noise | Native base | −2.92 dB | −3.54 dB | −1.73 dB |
| White noise | Rust before correction | −29.98 dB | −18.76 dB | −10.00 dB |
| Fan-like noise | Native base | −4.75 dB | −5.68 dB | −2.61 dB |
| Fan-like noise | Rust before correction | −30.00 dB | −19.65 dB | −10.25 dB |

The base used sensitivity 5, bias 2, release 270 ms and maximum attenuation
−30 dB. The native −3, −30 and −60 dB runs produced the same reduction shape
scaled by `1 − 10^(dB/20)`, with a maximum relative residual norm of
2.24e-6. Initial release settings of 0, 270 and 1,000 ms produced identical
native PCM for both generated signals. Sensitivity and bias changes did
affect the native output. This comparison covers settings chosen before
Init, with later updates still open.

## Preserve speech onsets in Logilux

The first onset change uses a release time constant of at most 18 ms when
both instantaneous and averaged spectral power clearly exceed learned
background. The saved
release setting still governs ordinary fluctuations and can request a
faster recovery. The attenuation limit scales the resulting reduction
without altering its timing. The stage still uses its existing 512-frame
delay.

The regression compares captured broadband and harmonic input in
irregular application reads. On the prior implementation, the broadband
burst retained 11.5% of its initial amplitude. Both onsets with that first change
retain more than 55%, and the established background remains at less
than 10% of its input RMS in the same fixture. The shallow and deep
settings follow the proportional reduction within 1e-6 absolute PCM error.
A separate regression checks that release still shapes a moderate rise in
background power. The locked full workspace tests and Clippy passed, along
with headless and optimized noise tests. Two private PipeWire service tests
exercised the original input with WirePlumber and the fallback route without
its policy. Those route checks kept the host audio session untouched. Native
background attenuation, physical speech and full-chain equivalence remain
open.

[Generated fixtures](../../tests/fixtures/voice-noise/README.md).

## Background level and changes

A separate run applied five amplitudes to the same stationary white-noise
sequence. The native harness started three configurations at each amplitude
and checked 9,000 guarded Process calls. Sensitivity was 5, bias was 2 and
release was 270 ms. Each result compares an attenuation limit of −30 dB with
an enabled run at zero attenuation. The table measures the 1.5–1.9 second
window after aligning the native 768-frame and Rust 512-frame delays.

| White-noise peak amplitude | Native RMS change | Rust RMS change after the onset fix |
|---:|---:|---:|
| 0.003 | −21.29 dB | −29.98 dB |
| 0.009 | −11.17 dB | −29.98 dB |
| 0.030 | −3.25 dB | −29.98 dB |
| 0.090 | −1.32 dB | −29.98 dB |
| 0.150 | −0.89 dB | −29.98 dB |

Two more runs changed the same broadband noise between peaks of 0.009 and
0.090 at two-second boundaries. Each completed 3,600 guarded calls. In the
30–80 ms after a level rise, native reduction was 4.39 or 5.72 dB. The Rust
stage reduced the same windows by 0.82 or 0.86 dB. On the first sustained
lower-level window, native attenuation depended on the preceding signal.
For a quiet start it was 11.17 dB, and for quiet following loud noise it was
20.96 dB. The Rust result was about 30 dB in both cases.

The native results depend on both absolute signal level and input history.
The onset-only Rust change still cut steady noise by the same amount at
each level and passed more of the transient after a noise-level rise.


## Generated speech and background levels

Three original sentences synthesized with eSpeak NG 1.50 played over
stationary broadband noise, fan-like noise and generated key clicks. Each
6.4-second input ran through three native configurations and 3,600 guarded
Process calls. The source stayed mono at 48 kHz with the same controls used
in the background-level sweep. The first 80 ms of each sentence was projected
onto its clean source after latency alignment. Background was measured before
speech. These observations cover generated sounds and three spoken onsets.

| Fixture | Native onset | Rust with onset change | Rust with background scaling | Background RMS change, native / new Rust |
|---|---:|---:|---:|---:|
| Desk noise | −5.68 dB | −11.84 dB | −3.41 dB | −3.75 / −4.75 dB |
| Fan noise | −3.50 dB | −28.47 dB | −6.75 dB | −3.83 / −6.85 dB |
| Key clicks | −4.36 dB | −1.84 dB | −1.19 dB | −6.64 / −8.19 dB |

The new Rust change converts the learned spectrum to RMS and scales the
wet depth with a soft knee. This leaves some background in higher-level
mixtures and preserves low-energy speech that stays below the existing
fast-onset threshold. The broadband sweep informed the curve. At the five
measured levels, stationary reduction was within 0.92 dB of native RMS. The full-sentence
signal-to-residual ratio increased on the fan fixture from 6.03 dB to
9.30 dB. That ratio counts signal distortion as part of the residual.

The saved maximum attenuation still scales the wet depth without changing
timing. Release still affects moderate fluctuations. Regression tests cover
four stationary levels, the fan onset, controls, startup silence, a mute and
return to the same noise. Full locked workspace, Clippy, headless and
optimized DSP checks passed. Private PipeWire tests also passed on both
microphone routes. Background step transitions and native per-band
attenuation still differ. The measurements do not establish matched behavior
across presets, physical speech or the complete vendor chain.


## Sudden increases in broadband noise

When most frequencies rise together, the development build uses a release
time constant of at most 100 ms for upward gain recovery. The existing per-band onset checks still
apply and a shorter saved Release value takes precedence. The two measured
white-noise level increases yielded the following reduction at 30–80 ms.

| Rise | Native | Rust with level scaling | Rust with broadband recovery |
|---|---:|---:|---:|
| First increase | −4.39 dB | −0.58 dB | −4.71 dB |
| Return to the louder level | −5.72 dB | −0.60 dB | −4.63 dB |

The broadband test counts only bins at or above 1% of the frame’s peak
power. This keeps small FFT sidelobes from moving a narrow tone onto the
slower path. A separate regression covers a 1.5 kHz onset over 562.5 Hz
hum. The early onset retained about 39% of its amplitude before this
correction and now retains at least 66%. The broadband regression still
checks initial suppression and later recovery on a separate noise sequence. Sustained changes in room noise,
falling level transitions and physical speech remain open.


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
| Control sweep harness C | `0627dded849d15d26695494e463adfd94dceae91ca2944afa7041b5e4644affa` |
| White-noise sweep stream | `34c1239c167a9813edcec3f08af148a26a6c4eee59c95af994f8da7f786b91ad` |
| Fan-like noise sweep stream | `5433d559ffd9d79ac2bae7354cf4fb474761fde03e3dd1e1ade865065b9c742c` |
| White-noise onset fixture | `86a4d86cd837ba33a67062d34e516f8aa97dfb09bb5159fdb2e7a684cb40137d` |
| Harmonic onset fixture | `e2e1655da1baee2fcf1d07f21a1817bb33e69d070d08860e65ed52a0b9593444` |
| Background steps harness C | `10738e100e7f90e4efa46c9e362fe7f33b94fccf0213311150e56e270a8a5038` |
| Stationary levels harness C | `a9b960be706e244c04bfc44333efa4a81253df3efd214c5c72b765c9a2431cda` |
| Speech fixture harness C | `3a6127af65b5bcfaeac5a56193ae3acfca535706ac2b8ab1c5c207166b3dd7cb` |
| Fan speech clean fixture | `2edede60f7ac48ca738456682d9357fd9caba50a66b0d3ed38fa6aaaeb516567` |
| Fan speech mixed fixture | `df7cbedbbe15c849ea4803ffcd44344c99c373fbfd3d437ca3b250f08784e0e9` |

[Verified microphone EQ and gate order](2026-12-13-native-voice-eq.md).
