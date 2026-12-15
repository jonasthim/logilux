# Camera unplug during preview

The V4L2 core returns `ENODEV` to ioctls on a removed video device, including
one whose descriptor is still open. Closing that descriptor allows the
driver to finish releasing its resources. [Linux V4L2 device cleanup](https://docs.kernel.org/driver-api/media/v4l2-dev.html#video-device-cleanup) · [V4L2 ioctl implementation](https://github.com/torvalds/linux/blob/master/drivers/media/v4l2-core/v4l2-dev.c).

The development preview helper treats `ENODEV` on the owned descriptor as a
disconnect. It releases the old driver's buffer reservation and drops the
saved configuration for that connection. It also unmaps its userspace buffers.
Capture reports a disconnect if a read loses the device. Stop can finish after
local resources are released. Other cleanup errors still propagate. A connected
camera still requires the driver to confirm restoration of the format and frame
interval.

The native driver fixture opened a generated capture engine with file-backed
buffer mappings. Before this change, removing the device during stream stop
failed cleanup with `ENODEV`. The corrected fixture removes the device during
dequeue, stream stop, buffer release, format restoration and interval
restoration. It verifies that local cleanup succeeds and each removed driver
receives no further ioctl attempts. The original restoration and failure
tests also pass.

The generated desktop recovery flow shows frames, ends the preview with the
disconnect message and verifies that Retry opens a new session. It also checks
that navigating away and removing the device from inventory clean up the
replacement session. The screenshot uses generated video and a synthetic
camera. Physical unplug and replug during capture remain open.
