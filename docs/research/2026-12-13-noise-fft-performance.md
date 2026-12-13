# Microphone noise reduction processing time

Logilux builds the fixed 1,024-point FFT permutation and the forward and
inverse phase tables when it constructs the first noise reducer in a process.
Channels and later streams share the tables. The phase calculation follows the
same arithmetic used by the earlier transform.

Two optimized binaries used the native cleanup fixtures' generated 48 kHz
input. The stereo case used the same signal in the second channel with a
71-sample offset and 0.7× gain. Each binary warmed up its stream before
processing 12 repetitions of the 5.12-second input in 157-frame reads.
Seven timed runs alternated baseline and candidate order per scenario.
The benchmark pinned both binaries to the same logical CPU on an AMD
Ryzen 7 7800X3D. The full-chain cases used Broadcaster 1. Both binaries
produced bit-identical output in all four cases.

| Processing | Baseline median | Candidate median | Time reduction |
|---|---:|---:|---:|
| Noise reduction, mono | 186.2 ms | 132.8 ms | 28.7% |
| Noise reduction, stereo | 354.4 ms | 248.6 ms | 29.9% |
| Full chain, mono | 387.2 ms | 337.0 ms | 13.0% |
| Full chain, stereo | 578.2 ms | 465.6 ms | 19.5% |

These times cover offline PCM processing on this host. The stream still
buffers 1,024 samples in the noise stage. The benchmark does not measure
scheduler latency, playback routing or physical speech.
[Generated input](../../tests/fixtures/native-cleanup-presets/README.md) ·
[Native noise model](2026-12-13-native-noise-band-model.md).
