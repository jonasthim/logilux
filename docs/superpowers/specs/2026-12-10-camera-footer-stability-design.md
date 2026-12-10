# Stable live-camera footer

The user confirms that StreamCam live slider changes and Discard restoration
work on 0.13.0, then reports that Apply blinks while dragging. A private native
probe of the actual published AppImage reproduces the neighboring Save button
alternating bright/disabled between live replies. Its two visual styles have
different widths, moving Apply and the dock boundary. Generated frames only;
no physical camera was opened.

Keep the current Save/Discard/Apply workflow. Save should become available once
an active camera control drag has ended and queued/in-flight writes have settled.
The footer's button geometry must be stable across pending/idle states. Actual
Save clicks after releasing a slider must still work; Ctrl+S must not commit an
intermediate value during a held drag. Discard must retain its existing verified
restoration and connection/error behavior. Explicit hardware Apply must remain
bound to a saved revision and must not run while a draft is dirty.

## Approach

Keep button dimensions constant and gate camera saving on an actual drag, rather
than delaying all saves with a timer or removing Apply. A timer would add latency
and fail on slow/held drags; removing Apply would remove the existing saved-profile
application workflow. This is a routine builder choice under the user's standing
native implementation/merge/release authorization, not a new product feature.

Use the existing egui interaction state where it accurately identifies control
drags; avoid a duplicate drag lifecycle unless observation shows it necessary.
Keep the gate scoped to the camera Image page, so other profile/macro workflows
retain their current behavior. No device protocol, IPC or schema change.

## Verification and delivery

A regression must fail on the published behavior: hold a camera slider after its
last write settles, verify Save cannot commit via Ctrl+S, release, save once, and
verify exact saved content. Rendered/native geometry checks must show Apply's
bounds remain fixed across queued, pending and settled camera edits. Repeat on
private X11 and Wayland with generated video. Existing camera Save/Discard and
failure/reconnect acceptance remain required.

Update README, parity, desktop design, progress and synthetic screenshots with
the correction, and record the scoped StreamCam user report without private
images or settings. Runtime PR26 remains separately reviewed; merge it after
its final gates, but defer unpublished 0.13.1 delivery until this UI correction is
verified. Update its still-unpublished notes to describe the final behavior.
