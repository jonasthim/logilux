# HID++ assignment reads through Linux hidraw

The published Logilux 0.25.0 daemon ran as UID 1000 in three RAM-only QEMU/KVM
Linux guests. A UHID transport exposed a small, emulated G502 X wired button
table with two known control IDs. The daemon found the input through normal
sysfs discovery, opened the actual guest hidraw device and read both controls
through the existing `AssignmentControls` request. `AssignmentReporting`
returned the correct control and its existing mapping after four synthetic
pressed-state notifications arrived ahead of the command reply.
[Logilux 0.25.0](https://github.com/jonasthim/logilux/releases/tag/v0.25.0)
· [Linux UHID protocol](https://docs.kernel.org/hid/uhid.html)
· [HID++ button reports](https://lekensteyn.nl/files/logitech/x1b04_specialkeysmsebuttons.html).

| Guest kernel | Button inventory and interleaved reply | Separate readers and removal |
|---|---|---|
| CachyOS 7.3.8 | Pass | Pass |
| CachyOS LTS 6.18.67 | Pass | Pass |
| Debian 13 6.12.117 | Pass | Pass |

On Debian, the fixture resolved generic HID and UHID against the kernel's
module index. Both depended on the same core HID module, which the fixture
loaded once before either consumer.

A separate test step opened two file descriptors for the same hidraw node.
Both received the five frames in order, including all four pressed-state
reports and the requested reply. Both woke on device removal. The guest had
no network, disks or host input devices attached. The fixture wrote no HID++
configuration commands and used no physical mouse.

This confirms the transport and read prerequisites for hardware triggers.
The current request path finishes its command while ignoring asynchronous
reports. Trigger execution still needs to track transitions between reported
held-control sets for the selected device and cancel a held action on release
or removal. Explicit, temporary diversion and restoration need their own
acceptance before enabling hardware-bound macros on physical devices.
[Repeat the guest verification](../../CONTRIBUTING.md#kernel-level-macro-playback).
