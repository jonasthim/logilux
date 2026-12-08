# Profile Switching Implementation Plan

> Execute inline with superpowers:executing-plans; one fresh final reviewer.

**Goal:** Switch profile editors safely without losing unsaved work.
**Architecture:** Desktop-owned transition state correlates save acknowledgements;
EditorState remains the authority for dirty/save reconciliation. Native egui modal
uses existing theme. Service, IPC and hardware adapters stay unchanged.
**Tech Stack:** Rust, egui/eframe, existing synthetic native UI fixture.
**Spec:** ../specs/2026-12-08-profile-switching.md

## Global Constraints

Keep profile schema4/IPC5. Existing active preview/state must be preserved.
No physical input/capture/settings changes during testing. Update behavior docs
and public screenshots together; retain explicit hardware/DSP limits.

## Review Focus

- Save failure/conflict never loses the edited profile.
- Unrelated, delayed or edited-in-flight acknowledgements never switch early.
- Deleted target never clears draft; same-profile click preserves edits.
- Modal keyboard, dismissal and window-close paths preserve work.
- Activating/applying a profile remains separate from editing selection.

### Task 1: Transition state and acknowledgement handling

- [x] Add failing desktop tests for normal/cancel/discard/save/error/race paths.
- [x] Implement focused profile-switch module and integrate worker responses.
- [x] Verify focused tests and full Rust suite; commit.

Interfaces: uses App.editor, pending requests and worker::Event; produces
switch_profile, resolve_profile_switch and save-result handlers for Task2.

### Task 2: Native dialog and documentation

- [x] Add modal and keyboard/close integration; native fixture acceptance checks.
- [x] Add docs policy and update README, feature ledger, desktop design,
  progress, contributor guidance and fresh screenshot.
- [x] Run fmt, Clippy, full tests, optimized build and synthetic GUI checks.

### Task 3: Review and merge

- [ ] One fresh whole-branch review; resolve important findings with regressions.
- [ ] Verify CI, merge under existing authorization, delete feature branches,
  and publish a 0.6.1 prerelease through the existing release action.
- [ ] Verify merged main and keep docs/acceptance record current.
