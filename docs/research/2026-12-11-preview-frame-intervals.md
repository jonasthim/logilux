# Camera preview frame intervals

V4L2 reports seconds per frame as a fraction. The preview negotiates a bounded
pixel format and size first, then enumerates intervals for the format the
driver actually accepted. It prefers the interval closest to 30 fps. For
discrete rates equally far from that target, it chooses the slower one.
Continuous ranges clamp the target to the endpoints. Stepwise ranges compare
the two legal steps around the target with exact rational arithmetic.

When interval enumeration is unavailable, the preview keeps the rate chosen
by the driver after format negotiation. A driver reporting adjustable
intervals must provide a valid starting rate before preview changes the
format. Normal cleanup releases the buffers, restores the original format
and then restores the saved adjustable interval. The driver can report
an equivalent fraction, such as 2/48 for 1/24. A different rate is reported as
a restoration failure and the original interval stays available for retry.

Read-only queries on the connected StreamCam returned 30 fps as the highest
advertised 1280×720 MJPEG rate and 10 fps as the highest 1280×720 YUYV rate.
The current format reported 640×480 YUYV at 30 fps. The query did not start
streaming or change settings. The generated kernel fixture exercises
discrete and ranged negotiation, the driver fallback, malformed metadata,
the enumeration bound, and restoration after success or failure. The
private X11 and Wayland desktop fixtures each passed 84 generated-video
commands across ordinary preview, compact controls and recovery. Each run
released every capture lease. Physical streaming and restoration with this
build are still pending.

[Linux frame interval enumeration](https://docs.kernel.org/userspace-api/media/v4l/vidioc-enum-frameintervals.html)
and [Linux streaming parameters](https://docs.kernel.org/userspace-api/media/v4l/vidioc-g-parm.html)
describe the driver interfaces.
