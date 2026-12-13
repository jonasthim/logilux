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
