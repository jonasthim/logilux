# Physical StreamCam live controls in the 0.62.0 package preview

The checksum-verified GitHub package preview read 18 controls from one
physical Logitech StreamCam (`046d:0893`) on CachyOS kernel
`7.3.8-1-cachyos`. The app ran as the logged-in user with an isolated state
directory. The preview build used merge commit `66bfbae55b51`, whose tree
matches the merged 0.62.0 release source. The checked executable SHA-256 was
`3367debbd9fd345039d246fbcd16f373c244a4f312a6df94717e8731a722ac41`.
[Package preview](https://github.com/jonasthim/logilux/actions/runs/49744794592).

## Switch readback during preview

The live control request changed **Image stabilization** from Off to On on
the verified camera connection. A fresh driver read confirmed On. The
original Off value was then restored and verified. Separate V4L2 reads
confirmed the same zoom, pan and tilt throughout this test at the camera's
existing 4× zoom. Twelve decoded frames were received across the three
states in the same 1280 × 720 MJPEG preview. Stop released the camera and
restored its original 640 × 480 YUYV format and 30 fps.

## Measured live brightness

In a second preview, the app changed brightness from 128 to 160 and
restored 128. The control response and fresh read agreed in each state.
The same preview delivered 41 frames and kept its format through both
writes. An independent reader drained the stream while the control service
handled the writes. For each state, it skipped five frames and averaged
luma from six subsequent decoded RGB frames.

| State | Brightness readback | Mean luma (0–255) |
|---|---:|---:|
| Original | 128 | 139.06 |
| Adjusted | 160 | 162.03 |
| Restored | 128 | 139.41 |

The second preview also released its file and restored the original format
and rate. Frame payloads were discarded in memory. The test saved only
numeric results and used a temporary service without the user's profiles.

The measurements verify live brightness and stabilization switch readback
on this camera and capture format. Physical stabilization crop, automatic
zoom changes on other settings or firmware, and the broader camera matrix
remain open.

## Repeat on the stable publication build

The stable package-validation artifact reports source commit `4ca52aa3`.
Its executable SHA-256 is
`507bede08293b70d5fca8569e68cb97cd4c77146b272f90e9431e4ca232a1e90`.
The stable and preview executables have different checksums, so the two
physical checks were repeated with the stable build.

The stabilization switch read back Off, On and Off through the same 720p
preview, with 42 decoded frames received. The separate brightness check
again read 128, 160 and 128. Mean luma was 139.17, 163.14 and 139.93. Both
runs restored the original controls during capture and the original format
and rate after Stop. The checks saved no frames.
[Stable package workflow](https://github.com/jonasthim/logilux/actions/runs/49749061391).
