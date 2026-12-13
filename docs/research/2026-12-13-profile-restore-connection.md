# Automatic hardware profiles after a connection replacement

An opted-in linked profile applies supported HID++ mouse and keyboard
settings or a wheel steering range after focus settles. Restoring the desktop profile now
requires the same connection that took the override. HID++ also uses the
existing endpoint identity check. Steering range uses the identity of the
USB device, bound HID interface and range attribute from its driver readback.

The service holds the original identity through an inconclusive scan. It
compares the live connection again before sending a write. If the connection
has changed, it clears the old holds for that device. A linked profile that
is still active can apply its settings to the verified new connection on the
next automatic update.

The service test applied a 720° linked profile over a 540° fallback. A
replacement with the same discovery ID and an initial 680° demonstrated the
previous failure. It ended at 540° even though the earlier write belonged to
the old connection. The corrected test keeps the replacement at 680° when
focus is lost or the service shuts down. It exercises replacement before and
after a discovery scan, and replacement of the range file on the same HID
interface. It also checks that a new profile activation can apply 720° and
later restore 540° on that same connection. The existing wheel test verifies
that a pending restore survives a temporary read failure and succeeds when
the original attribute returns. The wheel regression also enables both
automatic profile options and verifies that a saved DPI difference for a
wheel cannot prevent steering range from applying.

A separate check ran the published 0.39.0 daemon and the corrected daemon
through their normal profile sockets and X11 focus monitors. An owned Xvfb
session supplied the focused-window changes, and a private sysfs tree supplied
the wheel. After focus left the linked app, the published daemon changed the
replacement from 680° to 540°. The corrected daemon kept it at 680°. A fresh
activation then applied 720° and restored 540° on that same replacement.
The corrected daemon also passed with both automatic profile switches enabled
and the linked profile carrying an unsupported DPI difference.

Physical reconnection across wheel models and receiver transports remains
open.
[Wheel profile workflow](2026-12-11-wheel-range-profiles.md).
