# Verify the PRO X 2 receiver connection for headset commands

Logilux captures the current receiver identity during Linux HID discovery.
The service checks that identity before opening the receiver, after taking the
HID command lock and before returning a result. It clears queued reports before
sending a command. Battery, sidetone, sleep timer, onboard EQ and installed
firmware use the same guarded receiver access. Settings Apply and headset
reads share a six-second deadline per operation. Firmware reads retain their
three-second deadline.

The cached battery value includes the observed receiver connection. A snapshot
clears it on disconnection or replacement, even when the new receiver has the
same device ID and hidraw path. Automatic discovery can then repopulate the
battery from a fresh read.

A temporary sysfs and file-backed HID fixture verified that commands time out
behind a held lock and reject a reused interface without sending a report.
One test replaces the receiver while a command waits for the lock. Another
replaces it after a scripted response and checks that the result is discarded.
A separate service fixture verified that a replacement at the same path and
ID removes the old battery value. Read-only hardware checks on the connected
PRO X 2 read battery, sidetone and sleep and returned one Bootloader 0.02
entry for both components. The change used no physical settings writes.
[Installed firmware evidence](2026-12-11-firmware-inventory.md).
