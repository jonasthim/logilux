# Microphone Continuity Implementation Plan

> Execute inline with superpowers:executing-plans; one fresh final reviewer.

**Goal:** Keep calling apps connected when explicitly restarting microphone processing.
**Architecture:** Keep the existing export/FIFO in its worker and replace capture
and Rust VoiceStream through a bounded command/wake path. Add an explicit restart
request to service/UI so Stop can retain immediate capture and export cleanup.
**Tech Stack:** Rust, std channels/atomics, PipeWire, existing egui/IPC.
**Spec:** ../specs/2026-12-08-microphone-continuity.md

## Global Constraints

Only the existing audio-lifecycle quality fix. Preserve real preview/personal state.
QA captures only synthetic monitors and no-fallback consumers, never physical input.
No automatic restart after Save or preset selection. No default-route changes.
Existing source ownership, private FIFO, child parent-death cleanup remain intact.
IPC changes use current generic guard only; no pre-1.0 migration machinery.
Docs, authored version notes and current workflow screenshots accompany behavior.

## Review Focus

- Replacement prepared while worker fails must clean its owned child/resources.
- Invalid config/source must leave the current stream and output intact.
- Stop/cancellation interrupts an idle or blocked stream without waiting indefinitely.
- Restart response and UI flags must describe the actual worker, not a queued hope.
- Input replacement must reap the old capture and never fall back to a default input.

### Task 1: Worker replacement preserving the export

**Files:** src/voice.rs; tests/voice_route.rs;
docs/research/2026-12-08-microphone-continuity-acceptance.md, docs/progress.md.
**Interfaces:** VoiceJob::restart(&mut self, source:&str, config:&VoiceConfig)->Result<()>;
owned capture helper; bounded worker update plus wake separate from permanent Stop.

- [x] Add failing synthetic opt-in held-consumer regression: explicit no-fallback/
  no-reconnect consumer survives Off→Giant and another synthetic input; same source
  name/node, measured signal after replacement, former capture reaped. Invalid
  config/missing source leaves current stream; Stop removes owned source/FIFO.
- [x] Run focused test and observe missing restart API/behavior failure.
- [x] Implement owned capture startup/Drop, prevalidated replacement, worker swap
  retaining export/FIFO, bounded acknowledged update and cancellation/timeout paths.
  Add deterministic unit checks for update rejection/worker exit where possible.
- [x] Run cargo test --locked --all-features and --no-default-features; run all
  synthetic voice_route opt-ins serial with actual PipeWire. Expected all GREEN,
  no physical source capture, no leftover owned resources. Record docs and commit.

### Task 2: Service and explicit UI restart

**Files:** src/protocol.rs, src/service.rs, src/desktop/{mod,shell,voice}.rs;
tests/service.rs, tests/native_ui.py, tests/character_voice_ui.py;
README.md, docs/parity.md, docs/desktop-design.md, docs/progress.md.
**Interfaces:** RestartMicrophone{source,profile_id,device_id}, IPC7 existing guard;
service validates saved profile/config before VoiceJob::restart. Remove the obsolete
UI restart_after_stop queue; keep pending/error/retry guards and explicit Stop.

- [ ] Failing actual-private-service and controller tests: restart success preserves
  output; failed config/source preserves live state; direct restart request only,
  no intermediate Stop; errors retain restart indication and release pending state.
- [ ] Run focused tests; expect failures, then implement the request/service/UI
  path and current-wire fixture. Add failure/idle/Stop interaction checks.
- [ ] Native character sequence expects5Save/1Start/2Restart/1Stop/0Apply/0Macro;
  verify unchanged settings, explicit operation only and final Stopped status.
  Run profile/macro/recovery/full native matrix on current wire; expected GREEN.
- [ ] Full/headless, optimized character/HP/limiter, strict Clippy/fmt pass. Update
  user workflow, truthful verification and synthetic images; commit code/docs.

### Task 3: Integrated delivery

**Files:** Cargo.toml/Cargo.lock, docs/releases/v0.8.1.md, docs/1.0-readiness.md,
docs/research/2026-12-08-microphone-continuity-acceptance.md, current screenshots.
**Interfaces:** Existing release workflow builds frozen main; published0.8 notes
remain immutable. New patch notes explain fixed continuity and IPC7 stop/reopen.

- [ ] Version0.8.1; full/headless/optimized/native/actual synthetic lifecycle and
  lint/packaging checks pass, docs/links and dependency notices remain accurate.
- [ ] One fresh final review, re-grade by user effect; one RED→GREEN fix pass and
  green suite for Important/Critical. Record reviewer limits and all rulings.
- [ ] Final CI/package checks, authorized merge and feature branch cleanup;
  publish prerelease and verify downloaded assets/checksums/source SHA/notes/AUR
  recipe plus downloaded AppImage synthetic smoke check. Archive ledger, remove
  only this plan scratch workspace and continue the existing1.0 quality goal.
