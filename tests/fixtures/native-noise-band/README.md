# Native microphone noise band fixture

The input and −30 dB files contain 143,360 mono float32 little-endian frames
at 48 kHz. The zero-attenuation file contains the first 4,096 frames.
The generated white noise drops by 20 dB at sample 96,000. The reference uses
sensitivity 5, bias 2, maximum attenuation −30 dB and initial Release 270 ms.
The input is the native component's bypass capture. The native output has its
original 768-frame delay. The application regression accounts for an extra
256-frame causal adapter block.
[Reference scope and measured band model](https://github.com/jonasthim/logilux/pull/139).
