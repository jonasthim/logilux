# Recovery from damaged preview payloads

The capture engine already retries V4L2 buffers marked damaged and empty
buffers. An unflagged buffer can also contain an incomplete MJPEG image
or a truncated YUYV row. Before this change, the decoder rejected those
payloads and the preview stopped even when the next frame was valid.

The capture engine now returns the buffer to the driver and waits for the
next frame within the original time limit. Flagged, empty and undecodable
frames share the limit of 32 consecutive discards. Only a valid frame
advances the displayed sequence. The capture still ends immediately if
the driver returns an unknown buffer, bytes outside the mapping, or a
JPEG with dimensions that disagree with the negotiated layout. A failed
requeue or a decoder setup failure also ends capture.

The generated capture fixture feeds a valid image, a truncated payload
and another valid image through the same MJPEG and YUYV sessions. It checks
that the good images publish as sequences 1 and 2, the damaged buffer is
requeued and retries retain the deadline. The owned helper fixture feeds
truncated JPEGs before the first valid frame and during live capture. It
also verifies that sustained bad JPEGs yield an error and release the
camera buffers without publishing any pixels. The earlier StreamCam
report did not include driver metadata. These checks use generated frames
and leave physical driver acceptance open.

All 48 focused Rust tests and strict Clippy passed. The optimized desktop
build passed the core and recovery flows on private X11 and Wayland. All
104 desktop commands completed and both sessions ended with no active
capture. The first Wayland recovery attempt failed while Xvfb wrote its
temporary keymap. The same binary passed on a new private display.
[Earlier buffer recovery](2026-12-10-camera-frame-recovery-acceptance.md).

```sh
cargo test --locked --test camera_capture --test camera_decode --test camera_helper --test camera_frame
```

## Recover after an MJPEG resolution mismatch

A generated USB camera negotiated 1280 × 720 through Linux `uvcvideo`.
Once the preview was running, it delivered a complete JPEG at 320 × 240.
Both the checksum-verified 0.56.0 native CI build and the executable pair
from the release candidate AppImage ended the preview with “JPEG dimensions
do not match the negotiated camera format.” The guest had no physical camera
attached.
[0.56.0 native CI build](https://github.com/jonasthim/logilux/actions/runs/49648284108) ·
[0.56.0 package candidate](https://github.com/jonasthim/logilux/actions/runs/49648284162).

The development decoder skips a mismatched frame within its input bounds
before decompressing or allocating pixel output. The engine returns the
buffer to the driver and waits under the same deadline. A sustained
mismatch uses the existing consecutive-discard limit. Invalid negotiated
formats and resource failures still end capture. The capture test queues
a frame wider than the input limit ahead of a valid frame. It verifies
that capture requeues the oversized buffer once and reports the dimension
limit without dequeuing the valid frame.

The local build passed all 1,119 enabled workspace tests, including 50
capture, decoder, helper and frame tests. Strict Clippy passed.
Disposable CachyOS 7.3.8 and 6.18.67 LTS guests fed four 320 × 240 JPEGs
before the first 720p image and four more during the live preview. Both kept
the same connection and displayed the next valid image. Sustained mismatches
still reported the recovery error and restored 15 fps. Retrying delivered
720p frames at 30 fps. Stop then restored 15 fps again.
