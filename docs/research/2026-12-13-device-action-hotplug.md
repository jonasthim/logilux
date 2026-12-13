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
