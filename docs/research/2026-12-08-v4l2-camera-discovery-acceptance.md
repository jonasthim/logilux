# Independent USB-video webcam discovery

## Report and root cause

A BRIO 4K Stream Edition, `046d:086b`, was visible to Google Meet on CachyOS but
missing from Logilux. The USB ID already maps to catalogue model `4kpro`. The
shipping0.8.2 discovery scans only `class/hidraw` and returns empty if that class
is absent. The local StreamCam's HID interface masked the missing video discovery.
The report is consistent with this defect; the remote physical BRIO has not been
inspected by this development environment.

## Implementation

Enumerate `class/video4linux` independently, resolve each video interface's USB
ancestor and group all nodes of one physical USB unit. Add known catalogue cameras
and uncatalogued Logitech USB-video devices with truthful generic controls status.
Unrelated vendors and known non-camera catalogue models are not claimed. A shared
physical USB ancestor joins HID/video entries, retaining a unique existing HID ID
and its interface. A new video-only camera uses its unique USB serial or a sysfs
USB topology identity when serials are absent, zero or duplicated. Duplicate HID
serials also use topology without borrowing another unit's HID interface.

The control resolver shares these identities, uses exact IDs rather than suffix
matching, retains per-node QUERYCAP/device_caps capture filtering and refuses
zero or multiple usable capture nodes. Discovery does not open a video device;
metadata enumeration and explicit control reads never start video streaming.
No dependencies, IPC7 or profile schema5 change. Topology identities change when
a camera moves to a different USB port; ambiguous serials can change the selected
identity when another same-serial unit is connected/disconnected.

## Verification

- Initial RED: video-only BRIO, two video-only units and unknown Logitech video
  all returned zero devices in0.8.2. Existing HID/video fixture already passed.
- Resolver RED: a no-serial discovered camera could not resolve its capture node;
  a fabricated prefixed ID was accepted by suffix matching.
- Duplicate HID/video serial RED: two physical units collapsed into one entry.
- GREEN: twelve discovery integration tests and three scripted resolver tests,
  including capture-vs-metadata, inaccessible nodes and ambiguity rejection.
- Full/headless checks, strict Clippy/fmt, final review, hosted package checks and
  downloaded release acceptance: pending.

All new hardware scenarios are synthetic sysfs/scripted probes. No physical BRIO
acceptance, camera recording, preview acceptance or full vendor parity is claimed.
