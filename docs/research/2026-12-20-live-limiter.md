# Live microphone limiter controls

## Reference measurements

Guarded standalone reference captures at 48 kHz tested the enabled limiter
in mono and stereo. The generated inputs contained alternating quiet and
loud tones, low-level noise and a quiet stereo probe. The ten cases covered
a steady baseline, a no-op update, and live and reset changes to attack
(5 to 1 ms), release (250 to 60 ms), boost (0 to 12 dB), and all three
together. Each case used 192 blocks of 256 frames, with the control edit
at frame 24,576. The reference reported 128 frames of latency throughout.
Parameters and buffer guards were verified after each update. Two separate
runs with peak input below 2.0 and two additional runs with peak input below
1.0 produced identical per-layout receipts within each input group.

| Stimulus | Layout | Receipt SHA-256 |
| --- | --- | --- |
| Overload | Mono | `fb538bd3db2769c89f6c08ff1dff369d8997682186757fcf676579512ceddae8` |
| Overload | Stereo | `9fbfc7028c1e795fc5859cbc184c0bc445489b58cd3b1ff685e4fa68f29f4a01` |
| Bounded | Mono | `1560137548c915f1974d06d0f5b3b63667b15b9591b6c6ec91740ee8f5250c8a` |
| Bounded | Stereo | `f52d52d406c740cebfb4a920fe0856c53d69b6570f77fdf89fbfc94425d47ef9` |

Each receipt represents 1,920 guarded processing calls. Both sets of
captures were identical before the edit and the no-op update was identical
throughout. Each scalar edit changed the measured output. Resetting the
limiter at the edit discarded the first 128 output frames that remained
present in the live result. The subsequent difference fell as the detector
and gain envelopes recovered. No native binary or captured PCM is
shipped in the repository.

## Independent Linux implementation and replay

The existing Rust limiter updates its target boost and its fast and slow
attack/release coefficients in place. It keeps the look-ahead envelope,
peak history, previous gain, current smoothed boost, delayed PCM and any
partial 32-frame stream block. Validation uses the same profile ranges
as startup. The running detector can accept combined changes to compatible
cleanup stages, with graph replacement retained for changes that alter
latency (including enabling or disabling the limiter). The regular input
and linked virtual input use the same compatible-update checks.

The built Rust LADSPA descriptors were replayed on the bounded reference
signal through aliased mono and stereo buffers. Alignment accounted for the
32-frame difference between the native ring and the Rust stream adapter.
The baseline had aligned RMS error below 9e-9 normalized PCM. The no-op
update was bit-identical to the local baseline, and all live updates retained
its existing 32 buffered frames. Across six post-edit intervals spanning
the available aligned PCM, the isolated and combined scalar edits had RMS
errors below 1.39e-8 on either channel. Resetting the Rust processor at the
same edit instead produced up to 0.1022 aligned RMS error over the first
128 frames. The native stereo capture retains its linked gain behavior.
This comparison establishes close agreement for the measured signals and
settings. Full-chain equivalence and physical speech remain open.

## Private audio verification

A unit fixture verifies that updating the limiter preserves its detector
history, envelope values, shared gain, boost, delay ring and partial stream
block. A mono/stereo PCM fixture changes each scalar at an arbitrary partial
block boundary, checks the retained audio and confirms the control affects
the running signal. The native and resampled Rust LADSPA fixture and linked
profile fixture also exercise combined live updates.

Private PipeWire 1.6.12 and Ubuntu 26.04 PipeWire 1.6.2 sessions confirmed the
boost, attack and release edits through the native helper. Each advanced the
same DSP receipt by two (4, 6, 8), with a single receipt reader and no new
processor activation. Separate explicit graph-write fixtures changed the
controls after closing the mapping server, preserving the selected recorder,
source, endpoints and defaults. The older server returned zero of the 67
controls in Props enumeration; the DSP supplied the confirmation. Late
policy loading verified markers through version 6 and duplicate-owner
rejection. Replacing the published 0.68.0 service with the candidate while
the version 6 policy was installed also retained the recording source,
client and available endpoints. Hardware monitors were disabled.

The full regular-input service fixture applied the saved limiter controls
together at 44.1 kHz mono and 48 kHz stereo. The configured +6 dB boost
changed recorded broadband RMS from 0.01085 to 0.02164 and from 0.01165 to
0.02333 respectively. Both recordings kept the same service lease and had
continuous PCM throughout the edit. The existing noise, EQ and high-pass
checks also passed. All private audio sessions retained system defaults.

The live microphone integration check uses 64-frame RMS windows across the
edit boundary, short enough to detect the measured 160-frame startup delay
of a reset limiter at 48 kHz.
