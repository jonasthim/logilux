# StreamCam preview and restoration on Logilux 0.23.0

Three previews passed on a physical Logitech StreamCam (`046d:0893`) under
CachyOS, kernel `7.3.8-1-cachyos`. The check ran the exact application
extracted from the [published 0.23.0 AppImage](https://github.com/jonasthim/logilux/releases/tag/v0.23.0),
whose executable SHA-256 was
`b9ef3929973ad3e09af4a90e452294d616a19f1c18fabf275a251ff5c7f80ff5`.

Before each session, `fuser` found no open camera file descriptor. The
published app started an isolated user service with a temporary state path
and no access to the regular audio session. The client requested a preview
for the discovered StreamCam ID, authenticated the private preview socket
against that service, and verified the session ID, dimensions, and sequence
of five frames per session. Frame bytes were discarded as they arrived.

| State | Driver format | Reported frame interval |
|---|---|---|
| Before each session | 640 × 480 YUYV | 1/30 s |
| During each preview | 1280 × 720 MJPEG | 1/30 s |
| After Stop or client disconnect | 640 × 480 YUYV | 1/30 s |

The first decoded frames reached the client in 520 ms and 486 ms after
subscription. Stop was acknowledged in 225 ms and 256 ms, respectively.
After both Stop acknowledgements the service cleared its preview reservation,
`fuser` confirmed the camera had been released, and `v4l2-ctl --get-fmt-video
--get-parm` matched the pre-session output. In the third session the first
frame arrived in 478 ms. The client closed its socket without sending Stop,
and the service cleared the reservation within 276 ms. The camera had no
remaining file holder and the V4L2 snapshot matched the original. Both private
service runs exited cleanly.
No images or camera settings were saved.

This verifies repeat preview, normal Stop and client disconnect on this model
and Linux driver.
Broader device and driver coverage, restoring a different frame interval,
and physically unplugging during preview remain open. The user separately
confirmed StreamCam live-slider and Discard behavior in 0.13.0. [User-reported control checks](2026-12-10-camera-footer-stability.md).
