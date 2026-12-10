# Stable camera footer implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans inline, using the standing native workflow.

**Goal:** Stop footer flashing/movement during live camera drags without losing Save, Discard or saved-revision Apply safety.

**Architecture:** Keep button dimensions constant across enabled states; gate camera saving on a real drag as well as queued/in-flight writes. Preserve existing camera history, validation and protocol behavior.

**Tech Stack:** Rust, egui, Python private native QA, existing Xvfb/Weston wrappers.

**Spec:** [Design](../specs/2026-12-10-camera-footer-stability-design.md).

## Global constraints

- No physical camera/audio/device or host service/policy changes for QA.
- No IPC/schema change, new feature or compatibility migration.
- Keep runtime PR26 review/integration separate; no second runtime review.
- Unpublished 0.13.1 delivery waits for this fix and accurate authored notes.
- Inline native implementation; one independent whole-UI-branch review and one tested correction pass.

## Review focus

- A stationary held slider after the last reply must not briefly allow saving.
- Save's own mouse press must not be mistaken for an active camera drag.
- Paused/delayed writes remain unsaveable after pointer release until confirmed.
- Dirty/pending/no-profile camera state must not enable hardware Apply.
- X11/Wayland and minimum-width geometry must remain stable; Discard/errors still work.

## Task 1: Stable footer interaction, rendering and delivery

**Files:** `src/desktop/shell.rs`, `src/desktop/mod.rs`, focused helper only if needed; `tests/native_ui.py`, `tests/camera_live_ui.py`, `tests/camera_live_acceptance.py`; README, parity, desktop design, progress, focused acceptance, synthetic screenshots and unpublished release notes.

**Interfaces:** Consume existing camera busy/history state and egui drag state. Preserve Request::SaveProfile, ApplyDevice and camera restoration contracts; no new IPC.

- [x] Add failing rendering/interaction regression for stable Apply bounds and Save eligibility during a stationary held camera drag; demonstrate failure before product edits.
- [x] Implement the minimal scoped save gate and dimensionally stable footer controls; run the regression green. Save clicks after release must still produce exactly one confirmed revision; Ctrl+S while dragging must produce none.
- [x] Add/run a native held-drag case with generated video on X11 and Wayland, including queued/settled captures, release/save, subsequent edit and Discard. Check unchanged Apply guards and minimum-size layout.
- [x] Run affected Rust/desktop tests, formatting/Clippy and relevant existing camera Save/Discard/error cases; update user-facing docs and synthetic screenshots. Record the separate 0.13.0 StreamCam user confirmation accurately.
- [x] Obtain one fresh UI-scope review, correct actionable findings with regressions, inspect final CI/package gates, merge and clean branches. Publish final 0.13.1 through Actions and verify actual downloads/runtime/core desktop behavior; document remaining full-1.0 boundaries.


One fresh UI-scope review of 7727c96..88b6a0b finds no Critical/Important or
actionable Minor findings. Root verification resolves its container-local
build-log path, repeats the read-only formatting check and authenticates the
old-image probe input. Other declined scope stays explicit in the acceptance
record. No second UI/runtime review. Final hosted and delivery gates remain.

Delivery completes through stable workflow 48589839209 and all nine actual
downloads. The released image passes four core/footer flows / 82 commands plus
runtime ownership/boundary checks. The [release receipt](../../research/2026-12-10-0.13.1-release-acceptance.md) records remaining physical/audio/full-1.0 limits.
