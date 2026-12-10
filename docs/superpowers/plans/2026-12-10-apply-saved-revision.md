# Saved-revision Apply implementation plan

> **For agentic workers:** Use superpowers:executing-plans to implement this plan task-by-task.

**Goal:** Apply exactly the saved revision selected by the user, preserving newer work.

**Architecture:** Bind ApplyDevice and its response to profile/device/revision.
Reject stale intent before resolving devices; accept completion only in matching
desktop context. Reuse the store conflict model and existing worker lifecycle.

**Tech Stack:** Rust, serde IPC, SQLite, egui, private native QA.

**Spec:** [Apply design](../specs/2026-12-10-apply-saved-revision.md).

## Global constraints

- No physical hardware writes, camera capture, host service/audio/default changes.
- Pre-1.0 breaking IPC is allowed; bump package/IPC together, no old-build migrations.
- Update docs with behavior; preserve published 0.10.0 notes/assets/tag.
- Existing feature scope and partial-apply reporting remain intact.

## Review focus

- Stale intent must fail before discovery, including missing per-device settings.
- Missing expected revision must not silently deserialize as a current request.
- Delayed replies must not clear a newer saved revision or unsaved draft.
- Wrong profile, revision or device replies must not confirm an operation.
- Matching current completion must still clear pending state; partial failures remain pending.

### Task 1: Enforce and verify saved-revision Apply

**Files:** src/protocol.rs, src/service.rs, src/desktop/{mod,shell,device_controls,device_results}.rs,
existing desktop reply fixtures, tests/service.rs, tests/native_ui.py, Cargo.toml/lock,
README.md, docs/parity.md, docs/progress.md, docs/1.0-readiness.md, new release notes.

**Interfaces:** ApplyDevice gains required expected_revision:u64. Applied response
contains profile_id:Uuid, revision:u64 and the unchanged ApplyReport.

- [x] Add failing private service stale/missing revision tests and delayed desktop completion tests.
- [x] Observe behavioral failures against the original implementation.
- [x] Implement service check, bound response, existing callers and desktop validation/pending rules.
- [x] Cover wrong response context, newer saved/dirty draft, current success and partial failure.
- [x] Update versions, synthetic native fixtures and documentation; verify real native Apply behavior using fixtures only.
- [x] Run affected/full/headless/fmt/Clippy/package gates, review, merge/cleanup and continue full 1.0.

Delivery: PR18 merged05e5db2, both feature branches removed, final-head/main CI
passed,0.11.0 published by workflow48461127820. All9 actual downloads,475 source
files and20 downloaded desktop flows/350 commands verified; see the
[release acceptance](../../research/2026-12-10-0.11.0-release-acceptance.md).
This iteration is complete; physical/adapter/remaining DSP and full1.0 gates stay open.
