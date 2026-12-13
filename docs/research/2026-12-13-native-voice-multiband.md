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

Logilux 0.34.0 uses independent bandpass detectors for these controls.
The native frequency, threshold, attack, release and maximum-attenuation
mappings need individual comparisons before replacing that implementation.
Mixed transients, alternate rates, stereo behavior and full-chain
equivalence remain open.
