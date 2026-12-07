# Native High-pass Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add a saved Rust high-pass stage to live microphone processing and verify it against captured native output.

**Architecture:** A focused DSP module implements the observed first-order recurrence. VoiceStream owns it before EQ and dynamics; immutable job configuration uses the existing Save/Stop/Start lifecycle. IPC3 protects the new saved configuration from older clients.

**Tech Stack:** Existing Rust, serde, SQLite, egui and PipeWire adapters; no new dependencies.

**Spec:** docs/superpowers/specs/2026-12-07-native-highpass-design.md

## Global Constraints

- Rust-only product; no vendor binary or analysis workspace in distribution.
- Existing profiles default to the stage being disabled; cutoff defaults to60Hz.
- Accept44.1/48kHz,1–8channels and finite20–400Hz cutoff.
- Native-default bit comparison is scoped to48kHz/stereo/60Hz/fresh instances.
- Keep full-stream bypass byte-preserving; validate before mutating state.
- Microphone capture begins only through explicit Start; QA uses synthetic PCM.
- Preserve existing profile identity/revision rules and version1 explicit shutdown.

## Review Focus

- Partial capture reads must not shift the native256-frame state-clamp boundary.
- Rejected NaN/malformed blocks must leave filter history usable.
- Stereo channels must not share history; disabled mode preserves signed zeros.
- Older profile writers must fail before dropping the new configuration.
- Old profiles and enable/disable operations must retain expected defaults/cutoff.

## Task 1: Ship the high-pass stage through the existing microphone path

**Files:** src/dsp/highpass.rs (new); src/dsp.rs; src/desktop/voice.rs;
src/protocol.rs; tests/highpass.rs and tests/fixtures/highpass/* (new);
tests/dsp.rs; tests/service.rs; tests/client_versions.rs; tests/voice_route.rs;
Cargo.toml/Cargo.lock; README.md; docs/parity.md; docs/progress.md.

**Interfaces:**

- HighPassConfig: serde/default/partial-equality, enabled:bool, cutoff_hz:f32.
- HighPass::new(rate:f32,channels:usize,config:&HighPassConfig)->Result<Self>.
- HighPass::process(&mut self,samples:&mut[f32])->Result<()>.
- VoiceConfig.high_pass defaults through serde; VoiceStream processes it first.
- Existing profile validation calls VoiceStream::new and therefore validates HP.

- [ ] Copy only synthetic input/output measurements into fixtures; retain hashes,
  framing and provenance. Write tests for captured enabled/bypassed PCM, chunking,
  channel isolation, invalid state preservation, coefficient/range behavior and
  fixed block-tail clamp. Establish RED against a transparent interface stub.
- [ ] Implement the validated filter and observe GREEN against every native bit.
- [ ] Add failing JSON/default/persistence/old-writer tests, then implement the
  defaulted configuration, VoiceStream stage and IPC3. Keep v1 shutdown working.
- [ ] Add saved enable/cutoff controls to the existing native microphone panel;
  retain cutoff while disabled and existing Save/Stop/Start semantics.
- [ ] Exercise the new stage in the synthetic route integration, run the full
  suite, strict clippy, optimized native-golden tests and release build. Inspect
  the native UI and package the corresponding source without research inputs.
- [ ] Obtain a fresh review, fix material findings with regression tests, update
  the feature ledger and checkpoint the completed increment.

Expected focused checks: `cargo test --locked --test highpass`,
`cargo test --locked`, `cargo test --release --locked --test highpass`,
`cargo clippy --locked --all-targets --all-features -- -D warnings`,
and the existing opt-in synthetic PipeWire tests. All must pass at their stated
boundaries; no full Blue VO!CE parity claim follows from a single filter.
