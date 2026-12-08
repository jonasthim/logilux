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
physical USB ancestor joins HID/video entries, retaining the descriptor-scored
control interface and its HID++ metadata. All physical USB cameras use an ID
combining USB topology with their serial when available. Camera IDs therefore
remain stable across another same-serial unit's attach/disconnect events.

Discovery returns an internal authoritative ID-to-USB-ancestor map. Identity allocation
checks HID-only and video cameras together, including cross-source collisions. The
control resolver binds the selected ID to that physical ancestor before checking
node accessibility, so an inaccessible camera cannot fall back to another unit.
It retains per-node QUERYCAP/device_caps capture filtering and refuses
zero or multiple usable capture nodes. Discovery does not open a video device;
metadata enumeration and explicit control reads never start video streaming.
No dependencies, IPC7 or profile schema5 change. Moving a camera to a different
USB port changes its identity. Camera IDs change from earlier development builds;
old profile data remains readable, but camera preferences must be entered and
saved again for the new ID. There is no automatic migration. Non-camera identity
and active microphone streams are unchanged.

## Verification

- Initial RED: video-only BRIO, two video-only units and unknown Logitech video
  all returned zero devices in0.8.2. Existing HID/video fixture already passed.
- Resolver RED: a no-serial discovered camera could not resolve its capture node;
  a fabricated prefixed ID was accepted by suffix matching.
- Duplicate HID/video serial RED: two physical units collapsed into one entry.
- GREEN: fifteen discovery integration tests and four scripted resolver tests,
  including capture-vs-metadata, inaccessible nodes and ambiguity rejection.
- The single final review found two Important issues: mixed HID/video serials
  could target another accessible unit or overwrite its entry; joining video
  discarded the descriptor-scored HID winner and address. Both have observed
  RED→GREEN regressions, including a HID-only reserved identity and an inaccessible
  selected camera. No Critical or Minor findings.
- A later automatic review exposed identity transfer on hot-plug: A with HID and
  B without HID sharing serialS could exchange the retained serial ID. The attach/
  disconnect regression failed before consistently using location-plus-serial
  IDs; both HID and mixed-interface variants now pass.
- Prior local310 full-feature /225 headless Rust tests, strict Clippy/fmt and
  optimized build pass. The11-command synthetic BRIO desktop flow passes on X11
  with no HID path, two explicit control reads (including940×640), zero writes and
  owned-session cleanup. The same flow passes on private Weston Wayland and is
  retained in tests/brio_camera_ui.py and CI, with failure artifacts. Its first
  local Wayland run exceeded the existing15-second startup/first-frame bound
  before any fixture request; the unchanged-source retry passed. This startup
  observation is retained, and clean hosted native checks remain a delivery gate.
  Prior push CI and clean package checks passed; the matching PR run timed out
  waiting5s for Xvfb before the application launched. Its artifact contains only
  nonfatal XKB warnings, no application requests and successful cleanup.
- A deliberately5.2s-delayed display start reproduced the CI startup failure.
  The harness now polls for a complete display announcement for at most15s,
  rejects child exit/EOF/malformed output and bounds partial announcements.
  Slow-start and incomplete-announcement cleanup have focused regressions.
  Final311 full-feature /226 headless Rust tests, strict Clippy/fmt, optimized
  build, packaging2, native-session5 and Actionlint pass. The11-command BRIO flow
  passes both X11 and private Weston Wayland on the final source, with2reads,
  zero writes/capture and successful cleanup for each. Hosted CI and downloaded
  release acceptance completed below.

All new hardware scenarios are synthetic sysfs/scripted probes. No physical BRIO
acceptance, camera recording, preview acceptance or full vendor parity is claimed.

## Delivered0.8.3

PR11 merged at c429f44ba95676546459d6bf57da7b46e7a6bf09. Required PR Rust CI
48128794659 and package48128794704 passed. The merged tree exactly matches the
verified branch tree. Feature branch deleted locally/remotely and pruned.
Release48131030883 published v0.8.3 with nine assets. Every downloaded asset's
size/digest/manifest hash, frozen source, authored notes, tag and AUR portable
checksum match. Published notes and assets remain immutable.

The downloaded AppImage passes the11-command BRIO/no-HID flow on X11 and private
Weston Wayland, with two reads including940px input, zero writes/capture and clean
session teardown per run. Its actual read-only inventory finds one StreamCam
and one headset; the new camera identity resolves17 actual StreamCam controls.
These metadata reads do not start a camera stream or prove physical BRIO support.
Remote BRIO/CachyOS confirmation has been requested and remains pending.

Upgrades require closing all old windows and stopping the existing daemon before
launching the new build. IPC7 alone cannot distinguish the older0.8.2 discovery
implementation. The installed real microphone stream was not stopped during
release acceptance. Prerelease AUR recipe is included; AUR registry publication
is separate and was not claimed. Existing AppStream/Node-action build warnings
are retained for packaging polish before1.0.

The user-prioritized headphone EQ workflow follows this fix. Preview's committed
design/plan and uncommitted codec milestone are preserved in its feature branch
and named stash; no preview functionality is claimed by this release.
