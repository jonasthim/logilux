# Busy camera preview

V4L2 gives the file handle that allocates streaming buffers ownership.
An unrelated file handle trying to set a format can get `EBUSY`. The
first rejected format change has no rollback to perform. A later
busy failure can arrive after a previous negotiation changed the format,
so the helper still retains that rollback.
[Linux V4L2 format ioctl](https://docs.kernel.org/userspace-api/media/v4l/vidioc-g-fmt.html) ·
[V4L2 stream ownership](https://docs.kernel.org/userspace-api/media/v4l/open.html#multiple-opens).

With a physical StreamCam (`046d:0893`), a temporary handle allocated a
V4L2 buffer without queueing it or starting a stream. The downloaded
0.38.0 AppImage helper attempted preview and reported both “Device or
resource busy” and “capture cleanup pending”. Releasing the temporary
handle left the original format and frame interval intact. Neither
process captured a frame.

Scripted native tests reproduce the extra format and timing writes on
0.38.0's code path. They verify that the candidate avoids both writes
after the first busy rejection, succeeds on retry, and preserves the
restoration owed by a previously accepted format change.

With the revised helper, the physical test returned “Camera is busy” and
the retry instruction without a cleanup error. The original format and
interval matched the pre-test values. Both file handles closed and the
helper sent one terminal error packet with no image data.

Camera-specific unit and integration tests passed 88 cases. The native
X11 and Wayland recovery flows displayed the busy message and confirmed
that retry could show generated frames. The compact-controls flow still
exercised the generic error and retry path on both desktops.

## Busy before the first frame

The original busy handling covered format changes. The same driver error
can also reach the preview during device open, buffer allocation or
stream startup. A scripted selected camera preserves the busy result
when no usable node opens and still lets preview use a verified accessible
capture node. Scripted native ioctl tests verify that Logilux leaves
unowned buffers alone after denied allocation, and stops and releases
its own buffers after denied stream start. Both restore the original
format and frame interval after successful cleanup. These added checks
use generated fixtures.

All 62 camera unit tests and 17 helper integration cases passed. The
helper sent an error packet with the retry instruction before any frame
when its factory reported a busy open. The 38-command generated preview
recovery flow passed on X11 and Wayland with six leases closed on each.
No camera hardware was opened for these added checks.

## Keyboard retry

With the busy-camera candidate before the focus change, pressing Enter
after the error did not send a second preview request in either private
desktop session. The preview action now keeps keyboard focus through
Start, Retry and Stop. The generated recovery flow retried with Enter.
The core flow stopped a live preview with Space. Recovery, core and
compact controls passed all 95 commands on each of X11 and Wayland.

The hosted compact preview screenshots show the focused Stop control with
the correct label. The fixture now targets the label inside the outline.
On both X11 and Wayland, the corrected ten-command flow opens preview
without a profile and stops it through that pointer target.

## Physical StreamCam contention and 24 fps restoration

The checked 0.63.0 GitHub package preview used source
`ac7b6215a11bc6471761687e7fa1f71faed017ec`. Its source tree matched the
merged release commit `cbaf198e5aef8a207af2441b0b883587e7785e1e`.
The AppImage SHA-256 was
`db811074150e3f6991266bd809dcdf57e40ff33cd34736ae89991433f92b68f7`.
The extracted executable SHA-256 was
`ec78c519977c9a24f958745b3c7ecf31995dbb39c3efd952d442718e95729a2d`.
The test used one physical StreamCam (`046d:0893`) on CachyOS kernel
`7.3.8-1-cachyos`, an isolated service as the logged-in user and the
normal preview protocol.
[Package preview](https://github.com/jonasthim/logilux/actions/runs/49770704891).

| Check | Observed result |
|---|---|
| Preview while an independent V4L2 client streamed at 640 × 360 YUYV with a configured 24 fps | Logilux reported “Camera is busy” before a preview frame. The first client completed all 168 frames and kept its format and interval. |
| Retry and explicit Stop | Preview delivered six decoded frames at 1280 × 720 MJPEG, with a configured 30 fps. Stop acknowledged and returned the camera to 640 × 360 YUYV at 24 fps. |
| Second retry and preview client disconnect | Preview delivered six frames at the same format. Closing the preview client released the camera and restored 640 × 360 YUYV at 24 fps. |
| Cleanup | The test restored the initial 640 × 480 YUYV format and 30 fps. Both video nodes were idle. |

Fourteen setting readbacks, including the automatic mode switches and the
manual geometry settings, matched the initial reads. Gain, white balance
temperature and focus position varied during normal automatic operation.
The independent client streamed to `/dev/null`, and the preview client
discarded decoded frames in memory. The test sent no camera-control writes.
The readback rates are configured V4L2 frame intervals. Physical USB
unplug, frame corruption recovery on this camera and other models remain open.

## Keep an active physical preview during a service upgrade

The checksum-verified public 0.62.0 and 0.63.0 AppImages ran as the logged-in
user with a temporary state directory and isolated audio environment. The
older service streamed 1280 × 720 frames from the physical StreamCam.
An ordinary profile request from the newer AppImage named the active
preview and retained the old daemon. The subscriber then received a
further frame on the same connection.

An explicit Stop from the newer AppImage ended the older service and
the subscriber received its terminal Stop packet while continuing to
drain the stream. The camera returned to its original format and
interval. The successor loaded the same saved profile, rejected an
attempted downgrade, and opened and stopped another preview on the
same camera. Both preview clients discarded frames in memory.
[0.62.0 public build](https://github.com/jonasthim/logilux/releases/tag/v0.62.0) ·
[0.63.0 public build](https://github.com/jonasthim/logilux/releases/tag/v0.63.0).
