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
physical USB ancestor joins HID/video entries, retaining a unique existing HID ID,
the descriptor-scored control interface and its HID++ metadata. A new video-only camera uses its unique USB serial or a sysfs
USB topology identity when serials are absent, zero or duplicated. Duplicate HID
serials also use topology without borrowing another unit's HID interface.

Discovery returns an internal authoritative ID-to-USB-ancestor map. Identity allocation
checks HID-only and video cameras together, including cross-source collisions. The
control resolver binds the selected ID to that physical ancestor before checking
node accessibility, so an inaccessible camera cannot fall back to another unit.
It retains per-node QUERYCAP/device_caps capture filtering and refuses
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
- GREEN: fourteen discovery integration tests and four scripted resolver tests,
  including capture-vs-metadata, inaccessible nodes and ambiguity rejection.
- The single final review found two Important issues: mixed HID/video serials
  could target another accessible unit or overwrite its entry; joining video
  discarded the descriptor-scored HID winner and address. Both have observed
  RED→GREEN regressions, including a HID-only reserved identity and an inaccessible
  selected camera. No Critical or Minor findings.
- Final local310 full-feature /225 headless Rust tests, strict Clippy/fmt and
  optimized build pass. The11-command synthetic BRIO desktop flow passes on X11
  with no HID path, two explicit control reads (including940×640), zero writes and
  owned-session cleanup. The same flow passes on private Weston Wayland and is
  retained in tests/brio_camera_ui.py and CI, with failure artifacts. Its first
  local Wayland run exceeded the existing15-second startup/first-frame bound
  before any fixture request; the unchanged-source retry passed. This startup
  observation is retained, and clean hosted native checks remain a delivery gate.
  Hosted package checks and downloaded release acceptance
  remain pending.

All new hardware scenarios are synthetic sysfs/scripted probes. No physical BRIO
acceptance, camera recording, preview acceptance or full vendor parity is claimed.
