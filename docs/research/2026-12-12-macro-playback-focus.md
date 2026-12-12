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
