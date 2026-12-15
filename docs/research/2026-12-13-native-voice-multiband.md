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
the 128-frame delay. The independent Rust band reducers in the published
0.34.0 release use a different compression model. The measured 4:1 stage
is part of the [application integration](https://github.com/jonasthim/logilux/pull/145).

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

## Full factory preset comparison

A separate run compared all 12 presets with every cleanup stage enabled.
Each case processed 245,760 generated mono samples at 48 kHz. The stimulus
mixed 120 Hz, 1 kHz and 6 kHz tone regions with a rise in broadband noise.
A dry capture supplied the same input words to Logilux. All 12,480 guarded
calls across the 13 cases preserved their guards and produced finite,
identical left and right output. The reference reports 1,280 frames of delay
for the active profiles. The candidate adds 352 frames in its four adapters.
The comparison below aligns the shared output window.

| Preset | RMS sample error | Peak sample error |
| --- | ---: | ---: |
| Warm and Vintage | 0.000101 | 0.001618 |
| Low Voice - Loud | 0.000092 | 0.000895 |
| Low Voice - Soft | 0.000130 | 0.001634 |
| High Voice - Soft | 0.000104 | 0.002391 |
| High Voice - Loud | 0.000108 | 0.001030 |
| FM | 0.000110 | 0.001325 |
| Crisp and Warm | 0.000091 | 0.000995 |
| Classic Radio | 0.000061 | 0.001945 |
| Broadcaster 2 | 0.000164 | 0.001574 |
| Broadcaster 1 | 0.000087 | 0.001616 |
| Bass Boost | 0.000174 | 0.000984 |
| AM | 0.004089 | 0.050037 |

AM is the only factory preset whose noise reduction uses a Release value
of 130 ms. Disabling noise reduction on both sides reduced its RMS error to
0.000015. In a separate guarded run, the native AM configuration produced
identical PCM with Release at 130 and 270 ms, both with the full chain and
with only noise reduction enabled. Logilux uses Release to adjust gain
recovery. At a comparison value of 270 ms, the isolated AM noise reducer
matched within 0.00000048 peak error and the full-chain RMS error fell to
0.000052. The captured AM preset asset stores 130 ms.

The full factory run's JSONL capture has SHA-256
`ac6c522212c9763975ae3bef29cb0fbfa9883de3e3e95c229bd2f0eabf105807`.
The isolation run and native Release sweep have SHA-256
`c02bb4cd9e844e2a113d3c7c032a79ce40b249ca73172d6afc93fd97c67fe079`
and `32ee98a9cdf25287a141f7b7f8044b4cf80bf4f64221b24e4b339aea42ef68af`.
Synthetic PCM fixtures for Warm and Vintage and Broadcaster 1 are part of
the [application integration](https://github.com/jonasthim/logilux/pull/145).
Physical speech, other input rates and live control transitions remain open.

## AM factory noise recovery

Logilux applies the measured recovery when loading a factory preset. In
AM, this sets the adjustable noise-reduction Release to 270 ms. The two
native AM configurations at 130 and 270 ms produced identical output.
Loading a factory preset is an explicit action. To use the calibration
in an earlier saved profile, select AM again and save.

The same 48 kHz mono input and 12 native captures were replayed through
the revised Rust chain. AM's full-window RMS error fell from 0.004089 to
0.0000523 and its peak error from 0.05004 to 0.00203 sample amplitude.
The other 11 outputs matched the earlier measurements. Across the 12
presets, the largest RMS error was 0.000175 and the largest peak error
was 0.002391. These metrics cover the generated comparison signal.

The regression takes three 4,096-frame windows from the native AM
capture. It renders all previous samples through the normal microphone
processor before scoring those windows so the noise and compressor
history is preserved. The first window failed on the previous build at
0.04833 peak error. The revised build measured window RMS errors of
0.000279, 0.0000355 and 0.00000942. Physical speech remains open.
[AM fixture](../../tests/fixtures/native-cleanup-presets/README.md#am-factory-recovery).

## Replay all factory presets in the microphone test suite

The bundled fixtures now retain the complete left-channel output of all 12
cases from the original guarded factory run. The two existing full captures
and three AM windows matched the corresponding words in that run. The test
replays the dry signal through the production Rust microphone stream using the
factory loader, including the AM adjustment, and 157-frame reads. It compares
245,408 aligned samples per preset. Bass Boost had the largest RMS error at
0.00017429, and High Voice - Soft had the largest peak error at 0.00239056.
The AM test still checks its three recovery windows separately. These checks
cover the generated 48 kHz mono input. Full-chain stereo, physical speech and
the response to live changes remain open.
[Fixture checksums, tolerances and commands](../../tests/fixtures/native-cleanup-presets/README.md).
