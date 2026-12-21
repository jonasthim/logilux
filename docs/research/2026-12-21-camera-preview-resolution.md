# Webcam preview resolution selection

Recovered camera definitions list preview resolution choices. The Linux capture
path now enumerates the camera's supported single-planar MJPEG and YUYV sizes
without negotiating a capture mode. Continuous or stepwise size descriptors
contribute bounded representative choices within the driver ranges and steps.
The existing automatic mode remains available when inventory is unavailable.

An explicit choice is passed through IPC 62 to the owned preview helper. The
helper accepts only the requested dimensions, can try either supported pixel
format at those dimensions, and restores the original capture state when the
session ends. Selecting a different size during a live preview retires the
previous capture before requesting the new size. Selection is a private UI
preference scoped to the camera. It does not write a hardware profile. Display
frames remain bounded to 1920×1080 and preserve aspect ratio for higher capture
resolutions.

## Verification

- Twenty-two scripted native negotiation checks passed, including read-only
  inventory, exact size selection, range-step validation, driver-substituted
  size rejection, unsupported size rejection and cleanup.
- Two isolated QEMU guests with USB Raw Gadget and the stock `uvcvideo` driver
  on CachyOS 7.3.9-2 and 6.18.68-1 LTS advertised 320×240 and 640×360 YUYV.
  The actual service returned both sizes on the same connection as its control
  read, without changing the existing capture format. Each requested size
  produced three RGB frames of the expected byte length (230,400 and 691,200).
  The unsupported 800×600 selection returned an explicit error. The original
  format and rate were restored after each capture. Both guests exited 0.
- The private native X11 and Wayland desktop fixtures selected 320×240 and verified the
  rendered 4:3 image, then selected 640×360 during capture and verified the
  16:9 result. Navigation and reopening preserved the chosen size. Each
  capture lease was released. The screenshot uses generated video.
- Regression checks covered compact controls, read failures, no-profile preview,
  and independent Mirror and Grid preferences. The compact read-failure fixture
  scrolls the controls pane before asserting the error, so it remains visible
  after the preview toolbar grows. All ten flows completed 293 fixture commands
  and 162 service requests with no physical writes, active captures or retained
  private state.
- Workspace tests passed (1,353 passing and 73 ignored integration contracts).
  The two additional native regression tests passed in the final 22-test
  negotiation run. Strict Clippy and the desktop build passed.

The automatic rate policy selects an advertised rate near 30 fps. The
subsequent [frame-rate selection](2026-12-21-camera-preview-frame-rate.md)
adds exact user-selected intervals. Physical capture acceptance remains open.
