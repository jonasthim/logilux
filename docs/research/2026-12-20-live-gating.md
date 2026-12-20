# Live microphone gate and compressor controls

## Reference measurements

Guarded standalone reference runs isolated the noise gate and compressor at
48 kHz, in mono and stereo. The deterministic input used quiet and loud
segments with asymmetric tone levels and low-level noise. Each case used
192 blocks of 256 frames, with the edit at frame 24,576. The gate cases
covered an unchanged baseline, a no-op update, and live and reset edits for
threshold (-35 to -45 dB), maximum attenuation (-20 to -35 dB), attack (5 to
1 ms), release (200 to 60 ms), hold (50 to 100 ms), and all five together.
The compressor cases similarly covered threshold (-18 to -30 dB), ratio
(4:1 to 8:1), pre and post gain (0 to 6 dB each), attack (5 to 1 ms), release
(130 to 60 ms), and the combined edit.

Two independent runs matched byte for byte for each stage and layout. The
reference API reported 256 frames of latency for the gate and compressor
component, including when either stage was individually bypassed. The measured
signal delay of each isolated enabled stage is 128 frames. The guarded
parameter readback and finite output checks passed throughout.

| Stage | Layout | Calls per run | Receipt SHA-256 |
| --- | --- | ---: | --- |
| Gate | Mono | 2,688 | `4e9271f3adc736c7ea54dc323de1727eeabb56c6357525f982f3ff29c1f0c739` |
| Gate | Stereo | 2,688 | `71c825283980d11f275faf3bbca0756be107c6304faf1f34fb66b8c859ef2186` |
| Compressor | Mono | 3,072 | `3ffd39cfa6aba89890d09ddda3f7ed0eb84d7252145d1ab506c31c43f8ea6b79` |
| Compressor | Stereo | 3,072 | `83debbdd399a52b431c9db627a52443f3bd9d43fe6e5c23f3cfe09dda6b1261d` |

All captures were identical before the edit and the no-op cases were
bit-identical throughout. Each live scalar edit changed output. Resetting
the processor discarded the delayed PCM and changed the detector recovery.
No vendor binary or captured PCM is included in the repository.

## Independent Linux implementation and replay

The existing Rust gate updates its threshold, attenuation floor, hold time
and smoothing coefficients while retaining the current held gain, elapsed
hold counter, detector level history, envelope values and audio delay. The
compressor updates its threshold, ratio, pre/post gain and smoothing
coefficients while retaining level detection and gain history. The arbitrary
read adapter keeps partial input and already processed PCM. Validation uses
the existing profile ranges and requires the stage enable flags to stay
fixed. An inactive-stage parameter edit or a change to the enabled stages
follows verified graph replacement. Both regular-input DSP and linked-profile
processing use the compatible-update checks.

The built Rust LADSPA descriptors processed the same generated input at
48 kHz through aliased mono and stereo buffers. Alignment accounted for the
32-frame difference between the native signal delay and Rust stream adapter.
A no-op update was locally bit-identical and live edits preserved the first
32 buffered frames. Across six intervals spanning the aligned post-edit PCM,
all isolated and combined gate edits had RMS error below 7.06e-9 normalized
PCM; compressor edits were below 6.05e-9. Resetting the Rust processor at the
same edit instead gave up to 0.00190731 gate and 0.00099869 compressor RMS
error over the initial 128 frames. Additional guarded cases with both stages enabled compared baseline, no-op,
all eleven changes together and a reset with the new settings. Two independent
runs repeated 768 calls per layout, with SHA-256
`fa9149fd7aeb827e5291f7b8251032a54c9705f5002a05c8df52d7fb09efbe6a` in mono and
`a479b95624ccfe2d43205ea0b22e2fed429047d0ae3af3608a7a7265fb97770d` in stereo.
The combined Rust update, aligned by 32 frames, had RMS error below 1.51e-9
in all six measured intervals. Resetting the Rust processor at the same edit
instead produced up to 0.001319 aligned RMS error over the first 1,024 frames.
The isolated stages and their combined edit closely match the reference for
these signals and settings. Physical speech and complete cleanup-chain
equivalence still need acceptance.

## Private audio verification

A mono/stereo PCM fixture changes each scalar after a partial 32-frame block.
It checks that the remainder of the buffered output is retained, that every
control independently affects the subsequent signal and that the output
stays finite. The combined native-rate, resampled LADSPA and linked-profile
fixtures exercise live updates alongside the previously implemented effects.

Private PipeWire 1.6.12 and Ubuntu 26.04 PipeWire 1.6.2 sessions confirmed all
11 changes individually through the native helper, advancing the receipt
generations from 32 to 52 in increments of two. Each change opened exactly
one reader connection and did not reactivate the DSP. Separate explicit
PipeWire writes confirmed the same values through the running DSP after
closing the mapping server. The older server returned zero of the 67
control values through Props enumeration. The recording client, original
input, available endpoints and defaults were preserved.

The full saved-profile service fixture applied all 11 values in one edit at
44.1 kHz mono and 48 kHz stereo. The compressor's combined +6 dB gain changed
the recorded RMS from 0.01091 to 0.02128 and from 0.01166 to 0.02289,
respectively. Both recordings kept the same lease and continuous PCM through
the edit. The existing attenuation, EQ, high-pass and limiter regressions
also passed. Late loading verified all compatible markers through version 7
and duplicate-policy rejection. The published 0.68.0 service followed by
the candidate successfully replaced idle and active services with the same
recording input and client. All seven sessions disabled hardware monitors
and retained their defaults.
