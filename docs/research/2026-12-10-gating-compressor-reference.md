# Standalone native gate/compressor reference

This establishes a measured reference for further reconstruction. The Rust
gate/compressor has not been changed or shown equivalent by this experiment.
It extends the [native DSP baseline](2026-12-07-native-dsp-reference.md) and
[REA audit](2026-12-09-rea-evidence-audit.md).

## Artifact and recovered ABI

The capture APO is pinned to SHA256
`21ab694f61b1558e092b5669c5564451065e9f3e81994e9c594562979763fc46`.
REA/Ghidra 12.1.4 completed eight additional procedure observations: instance
sizing, latency, current parameters, release, configuration validation,
parameter validation and two processing helpers. The owned analysis session was
closed normally. These are static observations; pseudocode alone is not a
working or equivalent implementation.

The configuration validator checks matching input/output sample rate, frame
count and channel count. It accepts rates 44,100, 48,000, 88,200, 96,000, 176,400
and 192,000 Hz and frame counts 128 through 4,096. It reaches parameter validation
at configuration byte 24. Init copies 80 configuration bytes; the default
parameter writer reaches byte 51. The instance must be aligned to 32 bytes.
Equality checks do not establish that arbitrary channel counts are safe.

Two retained evidence IDs anchor the previously untraced validators:

- Configuration: `ev_b71b6d0c45e74712b4c8b7d59bbbd25e72bd74117f6ebbfced05f908cfeb25bd`.
- Parameters: `ev_738805418a01e2b7b62f2b5cea12ec564ab7490579a223afbfde258d9536cf40`.

The size pseudocode omits an inferred call argument. The experiment therefore
uses the actual queried size with bounds and buffer guards, rather than copying
the inferred allocation expression.

## Isolated runtime measurement

The original analysis harness compiled with MinGW C11, optimization and
`-Wall -Wextra -Werror`. Its Help mode exits before LoadLibrary. The separate
baseline mode uses three fresh instances and the exact exported functions.
Every instance receives 48 kHz, 256-frame, two-channel planar float32 input,
native defaults, zero padding and no metering. Guard pages, canaries and 32-byte
alignment protect parameter, configuration, instance and sample allocations.
Nonzero native return codes stop further calls immediately.

The reviewed namespace invocation exposes only read-only system libraries,
the exact pinned DLL/harness and synthetic account files. Temporary Wine state,
process/network namespaces and minimal devices are private. Host home, repository,
ordinary Wine prefix, audio/display sockets, USB devices and `/sys` are absent.
It has a 60-second timeout and a 1 MiB output bound per stream. No microphone,
playback, Windows APO routing, COM activation or registration is requested.

Help and baseline both passed their separate gates. The baseline completed 48
Process calls: 16 blocks each of silence, impulse and a generated 1 kHz tone.
All three instances initialized and released successfully; all 24,576 captured
sample words were finite and checked guards remained intact. Current parameters
matched the captured defaults in each instance.

| Observation | Measured result |
|---|---|
| Instance allocation | 26,560 bytes, independently returned for each instance |
| Reported latency | 256 frames, or about 5.33 ms at 48 kHz |
| Silence | Numerically zero on both channels throughout 4,096 frames |
| Impulse | Exactly one nonzero sample per channel at frame 256; magnitudes 0.25 and 0.125 match the inputs |
| Tone | First nonzero frame 257; peaks 0.25 and 0.125, with no nonfinite output |

The impulse delay agrees with the component's reported latency and the prior
whole-chain gate-toggle delay difference. This does not establish all gain
curves, transitions, stereo linking or configuration semantics. These default
stimuli do not exercise low-level gating or compressor overload sufficiently
to infer their algorithms.

## Retained provenance and next step

All source, namespace declarations, compiler/import inspection, pins, raw streams,
per-channel PCM and analysis remain in ignored research storage under
`.analysis/rea-gating-20261210`; no vendor binary or decompiled implementation is
distributed. The captured streams were hash-checked before independent channel
analysis. The research artifacts have these SHA256 values:

| Artifact | SHA256 |
|---|---|
| Original harness C | `0dd362329de896d103f8adc2628c618829ab96dd705f2051e8c5f1ac819e8b58` |
| Compiled harness | `b278d46d95f250299748d0c4f66d980b7fe8acb14d0b914555126460017d0503` |
| Namespace runner | `8e0fc810f36ede16a7b7697eb9e11a891b0c9aa2fd2af44245ac3b0f75a3dbad` |
| Baseline stdout | `25f13fdf6cc41588f4afdd7f67e73200806d7454d0036a129be86f64a0184418` |

Next, keep this reference immutable and measure controlled input levels and
evidenced parameter changes separately. Map numerical fields to reference
controls before assigning names. Derive and verify the transfer/state behavior
before changing original Rust code; preset agreement or this ABI measurement
cannot establish complete Blue VO!CE or spatial-audio equivalence.

The [controlled-level follow-up](2026-12-10-gating-levels-and-quiet-release.md)
records those further captures and an original Rust model matching the default
quiet-release case only. The application algorithm remains unchanged.
