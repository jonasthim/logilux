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

Logilux 0.34.0 uses independent bandpass detectors for these controls.
Time constants, mixed transients, alternate rates, stereo behavior and full-chain
equivalence still need measurable comparisons.
