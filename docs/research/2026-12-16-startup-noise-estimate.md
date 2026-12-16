# Microphone startup after digital silence

The candidate advances the noise trackers through initial silent frames.
After a signal has arrived, later silence preserves the estimate as before.
For up to 256 ms after the first signal, a second estimate follows the previous
startup behavior. If the measured band powers stay steady across three
roughly 85 ms windows, the processor adopts that estimate and keeps the current
gain envelopes. A changing signal keeps the estimate that advanced during
silence. The steady-background check can finish after about 171 ms when
every band group has measurable power and varies by no more than about 2 dB.

## Recorded speech

The comparison uses the same guarded reference and latency alignment as
the earlier study. Three additional stereo inputs use six different
LibriSpeech readers, with 0.25, 0.60 and 1.30 seconds of digital silence
before the first 3.2 seconds of speech. The original clean and background
pairs were also replayed. Each case tests all 12 cleanup presets. All
recordings are from LibriSpeech test-clean, CC BY 4.0.
[Earlier comparison](https://github.com/jonasthim/logilux/pull/354) ·
[OpenSLR SLR12](https://www.openslr.org/12).

| Leading silence | Left utterance | Right utterance | Worst error, 0.61.0 / candidate |
| --- | --- | --- | --- |
| 0.25 s | `1284-1180-0000` | `908-157963-0000` | 19.06% / 0.061% |
| 0.60 s | `1580-141083-0000` | `1089-134686-0000` | 17.81% / 0.094% |
| 1.30 s | `1995-1826-0000` | `1188-133604-0000` | 12.81% / 0.098% |

Error here is RMS sample difference divided by the RMS of the native
output. All 72 channels in the three added preset comparisons improved.
The original clean stereo pair improved from 16.74% to 0.60% worst error.
The original background pair, which has noise from frame one, produced
the same Rust output as 0.61.0.

A generated sustained-vowel comparison exercises the decision when speech
has little short-term variation. The maximum error relative to native RMS
was 6.43% in 0.61.0, 6.01% with the 512 ms observation and 6.15% with the
256 ms observation. The recorded-speech results above were unchanged when
the observation shortened. An early check that accepted power in only four
groups raised the worst error on the 1.30-second lead-in to 8.79%. Requiring
steady energy across all eight groups restored the recorded-speech results.

| Leading silence | Guarded reference capture SHA-256 |
| --- | --- |
| 0.25 s | `7bc8c0693f42a3cfc83e90b6bc2d5e53bac3d9ddfa9931375d116d0a6d3da053` |
| 0.60 s | `8ac22596d10b167da0aac9ed3d44ad856feff2421df08c2b44b29c1aa24b6d18` |
| 1.30 s | `913e4ee008598717cab0c743f74e24da6c628d93edbfbe070f6aa09b5a96f6e1` |

## Early room noise

The existing startup and calibrated mute-and-return tests pass with the
candidate. At 1.50–1.92 seconds after noise begins, the measured output
gain is close to the previous processor in all six stationary fixtures.
Noise is less attenuated while the processor collects its startup
measurements, including the 0.20–0.40 second window.

| Generated room sound | Gain at 0.20–0.40 s, 0.61.0 / candidate | Gain at 1.50–1.92 s, 0.61.0 / candidate |
| --- | --- | --- |
| White noise | 0.673 / 0.740 | 0.605 / 0.604 |
| Quiet white noise | 0.225 / 0.413 | 0.212 / 0.212 |
| Filtered noise | 0.634 / 0.706 | 0.557 / 0.556 |
| Fan-like noise | 0.734 / 0.773 | 0.671 / 0.670 |
| Strongly filtered fan-like noise | 0.817 / 0.828 | 0.788 / 0.787 |
| Hum with background noise | 0.937 / 0.949 | 0.879 / 0.878 |

The checks cover offline inputs at a fixed 48 kHz rate and settings. The
audibility of the extra early background and behavior on a physical
microphone need further acceptance before release.
