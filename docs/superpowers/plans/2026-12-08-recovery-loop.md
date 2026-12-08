# Recovery Loop Implementation Plan

> Execute inline with superpowers:executing-plans. Three cycles; one fresh final review.

**Goal:** Recover edited work and provide useful shareable support information.
**Architecture:** Pure Rust recovery/report helpers plus desktop request state.
Each cycle ends with focused tests, documentation and a commit. Existing service
SaveProfile semantics are reused unless a concrete need requires changing them.
**Tech Stack:** Rust, egui, serde_json, existing synthetic native fixture.
**Spec:** ../specs/2026-12-08-recovery-loop.md

## Global Constraints

Pre-1.0 schema/IPC changes are permitted; do not build compatibility machinery.
Do not reset user data, activate profiles or apply hardware during QA. Update docs
with each behavior change. Preserve published release notes and private preview.

## Review Focus

- Offline draft export must contain edited data and import beside the original.
- Size/validation failures leave drafts and any previous export unchanged.
- Failed/delayed copy acknowledgements never discard newer edits or overwrite sources.
- Diagnostics must omit sensitive free-form data and clearly label disconnected snapshots.
- Native controls work at 1280x800/940x640 and preserve saved-export semantics.

### Cycle 1: Offline draft backup

- [x] Failing pure helper and desktop tests: identity, content, validation/size,
  service-independent export and no profile mutation.
- [x] Implement recovery helpers and explicit Export draft copy UI/wording.
- [x] Focused tests, docs and commit.

### Cycle 2: Save edited copy

- [x] Failing request/ack tests: saved source unchanged, failures, duplicate clicks,
  changed-in-flight drafts, unrelated and missing saved acknowledgements.
- [x] Implement explicit Save copy and correlated response handling.
- [x] Focused tests, docs and commit.

### Cycle 3: Shareable diagnostics

- [x] Failing report tests: stable useful fields, redaction by construction,
  disconnected/stale state and bounded output.
- [x] Add Settings preview/copy dialog and native interaction acceptance.
- [x] Focused tests, docs, screenshots and commit.

### Integration

- [x] Full tests/lints/build and synthetic GUI acceptance; update version/notes.
- [ ] One fresh whole-branch review; resolve important issues and verify CI.
- [ ] Merge, remove feature branches, publish and verify assets.
