# Live camera brightness through the Linux UVC driver

The Logilux 0.54.0 candidate AppImage passed the same control and preview
checks on CachyOS kernels 7.3.8 and 6.18.67 LTS. The QA guest used Linux
`dummy_hcd`, USB Raw Gadget and `uvcvideo` to present a generated USB
camera with one standard brightness control. The guest exposed no host
USB devices and had no network. Logilux ran as the guest's ordinary user.
The camera emitted a generated 320 × 240 YUYV pattern and changed the mean
pixel level as the brightness control changed.

| Action | Brightness readback | Mean RGB level |
| --- | ---: | ---: |
| Initial preview | 0 | 119 |
| Change brightness | 32 | 156 |
| Restore the original value | 0 | 119 |

A single preview connection delivered all three states. The two successful
control writes used Logilux's service path for live camera edits. A request
with a stale current value was rejected while the picture stayed bright.
After the device disconnected and reattached, Logilux preserved the Gear
ID, refused a write that still named the old USB instance, and read
brightness 0 from the replacement. Both kernels also passed preview retry,
stale preview reservation rejection, and restoration from 30 fps preview
to the original 15 fps after Stop.

The packages matched all eight payload digests in the exact CI build
for preview commit `d010b43a34c63ab65023e57614d902a13f7683d7`. This was a
generated camera test through Linux's UVC driver. It does not measure a
physical sensor or the other camera controls.
[Candidate package run](https://github.com/jonasthim/logilux/actions/runs/49577170449).

The same generated control and preview checks passed with the
checksum-verified native build of the camera reconnect follow-up on
CachyOS 7.3.8. In that run the service also stopped an open preview
after observing a replaced USB instance while the driver still
delivered frames. [Camera reconnect follow-up](2026-12-15-camera-kernel-uvc.md).
