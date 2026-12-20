# USB microphone capture mixer controls

The existing PRO X 2 hardware controls read and set Linux ALSA's capture
gain and mute. The same standard mixer names appear on standalone USB
microphones, including the reported original Blue Yeti.
[Linux USB mixer implementation](https://linux.googlesource.com/linux/kernel/git/torvalds/linux/+/6ec91df8aff77e2e8fe3179c1f3fc15b43a40ba3/sound/usb/mixer.c) ·
[Blue Yeti control inventory](https://bbs.archlinux.org/viewtopic.php?id=264882) ·
[ALSA capture controls](https://wiki.alsa-project.org/wiki/SoundcardTesting).

Protocol 36 extends the capture mixer request to recognized USB headset,
earbud and microphone models. The adapter resolves the active USB path
from the observed HID or ALSA connection, checks that one associated card
exposes a single capture PCM, and confirms the character device identity.
A playback-only card on the same USB device does not claim capture.
Before and after any change the transaction rechecks the association and
rejects stale connection or mixer state. It enumerates the ALSA control IDs
and accepts unique `Mic Capture Volume` or `Capture Volume` and respective
switch names with valid readable/writable mono or stereo layouts. Gain and
mute can operate independently. Ambiguous mixer elements and capture cards
produce an explicit error. The displayed stereo gain is the rounded average
of the two observed channels. An explicit gain change sets both channels to
the selected driver step, and an explicit mute/unmute updates both switches.
A mixed switch state is displayed as partly muted. The request retains the
individual raw values and control metadata to reject a stale read even if
the two gain channels have the same average as before. The Apply action also remains available when unbalanced stereo channels
produce the requested average. A fixture with raw gain [0, 74] initially
displayed 50% but dropped the Apply click. The corrected workflow emits one
write and verifies [37, 37] without moving the slider. Each write checks
all returned channels. A rejected or delayed operation remains recoverable
through the existing refresh workflow.

The existing PRO X 2 receiver was read via the candidate service in an
isolated runtime with no session audio endpoint. Protocol 36 returned gain
100%, raw 74/74 and unmuted (switch 1). Read-only `amixer` reported the same
volume and capture switch. No mixer changes or audio capture were requested.
The original receiver readback and lifecycle details are in the
[PRO X 2 mixer record](2026-12-11-headset-microphone-mixer.md).

Eleven focused Rust tests pass, including the kernel ABI structure and ioctl
comparison, mono and stereo transactions, split availability, ambiguity,
wrong connection, stale channels and a readback mismatch. Generated sysfs
fixtures distinguish identical audio-only microphones and reject multiple
capture streams. The full library passed 655 tests with 11 explicitly
ignored; formatting and workspace Clippy passed.

Twelve native desktop flows completed 214 generated commands across X11 and
Weston Wayland. The 24-command capture mixer flow on each backend checked
same-average stereo equalization, Yeti levels, partial mute, a gain-only G FITS fixture, switching the
selected device while a gain edit remained uncommitted, and fresh readback
when returning to the Yeti. Each flow verified seven mixer requests (four
updates and three reads), retained the selected USB microphone association, and made no
hardware Apply, profile Save or physical write requests. The existing PRO X 2
mixer and queued adjustment workflows, standalone Yeti, G FITS audio and
Overview navigation passed on both backends. All private states were removed.
[Synthetic Yeti levels](../images/usb-microphone-levels/yeti-stereo-levels.png) ·
[Synthetic gain-only controls](../images/usb-microphone-levels/g-fits-gain-only.png).

Physical acceptance of additional headset, earbud and microphone models,
and physical write acceptance remain open. Unsupported capture layouts and
transport-specific gain controls remain outside this adapter's verification.
