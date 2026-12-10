# Transient camera-buffer recovery acceptance

Published 0.12.1 addresses a reported StreamCam retry failure. The old message
“Camera returned an invalid or damaged frame” combines three conditions: a
driver error flag, zero payload bytes or bytes exceeding the mapped buffer.
The user's screenshot does not identify which condition occurred. No physical
camera was opened during implementation, and hardware acceptance remains open.

## Source-grounded correction

The kernel's [buffer contract](https://docs.kernel.org/userspace-api/media/v4l/buffer.html)
allows a successfully dequeued error-flagged buffer to be reused. CaptureEngine
now requeues flagged/empty buffers within their owned mapping bounds and continues
with the caller's unchanged absolute deadline. It stops after 32 consecutive
discarded buffers. Discarded payloads are never decoded or published, and do not
consume application sequence numbers.

Oversized metadata and unowned indices remain fatal. Decode, dequeue and requeue
errors remain fatal; cancellation returns the owned buffer before stopping.
Normal teardown/unmapping/release and configuration restoration are unchanged.
This is bounded recovery, not an unconditional restart or acceptance of corrupt
pixels. Repeated losses still produce an error.

## Observed regression and component checks

Before implementation, three regressions fail against the existing engine:
transient flagged/empty recovery, the bounded consecutive-run behavior and budget
reset after valid frames. The first and third return the user's exact old error;
the bounded test observes one dequeue rather than 32. Eleven preservation tests
pass at that point. After the correction all 14 capture tests pass.

The new cases verify:

- Flagged and empty buffers are each requeued before the next dequeue; only the
  valid payload is read and sequence 1 is published, followed by sequence 2.
- All retries receive the exact original deadline. Thirty-two consecutive bad
  buffers stop without reading payloads; 31 losses before a valid frame succeed,
  and that budget resets for the next valid frame.
- Cancellation during requeue returns no frame, with only one dequeue/requeue.
- An oversized flagged buffer fails immediately before payload access.
- A failed requeue is propagated without another attempt.

An owned helper-child fixture then supplies startup losses and a later live loss.
It publishes two valid RGB frames with contiguous sequence numbers, acknowledges
Stop only after off/unmap/release and exits successfully. This integration case
passes after the independently observed component regression; it was not run as
a separate before-fix negative control.

Logs: `target/webcam-preview-release-build/camera-frame-{red,green,helper-green}.log`.
Full Rust checks pass: 612 tests, with 33 explicitly ignored external cases.
Headless checks pass: 479 tests/33 ignored. Strict all-target/all-feature Clippy,
formatting and the final all-feature desktop rebuild pass. All nine generated native desktop flows pass on both private X11 and Wayland
backends: 18 flows/338 commands, no fixture errors, no physical writes and cleaned
private state. Each preview ends with zero active captures. The focused new-diff review found no Critical or Important issues and independently
reran all 14 capture tests plus the helper case. It noted a deferred test-only
improvement: give the helper Stop-reply loop an absolute deadline, because repeated
valid frames could otherwise keep that particular test waiting. The parity status
was corrected to distinguish completed local checks from pending delivery. Final
hosted Rust/package gates pass, and the stable release plus all nine downloads
match the frozen source, notes and hashes. The downloaded AppImage passes all
22 generated desktop flows/450 commands across private X11/Wayland;
see [published delivery](2026-12-10-0.12.1-release-acceptance.md).

## Separate live-control issue

`src/desktop/camera.rs` currently changes only the profile draft when a slider
moves. Hardware writes happen through saved-revision Apply. This explains why
an unsaved edit alone cannot change the image, and explicit Apply is now user-confirmed on the StreamCam. Making camera adjustments live remains open;
the frame-recovery correction does not claim to implement that interaction.

## User-reported StreamCam acceptance

After the 0.12.1 update advice, the user confirms repeated preview Stop/Start works
and camera settings change the picture after explicit Apply. This report covers
one StreamCam and that workflow; it does not identify the original driver flag or
prove every format/control. The requested next interaction is immediate live
preview while editing, with Discard restoring the camera's prior values.
