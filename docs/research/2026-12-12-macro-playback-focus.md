# Manual macro playback and keyboard focus

**Run saved macro** now starts a three-second countdown. The user can switch
to the intended app or choose **Cancel start**. App logic evaluates the deadline
even when Logilux is occluded. It sends a request only when the root viewport
reports that it has lost keyboard focus. A dirty draft, changed saved revision,
profile change, window close or lost service connection cancels a queued start.
Automatic device reads wait until the countdown ends. **Stop playback** stays
available and clears the queued start while requesting that active playback stop.

The request includes the revision that was visible when the countdown began.
The daemon checks the saved macro before opening the input device. The CLI
continues to start immediately, using the current saved revision.

The native desktop fixture passed 16 commands each on private Openbox/X11
and Weston Wayland displays. It checked the countdown, expiry with Logilux
still focused, Cancel start, and one revision-scoped request after switching
focus. It used a private service fixture and made no physical input writes.
The Rust macro tests also checked unknown focus, changed revisions or profile,
window close and rejection of a stale revision by the actual service.
The updated screenshot comes from the packaged preview on a private X11
desktop. The flow verifies that Cancel start and Stop playback are both
visible during the countdown, then observes one revision-scoped Run after
the focus handoff.
[Countdown screenshot](../images/macro-playback-focus/countdown.png).

## An automatic read already in progress

The 0.61.0 implementation disables **Run saved macro** during an automatic
device read. The candidate accepts the click and starts the usual countdown.
If the read finishes in time, losing focus still allows one request for the
saved revision. If the read outlasts the countdown, the editor explains the
cancellation. The worker records when the read finished. A late reply cannot
send the expired request even if the desktop processes it before checking
the countdown.
The added Rust regression failed with 0.61.0's scheduling logic and passed
with the change. The 31-command fixture passed on both Openbox/X11 and
Weston/Wayland, including zero playback requests for the slow read and one
revision-scoped request after the fast read and focus change. The slow-read
fixture holds the reply through the deadline before checking the cancellation
message, so screenshot processing speed cannot determine when it checks.
[Cancellation screenshot](../images/macro-playback-focus/device-read-canceled.png).
