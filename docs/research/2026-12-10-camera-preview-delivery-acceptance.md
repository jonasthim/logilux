# Camera preview local delivery checkpoint

Date: 2026-12-10. Product source is `b2f37448ddad6557d80e1c65dda19ce64fd55125`,
0.10.0/IPC10/schema5. This supplements the [desktop acceptance](2026-12-10-camera-preview-ui-acceptance.md).
These are local candidate results, not a publication receipt. The final review,
complete distribution matrix, exact-head CI and downloaded release acceptance
remain required at this checkpoint.

## Build and packaged desktop

Both executables build offline in the existing Ubuntu22.04 image
`04bd28610da4abbe56b74ae8b704ba43daac8f67e0c0f4d76549150e4b3a09b3`,
using Rust/Cargo1.98.1 and that distribution's PipeWire headers/libraries. All 28
optimized high-pass/native-limiter/character cases pass. ELF version inspection
finds maximum required glibc2.35 for the app and2.34 for the audio helper.
The older candidate cache was copied using Btrfs reflinks into a separate build
directory; older release/candidate files were not overwritten.

Debian, RPM, portable tar, AUR recipe and AppImage candidates are built under
`dist/webcam-preview-b2f3744`. The AppImage uses the checksum-verified official
tools already recorded in APPIMAGE_TOOLS.json. Candidate file sizes/digests and
the native result summaries are recorded in
`target/webcam-preview-local-candidate.json`; the build/package logs are
`target/webcam-preview-{release-build,package-build}.log`.

The actual candidate AppImage passes all six generated-video flows on both
private X11 and Weston/Pixman. This includes changing rendered pixels at both
sizes, late RPC opening no capture, error/retry, unread/empty controls, no profile,
Stop before first frame, disconnect and actual close/minimize. Exact ownership
counts and zero unrelated writes remain asserted. X11 evidence is separated under
`target/webcam-preview-local-appimage`; Wayland results use
`target/webcam-preview-ui-*-wayland` with the explicit packaged binary selected by
`target/webcam-preview-appimage-wayland.log`. Future runs can use `--out-root` to
retain separate artifact sets. These fixtures never open physical cameras.

## AppImage extraction lifetime

The private-state test first exits the original client, then locates the actual
daemon executable, audio sibling and retained camera-helper app descriptor. It
executes that exact pinned file with Stop before Hello and requires the complete
matching Stopped packet and zero exit status. It then verifies repeated client
access, clean service Stop and removal of the daemon's owned extraction.

This new check first fails against the immutable 0.9.0 AppImage because that
daemon lacks the camera-helper descriptor. The 0.10.0 candidate passes. An initial
standalone container invocation made the test PID1; the helper correctly refused
that absent-owner role. Re-running under a retained container shell passes, and
the test now rejects that unsuitable setup explicitly. The installed-package
matrix uses an ordinary QA user beneath its retained shell.

Logs: `target/webcam-preview-appimage-lifetime-owned-red.log` and
`target/webcam-preview-appimage-lifetime-final-green.log`. The exchange uses a
synthetic nonexistent device ID and no Hello, so no capture is opened. This is
extraction/file/helper acceptance, not physical video or driver acceptance.

## Remaining gates

The complete installation/removal/setup matrix on Ubuntu22.04/24.04, Fedora and
Arch is running in disposable containers. Exact-head GitHub CI, the one fresh
whole-feature review, final package publication and verification of all nine
downloaded assets remain open. Local candidates cannot substitute for those
published bytes. Physical StreamCam capture consent remains pending; no private
camera frames or host device-policy/profile/audio changes were made.
