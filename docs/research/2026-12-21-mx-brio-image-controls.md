# MX Brio image controls

## Reference behavior

The installed G HUB definition for `brio_700` (`046d:0944`) declares tint,
vibrance, color-temperature compensation and exposure compensation. The
first and third use a range of 0–100; vibrance and exposure compensation
use 0–255. All have a unit step. The independent physical MX Brio
measurement and snapshot identify the matching Video Pipe extension
selectors and one-byte values. The reported camera firmware is 1.1.394.
[Register measurements](https://github.com/petrochen/brioctl/blob/1641d4aa6a45b577d1153049f73ded556767f703/docs/registers.md#videopipe-unit-10) ·
[Measured snapshot](https://github.com/petrochen/brioctl/blob/1641d4aa6a45b577d1153049f73ded556767f703/tests/mxbrio-1.1.394.snap).

| Control | Video Pipe selector | Range | Reported default |
| --- | ---: | ---: | ---: |
| Tint | 18 | 0–100 | 50 |
| Exposure compensation | 19 | 0–255 | 128 |
| Vibrance | 20 | 0–255 | 128 |
| White balance warmth | 21 | 0–100 | 50 |

REA/Ghidra traced eight native read and write wrappers and the registered
control lookup in the retained reference executable. All 30 instruction
inspections succeeded. The wrappers pass a one-byte value through the
registered-control helpers at `0x1425b8110` and `0x1425b86f0`.
Their internal keys are 2 (tint), 3 (vibrance), 4 (exposure compensation)
and 5 (white balance compensation). The helpers look up the control record
using its key. These keys describe the native registration mechanism; the
wire selectors above come from the independently measured USB snapshot.

| Native getter key load | REA evidence ID |
| --- | --- |
| `0x1425bba2a`, tint | `ev_cd80e918cd69c8a21f2133f848963ff2aa59be1e0aab2411d5dff184a7ac8a8c` |
| `0x1425b9f4a`, exposure compensation | `ev_8feab317d01ab697c75bd94330b27d5293e4c14b7d2ccf16e02bfc0b5fe763b5` |
| `0x1425bbc8a`, vibrance | `ev_ab4249d624d19140b8e85b0afd885ef1b058b0ebef75001912c3e71c983773c8` |
| `0x1425bbeea`, white balance compensation | `ev_5c9b646122aa145055c6065cfdf36ef4ac3092daec2b8494874e60a1f5841c28` |

The native executable SHA-256 is
`fee879d9c091fd0d585e68dbb1b044ec9c35d3805b7e82978eda33cfa4bac9fc`.
The independently published snapshot SHA-256 is
`b8c19bd72b5b52f79d4daa49e42ae654f64e42c7b4d4bb3657d547e6466c0a9e`.
No vendor binary or raw register dump is part of the project source.

## Linux implementation

The camera helper now discovers the field-of-view selector and four numeric
controls independently for the exact MX Brio product ID. It uses the active
USB configuration and selected video-control interface, matches the expected
GUID, and checks the advertised control bitmap across all bytes. Each numerical
control must return the expected one-byte length, minimum, maximum and unit
step. The current value, write permission, automatic-mode and default flags
come from the device. Reserved profile IDs for the new controls cannot fall
back to a standard V4L2 write if their extension is unavailable.

The Image page uses the existing sliders in Image, Exposure and White balance and
focus. Live edits, Save, saved-profile Apply and Discard use the
same connection-bound readback workflow as the other image controls. The
field-of-view menu and standard stabilization precedence retain their
existing paths. The four measured extension controls are confined to
`046d:0944`; the MX Brio 705 definition declares corresponding controls, but
its wire layout still needs confirmation.

## Generated kernel verification

CachyOS 7.3.9-2 and 6.18.68-1-cachyos-lts guests used an emulated MX Brio
USB device through the ordinary Linux `uvcvideo` driver and the unprivileged
Logilux service. Each valid fixture exposed five Video Pipe controls. The test
changed the four numeric values independently, rejected out-of-range and
stale requests, then restored each original value. The generated endpoint
logged exactly eight writes for the four image controls. The field-of-view
menu and standard HDR also changed and restored, with the preview retained.

An initial valid guest did not consume preview frames between the sequence of
control requests and lost its preview reader. The revised fixture consumed
frames after each adjustment. Both kernels then completed the same control
sequence while retaining the preview. The invalid-layout variants advertised
an incompatible tint length, a read-only exposure compensation, an incorrect
vibrance maximum and omitted the warmth selector. The helper exposed only the
readable, read-only exposure compensation from that group and rejected all
four attempted writes. Both invalid-layout guests made zero image-control
writes. This verifies the actual Linux transport and readback with generated
values. Physical color and exposure response, and the behavior of other
firmware versions, remain open.

The desktop regression on X11 and Weston Wayland exercised all four sliders,
Discard to the initial snapshot, saving an edited Tint value and Discard to
the saved baseline. Both flows completed 70 commands and 68 requests in total
with no errors, physical writes or retained private state. The workspace passed
1,342 tests (73 ignored integration contracts), strict Clippy and both native
and headless builds. [Synthetic Image screenshot](../images/mx-brio-image-controls.png).
