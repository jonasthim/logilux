# Camera frame recovery implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans for continuous native execution. One focused independent review of the new diff follows verification.

**Goal:** Keep preview running through bounded transient error/empty buffers without weakening capture ownership.

**Architecture:** Retry inside CaptureEngine::next_frame using the same absolute deadline, with a 32-buffer consecutive budget. All consumed owned buffers are requeued before retry/return.

**Tech stack:** Existing Rust StreamIo, generated capture/helper fixtures and private native desktop QA.

**Spec:** [Frame recovery design](../specs/2026-12-10-camera-frame-recovery-design.md).

## Global constraints

- Original absolute frame deadline; maximum 32 consecutive discarded buffers.
- No decode/sequence increment for flagged or empty frames; unchanged hard bounds/ownership.
- No physical camera/audio/service/profile changes during validation.
- Keep both user stashes and runtime Task2 stash c5b4e9c627a6daa2dccc678717ee05c93d085bb7; runtime brancha88d659 remains separate.
- Save/Apply/live camera interaction is separate unfinished work; full 1.0 stays active.

## Review focus

- Recovery must requeue exactly once before another dequeue, including cancellation.
- Repeated bad frames must not extend startup/live deadlines or spin indefinitely.
- An oversized flagged frame remains fatal before memory access.
- A good frame after losses publishes the next contiguous application sequence.
- A requeue error remains fatal and preserves cleanup ownership.

### Task 1: Bounded capture recovery and delivery

**Files:** modify `src/camera/capture.rs`, `tests/camera_capture.rs` and a focused
owned-helper fixture if needed; update README/parity/progress/desktop/acceptance
and release documentation for the actual delivered behavior.

**Interface:** unchanged `CaptureEngine::next_frame(deadline: Instant) -> Result<Option<RgbFrame>>`.

- [x] Add scripted recoverable/error/empty frame sequences, unchanged deadline recording and cancellation-on-requeue to the existing test IO.
- [x] Write `transient_flagged_and_empty_frames_requeue_until_a_valid_frame`, `consecutive_bad_frames_are_bounded_without_reading_payloads`, `recovery_cancellation_requeues_once_and_stops`, `oversized_flagged_frame_is_fatal` and `failed_requeue_does_not_retry`. Observe recovery fail against the current engine.
- [x] Implement the bounded loop, retaining all original fatal conditions and cleanup semantics.
- [x] Run capture/helper/decode/preview tests, full/headless suites and strict Clippy/fmt; run existing generated native preview flows on both private backends. Distinguish those results from the user's unverified hardware outcome.
- [x] Obtain one focused review of the new diff and address actionable findings with affected checks. Update docs in the same change; publish a point release after final/package/download gates and clean merged branches.
- [ ] Resume live camera controls and the AppImage runtime integration, preserving the full 1.0 objective.
