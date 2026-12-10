# Measured gate/compressor integration acceptance

Published 0.12.0 connects an original Rust
[gate/compressor core](../../src/dsp/native_gating.rs) to the existing mono
microphone chain. It replaces the prior independent dynamics behind unchanged
settings and Save/Restart controls. IPC remains 11; no profile schema changes.

## Independent numerical reference

The [factory/mono matrix](2026-12-10-gating-factory-matrix.md) records 10,752
guarded native Process calls across all factory configurations and initial
bypasses. The Rust implementation uses fixed-size peak history, float32
envelopes/interpolation and separate 128-frame stage rings. Transcendental
operations use wider evaluation with explicit float32 conversion. In particular,
the logarithm is rounded before multiplying by 20; the experiments establish
why that boundary matters across the two tested Linux environments.

Twenty-three bundled [fixture files](../../tests/fixtures/gating/README.md)
contain unchanged synthetic input/native output PCM, with per-file and original
source hashes. Selected comparisons cover:

- All three default stereo cases, including asymmetric channel levels.
- Every factory preset's mono level-change/overload case.
- Initial gate-only and compressor-only mono operation.
- Warm quiet output through the arbitrary-read adapter and actual voice chain.

The selected default/single-stage and eleven factory comparisons require exact
output bits. Warm's level-change case allows at most 75 differing mono words
with absolute error at most 2e-8; the native/prototype record measured 75 words
and 1.4901161e-8. No diagnostic scalar substitution is in application code.

## Input and timing contracts

The core supports 48 kHz mono/stereo and complete interleaved 32-frame blocks.
The mono adapter preserves read partition independence. Configuration and the
entire input call are checked before mutation, including late invalid input and
disabled configurations. Enabled input has an application amplitude bound of
16; the voice chain bounds boosted upstream effects before calling the core.
Disabled finite input preserves its bits, including signed zero and large values.

Each enabled stage adds 128 frames of signal delay; the mono adapter adds 32
frames whenever either stage is enabled. Thus both stages add 288 frames, one
adds 160 and neither adds zero. The native API's reported 256 frames for a single
stage does not describe the measured 128-frame signal delay. An impulse through
noise reduction, both dynamics stages and limiter verifies the combined
512 + 288 + 160 = 960 frames / 20 ms.

The gate starts open. The old opening-attack test incorrectly assumed a closed
startup envelope; it now settles a quiet prefix before opening. Compressor attack
and 0 dB gate-floor tests explicitly account for signal delay. Hold, closing,
floor, ratio/pre/post gain and attack/release sensitivity remain asserted.

## Verification

The missing core/validation test first fails at compilation. The standalone core
then passes eight tests and the full 603-test suite. A separate native-capture
voice-chain regression fails against the old independent processor and passes
after integration, including irregular reads and atomic non-finite rejection.

Integrated checks pass:

- Full Rust suite: 605 passed, 33 explicitly ignored external integration cases.
- Headless suite: 472 passed, 33 ignored; strict all-target/all-feature Clippy and
  formatting pass.
- Optimized native-gating and BlueVoice suites: 34 passed.
- Private Ubuntu 22.04 native audio: 27 helper/route/service cases, including
  eight microphone cases. PipeWire 0.3.48, WirePlumber 0.4.8 and Pulse 15.99;
  hardware monitors disabled, no hardware devices, private defaults unchanged.
- X11 and Weston native Wayland: 50 commands each, including saved character
  controls, Start/Restart/Stop and the new 20 ms note. Both report complete command
  consumption, no errors/writes and removed private state.
- User-installer staging: three tests; release-packaging contracts: four tests.
  Actionlint runs with ShellCheck and passes the updated optimized-test selection.

The UI copy change follows the DSP full-suite check; the later headless, Clippy,
optimized and actual desktop checks cover the final source. Logs are retained in
`target/webcam-preview-release-build/gating-*` and `target/gating-voice-ui-*`.
Updated [wide](../images/v0.12.0/character-voices.png),
[minimum-size](../images/v0.12.0/character-voices-940.png) and
[restart](../images/v0.12.0/character-restart.png) captures use synthetic fixtures.

One independent whole-branch review of `c562ee7` found no Critical or Important
issues and independently verified all 23 fixture hashes and 57 referenced source
hashes. Its count/peak-history wording minor is corrected. Stronger detector-history
continuation coverage after an invalid read is deferred as a test-only minor;
the current code validates before either detector runs. Package CI at `8cc3f6a`
then exposed an OCR whitespace assertion mismatch; the [tested fixture correction](2026-12-10-package-ui-text-acceptance.md)
retains exact visible-label selection and cleanup-control checks. Final-head Rust
and package CI passed; PR20 merged with the exact tested tree, and the release
workflow published 0.12.0. All nine actual downloads and 22 downloaded native
desktop flows pass; see [published acceptance](2026-12-10-0.12.0-release-acceptance.md).
Live native parameter/bypass transitions, other sample rates,
additional parameter boundaries, full voice-chain equivalence and physical
speech acceptance remain open. This component improvement does not close 1.0.
