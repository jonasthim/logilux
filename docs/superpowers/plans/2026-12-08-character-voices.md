# Character Voices Implementation Plan

> Execute inline with superpowers:executing-plans; one fresh final reviewer.

**Goal:** Add requested audible character presets to the existing Rust microphone.
**Architecture:** Typed default-Off setting, bounded stateful Rust processor,
existing profile/IPC persistence and Start/Stop/Restart controls. Pitch adapter
uses fixed blocks internally while preserving arbitrary external chunk sizes.
**Tech Stack:** Rust, pitch_shift 2.1.0, egui, SQLite and PipeWire.
**Spec:** ../specs/2026-12-08-character-voices.md

## Global Constraints

Only the requested character extension and existing-quality fixes. Preserve
personal state and running preview. No physical capture/input/hardware changes
in QA. No compatibility migration machinery. Off preserves prior DSP behavior.
Docs, version notes, screenshots and dependency notices change with behavior.

## Review Focus

- Effects Off and global bypass preserve current audio/latency/serialization.
- Short/odd reads preserve sample counts and pitch phase; silence stays silent.
- Invalid PCM fails before changing stream history or output.
- Save failures, wrong IPC variants and ambiguous IDs preserve edits and unlock retry.
- Preset selection never starts capture or changes routes without explicit Start.

### Task 1: Stateful character DSP

**Files:** src/dsp/character.rs (new), src/dsp.rs; tests/character.rs (new),
Cargo.toml/Cargo.lock; docs/progress.md and acceptance note.
**Interfaces:** CharacterVoice enum(Default Off, Giant, Chipmunk, Robot, Radio),
CharacterProcessor::new(CharacterVoice), process(&mut [f32])->Result<()>.
CharacterVoice::is_off() supports serde omission; processor rate fixed48000.

- [x] Write failing tests for Off exact bits, silence/finite bounds for each preset,
  -7/+7 semitone ratio within2%, same length and arbitrary-chunk equivalence,
  Robot sidebands, Radio out-of-band attenuation and transactional invalid PCM.
- [x] Run focused tests; expect missing implementation/failing assertions.
- [x] Pin pitch_shift 2.1.0, implement stateful adapter and bounded original effects.
- [x] Run focused/full tests and optimized measurement; expect tests pass and
  throughput faster than real time. Record actual latency/tail and commit docs/code.

### Task 2: Persist and integrate safely

**Files:** src/dsp.rs, src/model.rs, src/store.rs, src/protocol.rs,
src/desktop/mod.rs, src/view_model.rs; tests/bluevoice.rs, tests/domain.rs,
tests/editor.rs and desktop save tests; docs/parity.md, README.md, docs/progress.md.
**Interfaces:** VoiceConfig.character: CharacterVoice, serde default/omit Off;
VoiceStream constructs/processes characters after cleanup unless global bypass.
Current schema/database/IPC constants advance using existing version guards.

- [x] Failing tests: full VoiceStream character tone, bypass identity, missing/default
  compact JSON, real Store save/reopen/export/import/socket round trips, rejected
  invalid enum; duplicate saved IDs and wrong successful save-response variants.
- [x] Run focused tests and observe failures; implement the typed setting and
  integration, plus both recorded save-boundary defensive fixes.
- [x] Run full/headless and optimized HP/limiter fixtures; expect unchanged captured
  equality with character Off. Update truthful scope/version docs and commit.

### Task 3: Existing microphone UI

**Files:** src/desktop/voice.rs, src/desktop/character_voice.rs (new if useful),
tests/native_ui.py, tests/character_voice_ui.py (new), .github/workflows/ci.yml;
README.md, docs/desktop-design.md, docs/images/v0.8.0/, docs/progress.md.
**Interfaces:** Existing VoiceConfig draft and restart flag; no new service operation.
Typed preset selectors show descriptions, explicit Off and latency/restart wording.

- [x] Failing desktop tests: preset changes only draft; Save retains setting and
  marks running audio for restart; no auto-start/apply; global bypass unchanged.
- [x] Implement compact controls using existing design tokens and layout.
- [x] Native sequence selects/Off/restores presets, saves, checks payload and explicit
  restart, both window sizes. Other profile/macro/recovery sequences pass on current IPC.
- [x] Record synthetic screenshots and UI evidence, commit code/docs.

### Task 4: End-to-end and delivery

**Files:** synthetic PipeWire tests in src/voice.rs or focused integration fixture;
packaging/dependency-licenses.txt, THIRD_PARTY_NOTICES.md,
docs/research/2026-12-08-character-voice-acceptance.md, docs/releases/v0.8.0.md,
docs/1.0-readiness.md, Cargo.toml/Cargo.lock.
**Interfaces:** Existing explicit virtual microphone pipeline, no default-route changes.

- [x] Run synthetic source through actual character pipeline and virtual output;
  verify frequency, bounded signal and cleanup after Stop/failure without physical input.
- [x] Regenerate exact dependency notices; verify license declarations/provenance.
- [x] Version 0.8.0, author notes, run full/headless/optimized/native/lint/package checks.
- [ ] One fresh final review, one verified fix pass, CI, authorized merge/branch cleanup,
  publish prerelease and verify actual assets. Continue the 1.0 quality loop afterward.
