# Camera reconnect through the Linux UVC driver

A disposable QEMU guest on CachyOS kernel 7.3.8 used the dummy USB controller
and Linux Raw Gadget to present a bulk UVC device with a generated 320×240
YUYV pattern. The guest loaded `uvcvideo` and exposed a real V4L2 capture node.
Logilux ran as an ordinary guest user. The guest received no host USB devices
or physical camera input. [Linux USB Gadget API](https://docs.kernel.org/driver-api/usb/gadget.html) ·
[Linux Raw Gadget interface](https://docs.kernel.org/next/usb/raw-gadget.html).

## Capture, disconnect and retry

The 0.54.0 release candidate and the follow-up worker both decoded generated
RGB frames through the native helper. Removing the USB gadget during a live
preview cleared the session and reported that the camera had disconnected.
Reattaching it preserved its Gear identity and a new preview delivered frames.
Setting the driver to 15 fps before preview produced a 30 fps preview. Stop
confirmed that capture ended and restored the original format and 15 fps.

Both builds also refused a preview reserved before a USB replacement when
the subscriber arrived after the replacement. A newly reserved preview
opened successfully.

## Detect a replacement while the driver still delivers frames

A separate check replaced the USB device-number reading inside the guest
while keeping the real V4L2 stream open. The client issued no camera controls
request. The 0.54.0 release candidate kept delivering frames. The follow-up
worker detected the changed instance, ended the old session with the
reconnect notice and restored the driver to 15 fps.

| GitHub build | Merge preview | Result when the USB instance reading changed |
|---|---|---|
| [0.54.0 release candidate](https://github.com/jonasthim/logilux/actions/runs/49577170437) | `d010b43a34c63ab65023e57614d902a13f7683d7` | Frames continued for the 1.3-second observation |
| [Preview worker follow-up](https://github.com/jonasthim/logilux/actions/runs/49573950596) | `0bd389383771212e1e7a7cb2c13910797faf06c0` | The stream ended and the service released the preview reservation |

Both native executable pairs matched their GitHub artifact checksums.
Physical unplug and replug on a supported Logitech camera remain open.
