# BRIO field of view

Logilux looks up the Logitech field-of-view extension for USB models
`046d:085e`, `046d:086b`, `046d:0943`, `046d:0946`, `046d:0919`, and `046d:0944`.
It checks the active USB configuration and video-control interface, matches the
extension GUID and selector, then queries its length on the open V4L2 descriptor.
The BRIO 4K Stream Edition reported on CachyOS uses `046d:086b`.
[Published Logitech control map in cameractrls](https://github.com/soyersoyer/cameractrls/blob/6f388257ac21a0e91b143ad11cb2457036fa2c27/cameractrls.py#L1364-L1381)
· [Linux UVC query ABI](https://docs.kernel.org/userspace-api/media/drivers/uvcvideo.html)

The extension uses a one-byte selector. Logilux translates documented wire
values 0, 1, and 2 into 90°, 78°, and 65°. Profiles save the angle in degrees.
Live adjustment reuses the camera connection and expected-current checks, and
both live and saved writes verify the result by reading the camera. The existing
menu omits unavailable defaults and honors driver read-only or inactive flags.

All 95 camera-related Rust tests and strict library Clippy passed. The
26-command synthetic flow passed on X11 and Weston Wayland. It opens the
three-angle menu on a video-only BRIO fixture, changes 78° to 65°, and verifies
that Discard restores 78°. Both changes use the fixture camera. Physical BRIO
writes and resulting framing remain to be verified.

The Ubuntu 24.04 container also passed the 26-command flow with the DEB from
PR #44's package preview before merging the 0.23.0 base. The downloaded DEB
matched the preview's checksum and the build receipt named the PR test tree.
The fixture performed two synthetic camera adjustments and cleaned up its
private state. [Package preview](https://github.com/jonasthim/logilux/actions/runs/48880996817).

The later [camera coverage check](2026-12-12-camera-image-processing.md#additional-brio-and-reach-model-coverage)
adds MX Brio 705 (`046d:091d`) based on its recovered device definition and
independently reported model mapping. Generated USB fixtures on two CachyOS
kernels verify discovery, 78° → 65° → 78°, stale-write rejection and the exact
extension writes during a live preview. Physical framing remains open.
