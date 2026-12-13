# Native de-popper and de-esser isolation

The PRO X 2 ClearVoice2 capture reference uses the pinned DLL from the
[EQ comparison](2026-12-13-native-voice-eq.md). Its default parameter
initializer places the 60-byte multiband block at byte `0xa4`. Static
inspection located three adjacent flags at `0xdc`, `0xdd` and `0xde`.
The isolated response identifies these as the stage, low-band and high-band
switches.

The input comprised 48 kHz mono tones at 120 Hz, 1 kHz and 6 kHz. Each tone
ran for 8,192 frames at each peak level of 0.005, 0.05 and 0.35. A new
instance was initialized for each of five flag combinations. High-pass,
noise reduction, gate, compressor, EQ and limiting were disabled. The
private Wine session had no audio server or physical device access. All
1,440 calls processed 256 frames, returned finite output and preserved the
memory guards.

| Native configuration | Reported delay | 120 Hz gain | 1 kHz gain | 6 kHz gain |
| --- | ---: | ---: | ---: | ---: |
| Stage off | 0 frames | 0.00 dB | 0.00 dB | 0.00 dB |
| Stage on, both bands off | 128 frames | 0.00 dB | 0.00 dB | 0.00 dB |
| Low band only | 128 frames | −8.16 dB | 0.00 dB | 0.00 dB |
| High band only | 128 frames | 0.00 dB | 0.00 dB | −4.22 dB |
| Both bands on | 128 frames | −8.16 dB | 0.00 dB | −4.22 dB |

Gains use a 4,096-frame RMS window near the end of each 0.35-peak segment
after aligning by the reported delay. The 1 kHz residual reached −0.087 dB
during the quiet segment following the strongest 120 Hz tone. With both
bands off, all 73,600 overlapping samples equal the dry output exactly
after the 128-frame delay.

## Threshold and attenuation limits

Disassembly shows separate thresholds at offsets `0x00` and `0x04` inside
the multiband block. The low and high attenuation limits are at `0x10` and
`0x1c`. A second 1,728-call sweep changed one of those fields per case.
The reference thresholds were −20 dB and the reference attenuation limits
were −20 dB. The table shows the corresponding band at 0.35 peak.

| Parameter change | 120 Hz gain | 6 kHz gain |
| --- | ---: | ---: |
| Reference | −8.16 dB | −4.22 dB |
| Low threshold to −30 dB | −15.65 dB | −4.22 dB |
| High threshold to −30 dB | −8.16 dB | −8.47 dB |
| Low attenuation limit to −3 dB | −3.00 dB | −4.22 dB |
| High attenuation limit to −3 dB | −8.16 dB | −2.62 dB |

The high-band limit applies inside the band stage. The measured output
includes the combined filters, which can retain energy outside the reduced
component.

## Center frequency and bandwidth

Another 1,728-call sweep changed the low center and bandwidth factor at
`0x08` and `0x0c`, and the corresponding high fields at `0x14` and
`0x18`. The table shows gain at a 0.35 peak. Higher bandwidth-factor
values narrowed the measured band. Logilux labels this control **Width**.

| Parameter change | 120 Hz gain | 1 kHz gain | 6 kHz gain |
| --- | ---: | ---: | ---: |
| Centers 120 Hz and 4,500 Hz, bandwidth factors 1 | −8.16 dB | 0.00 dB | −4.22 dB |
| Low center to 500 Hz | 0.00 dB | −0.48 dB | −4.22 dB |
| High center to 1 kHz | −8.16 dB | −8.16 dB | 0.00 dB |
| Low bandwidth factor to 4 | −8.02 dB | 0.00 dB | −4.22 dB |
| High bandwidth factor to 4 | −8.16 dB | 0.00 dB | 0.00 dB |

## Shared ratio

The parameter at `0x24` is a shared compression ratio. A separate
1,728-call sweep changed it from the default 4:1. The aligned 120 Hz
and 6 kHz tone gains at 0.35 peak were 0.00 and 0.00 dB at 1:1, −5.44 and
−2.90 dB at 2:1, and −9.52 and −4.84 dB at 8:1. All variants retained
the 128-frame delay. This isolates a control the current independent Rust
band reducers do not represent.

## Attack and release

A third 1,728-call sweep changed attack from 1 to 40 ms or release from 80
to 250 ms on one band at a time. Disassembly places the low-band attack
and release at `0x20` and `0x28`, and the high-band values at `0x2c` and
`0x30`. A 0.015-peak tone rose to 0.35 peak and then returned to 0.015.
Each level lasted 8,192 frames. The gain estimates use 400-frame windows
starting at the stated time after the step.

| Tone and change | Window | Native gain | Logilux 0.34.0 gain |
| --- | --- | ---: | ---: |
| 120 Hz, default attack | 25 ms after rise | −7.63 dB | −10.62 dB |
| 120 Hz, 40 ms attack | 25 ms after rise | −2.86 dB | −4.12 dB |
| 6 kHz, default attack | 25 ms after rise | −4.09 dB | −4.30 dB |
| 6 kHz, 40 ms attack | 25 ms after rise | −2.11 dB | −2.78 dB |
| 120 Hz, default release | 100 ms after fall | −2.39 dB | −2.97 dB |
| 120 Hz, 250 ms release | 100 ms after fall | −5.39 dB | −7.16 dB |
| 6 kHz, default release | 100 ms after fall | −1.43 dB | −1.68 dB |
| 6 kHz, 250 ms release | 100 ms after fall | −2.80 dB | −3.37 dB |

The native result is aligned by its 128-frame delay. The Rust comparison
used the existing microphone processor with its other effects disabled and
157-sample reads. Both controls change the intended timing in the Rust
implementation. It applies more low-band reduction than the native
reference in the measured windows. Mixed transients, alternate rates, stereo
behavior and full-chain equivalence still need measurable comparisons.

## Original Rust prototype

The decompiled processing loop analyzes filtered peaks in 32-frame blocks.
It applies the shared ratio and band limits, then uses two linked gain
smoothers and interpolates the output gain across each delayed block.
The original Rust prototype reuses the measured gate/compressor's level
history and smoothing model with fresh bandpass filters. It runs both
band detectors on the same input and applies their gains to a 128-frame
delayed signal.

A separate 1,728-call sweep combined a 1 kHz tone with isolated and
overlapping 120 Hz and 6 kHz bursts. Both Rust outputs were
aligned with the native output over the same 73,600 samples. With default controls, waveform
RMS error against the native reference fell from 0.01777 to 0.01068 on the
single-tone trajectory and from 0.02476 to 0.01538 on the mixed trajectory.
Every attack and release variant also reduced error across both signals.
The default 120 Hz onset still differed by 0.54 dB in the prototype at 25 ms,
and the default 6 kHz onset differed by 0.45 dB. The prototype is an offline
measurement and is outside the live microphone path.

## Per-band metering for the next comparison

The standalone multiband API passed 288 guarded 256-frame calls with
metering enabled. It reported the same 128-frame delay and returned
identical PCM for all 73,728 samples from the equivalent full-chain
reference with the other effects disabled. The low and high meters expose
the selected band gain and the slower gain envelope. At the end of the
0.35-peak segments, the selected gain reached −8.16 dB at 120 Hz and
−5.00 dB at 6 kHz. Their corresponding output measurements were −8.16 dB
and −4.22 dB. The meter lets the comparison isolate gain generation from
the final band filter mix.
