# Installed firmware versions

Direct receiver reads share the firmware operation's total deadline.
The receive timeout is bounded by the remaining operation time and a
reply arriving outside that time is rejected.

The Device page and `logilux firmware DEVICE_ID` use the selected live HID
connection. HID++2 reports Device Information through discovered feature
0x0003. The entity count and individual entity replies supply application,
bootloader and hardware revision values. A receiver child requires a stable
unit identity, checked before and after the read. The service revalidates the
HID interface against the discovery observation.

The PRO X 2 LIGHTSPEED uses Centurion Device Information 0x0100. Read the
USB receiver directly and the headset through its bridge. Return any
successful component with a separate issue for the other. The operation has
a three-second deadline. Feature versions below 6 get one unindexed
firmware query. Newer versions get a bounded series of indexed queries
that stops on a duplicate entity.

On the connected PRO X 2 (USB 046d:0af7), the independent direct getter
returned `01 02 00 02 00` for each queried receiver index. The app returned
one receiver bootloader entity, version 0.02. The powered-off headset
returned a bridge rejection, translated by the app to an offline headset
message. Both reads used discovery and getters. The application version of a
powered headset and broader HID++ hardware acceptance remain open.

The host's fwupd 2.1.10 did not list the PRO X 2 or StreamCam. Firmware
availability, flashing and recovery need separate verification. G HUB
documents LIGHTSPEED mouse and keyboard receiver pairing. Pairing needs
receiver-specific command and replacement validation.

References

- [Logitech HID++2 feature catalogue](https://github.com/Logitech/cpg-docs/blob/master/hidpp20/README.rst)
- [HID++ Device Information feature specification](https://www.lekensteyn.nl/files/logitech/x0003_deviceinfo.html)
- [Solaar Centurion component queries](https://github.com/pwr-Solaar/Solaar/blob/master/lib/logitech_receiver/centurion.py)
- [fwupd command reference](https://github.com/fwupd/fwupd/blob/main/src/fwupdmgr.md)
- [Logitech G HUB Device Pairing Tool](https://support.logi.com/hc/en-gb/articles/4410826049303-Using-the-Device-Pairing-Tool-in-G-HUB)

Private X11 and Weston Wayland fixtures each completed 12 commands. Both
verified an automatic firmware read, a failed refresh, successful retry and
zero settings writes. The desktop image uses fixture data.

## Powered PRO X 2 and version-specific requests

The pinned G HUB 2026.8.1032159 agent has SHA-256
`fee879d9c091fd0d585e68dbb1b044ec9c35d3805b7e82978eda33cfa4bac9fc`.
The firmware getter at image-relative address `0x1dd95c0` sends function
1 with an empty payload for Device Information versions below 6 and
adds the entity selector at version 6. The version comparison and payload
construction appear at `0x1dd97c0` through `0x1dd9823`.

The physical PRO X 2 receiver and powered headset both advertised version 5
of Device Information. The scoped comparison received `01 02 00 02 00`
from each with an empty payload or explicit entity zero. The revised Rust
CLI reported a single Bootloader 0.02 entry for each component with no issues.
Generated tests assert one unindexed request at version 5 and distinct
indexed requests with duplicate detection at version 6. Application
firmware version, update delivery and recovery remain open.
