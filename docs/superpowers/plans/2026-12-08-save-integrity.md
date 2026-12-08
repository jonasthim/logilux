# Save Integrity Implementation Plan

> Execute inline with superpowers:executing-plans, with one fresh final reviewer.

**Goal:** Existing saves never falsely clear edits or queue duplicate shortcuts.
**Architecture:** Confirm persisted snapshots at the view-model boundary; route
all macro save entry points through one desktop method. Preserve existing IPC.
**Tech Stack:** Rust, egui, SQLite, existing synthetic native fixture.
**Spec:** ../specs/2026-12-08-save-integrity.md

## Global Constraints

No unrelated features. No compatibility migration work. Preserve personal state
and running preview. No hardware writes or physical capture in automated QA.
Docs change with behavior. Existing schema normalization remains allowed.

## Review Focus

- Delayed acknowledgement for an older revision cannot rewind a newer editor.
- Missing/mismatched saved body cannot erase edits or claim success.
- Valid save while newer edits exist advances only their revision.
- Copy/profile-switch flows retain exact confirmation and source preservation.
- Save shortcut cannot write through a modal or while another operation is pending.

### Task 1: Confirm profile save results

**Files:** src/view_model.rs, src/desktop/mod.rs, src/desktop/profile_copy.rs,
tests/editor.rs; README.md, docs/parity.md, docs/progress.md.
**Interfaces:** confirmed_profile_save(&Profile, &Snapshot) -> bool, used by
EditorState::acknowledge_save -> bool and copy confirmation. Normalize only
schema/revision as Store::save_profile does; exact next revision required.

- [ ] Add failing editor regressions for changed body, unchanged/skipped revision,
  overflow and late old acknowledgements. Existing in-flight-edit test remains.
- [ ] Run `cargo test --locked --test editor`; expect new assertions to fail.
- [ ] Implement confirmation and gate desktop notices/pending-apply/restart flags;
  unconfirmed profile-switch save remains open with error.
- [ ] Run `cargo test --locked --all-features`; expect all tests pass, docs updated.
- [ ] Commit this independently testable correction.

### Task 2: Guard and confirm macro saves

**Files:** src/desktop/macro_save.rs (new), src/desktop/macros.rs,
src/desktop/mod.rs; README.md, docs/parity.md, docs/progress.md.
**Interfaces:** App::save_macro(), App::macro_saved(&MacroDefinition) -> bool.
Uses Snapshot macros already reconciled by receive; returns confirmation status.

- [ ] Add failing desktop tests: repeated/clean/modal saves send no extra writes;
  validation/worker failures retain edits; stale/missing/changed acknowledgements
  preserve content/revision; confirmed save keeps newer edits dirty and advances
  only matching revision; old responses do not rewind already newer drafts.
- [ ] Run focused macro_save tests; expect failures demonstrating current gaps.
- [ ] Implement guarded save and exact acknowledgement, wire button and shortcut.
- [ ] Run full suite; expect pass. Update existing-workflow documentation and commit.

### Task 3: Native regression and branch acceptance

**Files:** tests/save_integrity_ui.py (new), tests/native_ui.py,
.github/workflows/ci.yml, docs/research/2026-12-08-save-integrity-acceptance.md.
**Interfaces:** Extend synthetic fixture only for SaveMacro persistence; command
assertions count requests and verify unchanged existing macro/profile content.

- [ ] Add native sequence for create/edit/save macro, repeated Ctrl+S, failed save,
  newer edits and modal shortcut blocking; require exact expected save counts.
- [ ] Run native sequence at1280x800/940x640; expect assertions pass and no physical
  input/apply/capture requests. Run existing profile-switch/recovery sequences.
- [ ] Run full/headless tests, strict Clippy/fmt and relevant Python/Actionlint.
- [ ] Record evidence, commit, one fresh review, CI, merge and branch cleanup.
