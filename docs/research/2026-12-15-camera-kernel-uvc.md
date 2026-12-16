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

## Busy camera and retry in the 0.56.0 candidate

The checksum-verified 0.56.0 GitHub CI executables passed the generated UVC
scenario in disposable CachyOS 7.3.8 and 6.18.67 LTS guests. An independent
V4L2 client held the camera open and recorded frames while Logilux opened
its preview. Logilux reported that the camera was busy and released its
preview reservation. The original client kept streaming with the same
driver format. After it exited, retry delivered 320 × 240 RGB frames.

During the fresh preview, brightness changed from 0 to 32 and back to 0.
The same preview stream delivered mean RGB levels of 119, 156 and 119.
Both guests also rejected stale control values and stale USB reservations,
ended the old preview after an observed USB instance change, and restored
the original 15 fps format after stopping a 30 fps preview.
[0.56.0 native CI build](https://github.com/jonasthim/logilux/actions/runs/49648284108).

## MJPEG interrupted frames and recovery

The same 0.56.0 native CI binaries (merge preview
`11926d4dcb329a48887b0c25ac18649ba4b04fbb`) ran on CachyOS kernels
`7.3.8-1-cachyos` and `6.18.67-1-cachyos-lts` using an emulated 320 × 240
MJPEG camera. Each kernel delivered four incomplete JPEGs in sequence through
`uvcvideo`. The open Logilux preview skipped them and displayed the next
complete image on the same connection. Its mean RGB value changed from 88
to 184 as the test pattern changed.

When incomplete frames continued, Logilux reported “Camera returned too many
damaged or empty frames,” released the preview reservation and restored the
driver to 15 fps. A fresh preview decoded complete frames and ran at 30 fps.
Explicit Stop restored 15 fps again. Both guests exited successfully.
The same check passed at 1280 × 720 with the end of each incomplete JPEG
cut off. The rendered mean RGB value changed from 83.7 to 179.7 on the same
session after the four incomplete frames. Sustained loss and the subsequent
retry restored the same 15 → 30 → 15 → 30 → 15 fps sequence. The camera
patterns and frame loss were generated entirely inside disposable guests.
Physical MJPEG recovery remains open.

## Saved camera Apply after re-enumeration

The check saved a brightness setting in a temporary profile, read the
camera's controls, and disconnected and reattached the generated UVC device
at the same port. Linux created a new connection while the device ID stayed
the same. An independent `v4l2-ctl` read measured brightness after each
request.

| Build | CachyOS kernel | Brightness before Apply, after the queued request, after a fresh Apply, and after restoration |
|---|---|---|
| Public 0.61.0 portable package | 7.3.8 | 0 → 32 → 0 after restoration. The queued Apply reached the replacement. |
| Candidate in [PR 362](https://github.com/jonasthim/logilux/pull/362) | 7.3.8 | 0 → 0 → 32 → 0 |
| Same candidate | 6.18.67 LTS | 0 → 0 → 32 → 0 |

Both candidate guests rejected the old connection before writing. A fresh
controls read returned a new connection. The saved Apply then wrote 32 and
verified it. Applying the temporary baseline restored 0 and verified it on
the same connection. The public baseline executable came from the
checksum-verified 0.61.0 portable archive. The candidate guests used the
debug-stripped executable built from the implementation in `0eb7522`.

A separate check used a physical StreamCam (`046d:0893`) on CachyOS 7.3.8.
The service read 18 controls and rejected both a missing connection and a
deliberately mismatched connection for a profile requesting brightness 129.
Independent driver reads returned the original value of 128. Applying a
profile that matched the existing brightness with the current connection
verified 128. The check used temporary state and requested no preview frames.
Physical unplug and replug remain open.
