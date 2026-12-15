# Wait for current devices before hardware actions

Apply on the Device, Headphones and Camera pages waits for the background
service to be connected, a completed inventory refresh and the selected
hardware to be present. The same device check applies to changing LIGHTSYNC
control mode. Saving a profile keeps its existing workflow.

The desktop worker treats changing lighting control mode and arming a button
macro as device writes. An already-queued connection change prevents either
request from reaching the service. When a connection change occurs during an
issued command, the worker retires the old reply and refreshes the inventory.
Stop playback remains available to cancel an armed macro and restore a button.

The lighting service uses the selected HID++ connection under the command
lock. It checks the observed interface before reading back settings and before
publishing the refreshed device state. If the interface changes after a write,
the operator can read the device again to confirm its current mode.

The worker fixture reproduced a queued lighting command reaching the service
before the correction. It now tests lighting and button macro commands both
while queued and while executing. A desktop model check verifies that Apply is
unavailable when inventory is stale, the service is unreachable, the device
is missing or the profile needs saving. The HID++ fixtures verify the command
and available readback. Physical lighting and button-macro acceptance remain
open.

## Restore the device-event subscription

Linux can report a lost netlink event as `ENOBUFS`. The udev iterator normally
returns the same end-of-iteration value for this error and for an empty queue.
The desktop checks the receive error, invalidates the previous device readings,
and attempts to subscribe again. If subscribing fails, the same worker keeps
polling inventory and retries the subscription at the status refresh interval.
The next successful subscription triggers a full inventory refresh.
[Linux netlink receive errors](https://man7.org/linux/man-pages/man7/netlink.7.html).

The worker fixtures inject a startup failure and a runtime socket interruption.
They verify that events on a recovered socket trigger discovery and that an
event during the recovery snapshot makes the worker request a new snapshot
before accepting adjustments. An already queued wheel adjustment is withheld,
and a microphone Stop request completes while the inventory is stale.

A separate check injected one `ENOBUFS` result at the libudev receive call
in the native desktop. The published 0.54.0 AppImage, verified against its
release digest, opened only the original subscription and continued polling.
The development app opened a second subscription on both X11 and Weston
Wayland. Each desktop verified automatic StreamCam control reads, a
disconnect and reconnect, and preservation of unsaved settings at 940 × 640.
The camera and service data were synthetic.
