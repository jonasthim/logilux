# BRIO Show Mode

## Reference

The installed G HUB model definitions for `brio_700`, `brio_705`, `brio_500`,
`brio_501` and `brio_505` declare a binary Show Mode in the webcam crop
capabilities. They declare a default of 1. The independent physical
MX Brio snapshot for firmware 1.1.394 reports Video Pipe unit 10, selector
13 (`0x0d`) with a one-byte value, read/write access, range 0–1, unit step,
and default 0. The independent Brio 500 probe also reports the selector
and the binary range. The reported driver default takes precedence over
the product definition.

The published MX Brio observations record an orientation event when the
camera tilts, followed about a second later by a 65° field of view and 100
zoom. Tilting back restored the preceding 78° and 115 zoom in that trial.
The camera firmware performs the framing adjustment. The current Linux
implementation exposes the enable switch and observes its consequences.
[Measurements and register description](https://github.com/petrochen/brioctl/blob/1641d4aa6a45b577d1153049f73ded556767f703/docs/registers.md#show-mode) ·
[Brio 500 probe](https://github.com/petrochen/brioctl/blob/1641d4aa6a45b577d1153049f73ded556767f703/docs/registers.md#experimental-models) ·
[MX Brio snapshot](https://github.com/petrochen/brioctl/blob/1641d4aa6a45b577d1153049f73ded556767f703/tests/mxbrio-1.1.394.snap).

The snapshot SHA-256 is
`b8c19bd72b5b52f79d4daa49e42ae654f64e42c7b4d4bb3657d547e6466c0a9e`.
The other declared models still require wire-layout confirmation.

## Linux behavior

The existing Video Pipe adapter exposes the reserved profile control
`0x10000006` only for MX Brio and Brio 500 and only after checking the
advertised GUID, bitmap and binary metadata. Live changes use an owned
camera helper and current-value readback, with a 1.1-second settling period
after a successful Show Mode write. The period follows the observed camera
framing delay and fits the existing two-second control execution budget in
the generated tests. The readback and history include field of view, zoom,
absolute pan and absolute tilt where applicable. A dependent manual value
without a stable readable baseline prevents the reversible mode change.
Saved profile application and restoration write Show Mode before manual
framing. A later external framing change invalidates ownership of the
foreground profile's affected group.

Physical firmware can still adjust framing later in response to orientation.
The settling period is an implementation choice based on the single published
measurement. Optical response and timing on physical Logilux-connected
cameras remain open.

## Generated verification

A RAM-only guest with an emulated USB video device used the kernel
`uvcvideo` driver and the unprivileged Logilux service. The endpoint scheduled
a framing update 900 ms after mode enable, from 78°/350 zoom to 65°/100.
The live control returned the changed framing, rejected a stale mode request,
and the restoration sequence returned the mode, angle and zoom to their
initial values while a subscriber continuously consumed generated preview
frames.

| Guest kernel | Product | Preview frames | Result |
| --- | --- | ---: | --- |
| 7.3.9-2-cachyos | MX Brio | 68 | Verified mode and compound Apply/restore |
| 7.3.9-2-cachyos | Brio 500 | 37 | Verified mode and restoration |
| 6.18.68-1-cachyos-lts | MX Brio | 70 | Verified mode and compound Apply/restore |

Both MX Brio compound trials saved and applied nine controls (Show Mode,
field of view, zoom, brightness, HDR and all four numeric Video Pipe controls)
and restored their original values. Each Apply completed in 1.182–1.184
seconds with nine verified settings and no errors or unavailable controls.
Each kernel trial completed with guest exit 0. The native X11 and Weston
Wayland fixtures separately exercised the actual desktop Discard path. Each
completed 23 commands (11 and 12 requests respectively) with four verified
synthetic writes, active preview through restoration and removed private
state. The workspace passed 1,346 tests (73 ignored integration contracts),
strict Clippy, and native and headless builds. After extending the layout
regression, all eight targeted extension tests also passed.
[Synthetic screenshot](../images/mx-brio-show-mode.png).

All camera transactions in these tests were generated in disposable fixtures.

## Framing updates after orientation changes

The visible Image page polls the existing read-only camera control request
every second when the last verified Show Mode value is enabled. The ordinary
30-second schedule resumes when Show Mode is off or the page is no longer
visible. The scheduler retains its single-flight ownership, connection epochs,
manual retry and failure backoff. Held sliders, queued or in-flight camera
edits and restoration take precedence over automatic reads. The current angle, zoom,
pan and tilt can update without a write, and the editor still retains any
user-entered draft. A conflicting observed value is shown beneath the edited
framing control.

The X11 and Weston Wayland fixtures began with Show Mode enabled, changed
the generated angle and zoom externally, and observed both values without
Refresh or a control write. After editing the angle to 90°, a second external
change set it to 78° and zoom to 205. The row showed the observed value while
retaining the draft at 90°. Discard rejected a stale restore, the fixture
kept the external framing, and preview remained active until Stop.
Leaving Image then produced no camera automatic reads in a 2.5-second
observation. Both runs completed 26 commands and 29 requests each, with one
verified synthetic write and one rejected restoration, zero physical writes,
no errors and private state removed. Both original Show Mode Discard fixtures
also passed with the faster scheduler.
[Current value screenshot](../images/mx-brio-show-mode-current.png).

Two scheduler regressions cover changing the cadence using the last
observation, normal scheduling of other devices, failure backoff, single
flight and reconnection epochs. A separate desktop scheduler test holds a
slider drag after its write has settled and confirms that the automatic read
waits for release. The combined workspace passed 1,348 tests (73 ignored
integration contracts) before the held-drag change; its new focused test and
strict Clippy subsequently passed. The final native build reran Show Mode
synchronization and the existing held-drag footer fixture on X11 and
Wayland (100 commands, 89 requests), all completed with clean private
state and zero physical writes.

The ordinary unprivileged service's automatic read path also passed with two
RAM-only UVC guests. After the initial generated crop, the camera firmware
fixture scheduled a distinct orientation change at 2.1 seconds to 90° and
175 zoom. Automatic reads saw four samples at the earlier 65°/100 framing
and then the new framing on the same connection. No control request caused
this second change. The Brio 500 on CachyOS 7.3.9-2 returned 51 preview frames
and the MX Brio on CachyOS 6.18.68-1 returned 85. Both restored the original
78°/350 camera settings and exited successfully; the MX Brio also repeated
the nine-control compound profile application. Actual camera orientation
and optical behavior still require physical validation.
