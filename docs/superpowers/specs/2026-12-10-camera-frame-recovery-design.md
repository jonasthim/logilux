# Recover transient camera buffers

The user reports StreamCam preview working once, then Retry failing with
“Camera returned an invalid or damaged frame.” Current capture code returns that
error for a flagged buffer, an empty payload or a payload exceeding its mapping.
The screenshot does not distinguish those cases, so physical root cause remains
unproven. Separately, camera adjustments currently edit profile drafts and require
Save/Apply; live camera interaction remains requested work after this failure.

For successfully dequeued, owned buffers within mapping bounds, discard flagged
or empty payloads and requeue them. Continue within the caller's original absolute
deadline, stopping after 32 consecutive unusable buffers. Never decode discarded
payloads, increment published sequence for them or reset the deadline. A good
frame resets the consecutive run naturally by completing next_frame.

This follows the kernel's [recoverable error-buffer contract](https://docs.kernel.org/userspace-api/media/v4l/buffer.html).
Restarting the entire stream for every bad packet would repeatedly renegotiate
hardware and discard ownership unnecessarily. Do not retry unowned indices,
oversized metadata, changed mappings, decode failures, driver ioctl errors or
failed requeue. Preserve cancellation and existing teardown/restore behavior.

No protocol/profile changes, host camera access or physical acceptance claims.
Verify through scripted capture plus the existing owned helper/preview tests.
One focused review covers this new recovery diff, not the previously reviewed
whole preview implementation. Document and deliver the correction, then continue
the live-controls work and the full 1.0 goal. The AppImage runtime branch and its
Task2 stash remain intact and will resume afterward.
