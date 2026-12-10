# Measured gate/compressor implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Native execution continues the existing authorized loop; one independent whole-branch review follows verification.

**Goal:** Replace existing microphone gate/compressor processing with an original measured Rust core and a partition-independent mono adapter.

**Architecture:** A 48 kHz mono/stereo 32-frame core owns peak/envelope/delay state. An explicit mono adapter supplies arbitrary reads; the existing voice chain uses it behind unchanged settings and restart controls.

**Tech stack:** Rust, existing dependencies, synthetic native PCM goldens.

**Spec:** [Measured gating design](../specs/2026-12-10-native-gating-design.md).

## Global constraints

- 48 kHz core, one/two channels; mono arbitrary-read adapter.
- Existing settings, validation ranges, restart flow and profile/IPC schema.
- No vendor binary, decompiled implementation, FFI or diagnostic lookup.
- Enabled amplitude bound 16 is application policy; validate complete calls before mutation.
- Native ring delay 128 frames per enabled stage; enabled stream adds 32 frames.
- Warm level-change absolute tolerance 2 × 10⁻⁸ with recorded mismatch-count limit; exact selected other captures.
- No host audio/device/service/profile changes during validation.

## Review focus

- Invalid input late in a call must leave earlier PCM and every state buffer untouched.
- Partial mono reads must not reset detector history or create partition-dependent delay.
- Disabled stages must preserve signed zero and large finite input, including empty reads.
- One-stage operation must expose 128-frame core delay despite the native 256-frame report.
- Extreme valid gain/time values and zero attack must remain finite without changing unrelated stages.

### Task 1: Measured core, mono adapter and independent fixtures

**Files:** create `src/dsp/native_gating.rs`, `tests/native_gating.rs`,
`tests/fixtures/gating/`; modify `src/dsp.rs` and validation in
`src/dsp/bluevoice.rs`.

**Interfaces:** `GatingCompressorSettings::validate() -> Result<()>`;
`NativeGatingCompressor::new(rate: f32, channels: usize, settings: &GatingCompressorSettings) -> Result<Self>`;
`process_blocks(&mut self, samples: &mut [f32]) -> Result<()>`;
`latency_frames(&self) -> usize`.
`NativeGatingCompressorStream::new(rate: f32, settings: &GatingCompressorSettings) -> Result<Self>`;
`process(&mut self, samples: &mut [f32]) -> Result<()>`;
`latency_frames(&self) -> usize`; `buffering_latency_frames(&self) -> usize`.

- [x] Export unchanged captured PCM bytes with source hashes, parameter records and transformation provenance. Share identical inputs; do not generate expected output from Rust.
- [x] Write `factory_mono_captures_match`, `default_stereo_and_static_stage_captures_match`, `core_partition_independence`, `invalid_call_preserves_pcm_and_state`, `disabled_preserves_finite_bits`, `stream_partition_and_delay_match_native_capture`, and configuration/boundary tests using these exact interfaces.
- [x] Run `target/run-preview-codec cargo test --locked --test native_gating`; observe the missing implementation failure.
- [x] Implement fixed-size history/envelopes/rings, existing range validation and mono buffering with the spec's arithmetic/timing contract.
- [x] Run the gating tests in debug and release; inspect exact/tolerated native comparison results. Deliberately alter delay/detector behavior in an isolated source/target copy if sensitivity needs further proof; never share the ordinary Cargo target with a negative source copy.
- [x] Commit core, goldens, provenance and corresponding parity/progress documentation.

### Task 2: Existing microphone chain integration and delivery

**Files:** modify `src/dsp/bluevoice.rs`, `src/dsp/bluevoice/dynamics.rs`,
`tests/bluevoice.rs`, relevant audio integration tests, README, parity/progress and
focused acceptance documentation. Update optimized CI test selection.

**Interfaces consumed:** the mono stream from Task 1. Settings and microphone
restart interfaces stay unchanged.

- [x] Add a quiet native-capture comparison through `BlueVoiceStream`, with other stages disabled and a 32-frame transport alignment; test irregular reads and whole-read non-finite rejection.
- [x] Run it against the current independent chain and observe failure.
- [x] Replace the two independent gate/compressor fields with the combined mono stream; remove only unused independent dynamics code.
- [x] Update existing gate assertions for measured initial state and signal delay, retaining hold/release/floor/attack sensitivity. Document full-chain 960-frame delay with all three buffered components enabled.
- [x] Run full/headless suites, strict Clippy/fmt, optimized native-gating tests and the relevant private audio restart/continuity checks. Fix observed failures without weakening native expectations.
- [x] Obtain one independent review of the new component/integration; fix findings and rerun affected checks. Verify code/docs describe the same behavior.
- [x] Push, inspect final-head CI, merge when gates pass, verify main and delete both feature branches after switching away. Publish a point release only after its complete packaging/download acceptance; keep 1.0 goal active.

Delivered as 0.12.0 at d63c96d; final-head/main/release gates passed. All nine actual
downloads and 22 native desktop flows / 450 commands verified. See the
[published acceptance record](../../research/2026-12-10-0.12.0-release-acceptance.md).
The wider 1.0 goal remains active.
