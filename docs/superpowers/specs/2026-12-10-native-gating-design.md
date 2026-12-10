# Measured gate/compressor replacement

## Intent and constraints

Replace the existing independent gate/compressor algorithms in the microphone
chain with an original Rust implementation grounded in the
[native factory/mono matrix](../../research/2026-12-10-gating-factory-matrix.md).
The user authorized continuing the existing feature scope autonomously. This
changes processing behind existing settings; it adds no UI controls, profile
fields, protocol migrations, vendor FFI or new feature family.

Support 48 kHz mono/stereo in the block core and mono in the live adapter.
Reject unsupported rates/channels and invalid parameters even when disabled.
Keep the recovered UI parameter ranges. Validate the complete input call before
mutating samples or detector, delay and adapter state. Enabled input has an
application bound of amplitude 16; disabled finite input preserves every bit.

## Approach

Use the measured 32-frame detector/gain model with fixed-size peak history,
float32 state and separate gate/compressor delay rings. Evaluate the logarithm
in float64, round to float32 before multiplying by 20, as verified on both tested
Linux environments. Keep ordinary math functions and the measured operation
order; no diagnostic lookup is part of the implementation.

Retain the existing `GatingCompressorSettings` type and factor its current range
validation into a reusable method. A new `dsp::native_gating` module owns
`NativeGatingCompressor` and `NativeGatingCompressorStream`. The former accepts
complete interleaved 32-frame blocks; the latter buffers arbitrary mono reads.
This follows the existing native limiter integration pattern. The old independent
gate/compressor structs are removed; the de-esser/de-popper retain their existing
band-reducer implementation.

Keeping the independent gate/compressor would leave the measured timing and
gain behavior unused. Calling vendor libraries would add a Windows runtime
dependency. The original Rust block core fits the app's existing architecture
and distribution model.

## Timing and integration

Each enabled core stage adds 128 frames of signal delay: 256 with both enabled,
128 with one and zero with neither. Expose actual core signal delay, rather than
copying the native API's overstated single-stage latency report. The live mono
adapter adds 32 frames whenever processing is enabled, matching the limiter's
existing arbitrary-read buffering contract. It does not invent a tail flush.

`BlueVoiceStream` replaces its two independent stage fields with one optional
combined stream. It keeps whole-read finite validation and the existing stage
order. Bound the sample to amplitude 16 before the new core, as already done for
the native limiter. This is an application input policy, not a vendor limit.
With noise reduction, gate/compressor and limiter enabled, the documented delay
becomes 512 + 288 + 160 = 960 frames / 20 ms. Stage changes retain the existing
explicit microphone restart workflow and immutable per-stream configuration.

## Acceptance

Publish synthetic native PCM fixtures with original provenance. Test all factory
presets against their mono level-change captures, default stereo linking and
gate-only/compressor-only captures. For the captured Warm level-change case,
permit absolute error at most 2 × 10⁻⁸ and retain the recorded mismatch count
limit; require exact bits for the other selected captures on tested builds.
These are component fixture claims, not complete Blue VO!CE equivalence.

Verify partition independence in the core and live adapter, explicit added delay,
whole-call rejection without state mutation, disabled signed-zero/large-finite
bit preservation and bounded finite output under every factory configuration.
The live-chain comparison disables other stages and uses quiet captured PCM so
the app's final normalization does not mask the component result.

Update old gate tests where they assumed a closed initial envelope or zero delay
at a 0 dB floor. Use a settled quiet prefix for attack tests and explicit signal
alignment; retain meaningful hold/release/floor assertions. Run complete full and
headless Rust suites, strict Clippy/fmt, optimized gating fixtures and private
audio continuity/restart coverage. Review the new component/integration once.

## Remaining limits

Live native parameter/bypass transitions, other sample rates, further parameter
boundaries, complete-chain agreement and physical speech acceptance remain
open. This replacement does not establish 1.0 readiness. Documentation must
distinguish the new code from its native synthetic and physical verification.
