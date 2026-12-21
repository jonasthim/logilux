# Driver-advertised camera image processing

The Image page groups wide dynamic range, image stabilization and sensor HDR
by their standard V4L2 control IDs. The camera supplies switch values and HDR
menu options. Standard values use the same validated write, hardware readback
and reversible preview path as the other controls. The HDR fixture uses a
sparse menu to verify it preserves the available options. A camera with no
reported processing controls has no processing group.

The 21-command scenario passed on private X11 and Weston Wayland displays.
Each run changed the two switches and selected the advertised HDR mode,
confirmed the three fixture values, and used Discard to restore the prior
values while preview remained open. The ordinary and minimum-window preview
flows also passed on both backends.

The newer fixture checks each switch's displayed **On** or **Off** state
before editing, while previewing, and after Discard. It compares each label
with the synthetic control's returned value. The screenshot shows wide
dynamic range on while image stabilization is off.
On the connected StreamCam, a read-only inventory returned 17 controls.
It reported automatic white balance and continuous focus on and dynamic
exposure frame rate off. That check opened no preview and changed no setting.

The host StreamCam did not expose these three controls in that V4L2 inventory.
The desktop tests use synthetic controls and generated video.
[Linux V4L2 camera control reference](https://docs.kernel.org/userspace-api/media/v4l/ext-ctrls-camera.html).

## StreamCam stabilization extension

The extracted G HUB StreamCam definition lists a stabilization switch and
zoom limits that vary with stabilization and capture mode. The independent
StreamCam register measurements identify selector 7 on the Logitech Video Pipe
unit as a one-byte switch. The recorded `046d:0893` camera advertised the bit
and reported a 0–1 range with step 1. Its standard backlight compensation is also available as an Image control.
See the model-specific HDR mapping below. A physical HDR comparison remains open.
[StreamCam register measurements](https://github.com/petrochen/brioctl/blob/1641d4aa6a45b577d1153049f73ded556767f703/docs/registers.md#streamcam)
· [Recorded control snapshot](https://github.com/petrochen/brioctl/blob/1641d4aa6a45b577d1153049f73ded556767f703/tests/streamcam.snap).

The development build matches the StreamCam product ID, active video-control
interface, Video Pipe GUID and advertised selector. It verifies the selector's
length and range before exposing the switch. When the driver supplies the
standard stabilization control, Logilux uses it. Writes verify the reported
switch value. A reversible live edit also preserves an observable change in
writable zoom. Discard rechecks ownership of each value before restoring it.

CachyOS kernels 7.3.8 and 6.18.67 LTS toggled and restored the emulated StreamCam
switch through `uvcvideo` while preview remained open. They rejected a stale
write. A separate generated control path reported a zoom change from 350 to
180 and verified that the previous zoom could be restored after disabling
stabilization. This case advertised automatic updates to refresh the driver's
zoom cache. Synthetic X11 and Wayland runs kept preview open through the mode
change and verified that Discard restored both the previous mode and zoom.
Actual crop changes and zoom reporting on physical StreamCam firmware remain open.

## Standard backlight compensation as HDR

Independent measurements identify the standard UVC processing-unit backlight
compensation switch as HDR on StreamCam (`046d:0893`) and MX Brio (`046d:0944`).
The same pinned reference reports the mapping observed with Logi Tune on
Brio 500 (`046d:0943`). The previously recorded physical StreamCam control
inventory reports the corresponding Linux control, `0x0098091c`, as an integer
with range 0–1 and step 1. The source also lists other cameras with HDR in
Logi Tune; model-specific mapping evidence is still needed for those cameras.
[Independent register measurements and reports](https://github.com/petrochen/brioctl/blob/1641d4aa6a45b577d1153049f73ded556767f703/docs/registers.md#streamcam).

REA/Ghidra assembled two bounded slices from the pinned Windows agent and
confirmed six instructions in its backlight compensation read/write wrappers.
This corroborates the existence of the native UVC control path. The model
mapping above rests on the independent measurements and report.

Logilux describes that control as an HDR switch only for the three exact
USB model IDs when the driver reports compatible binary metadata. A separate
standard HDR or wide dynamic range control takes precedence. The V4L2 control
ID remains the same, preserving existing stored values and normal readback,
including flags, range, values and default. The software change uses the
existing connection-bound live camera operation. Physical HDR image comparison
against G HUB remains open.

The development workspace passed 1,334 tests (73 ignored integration
contracts), with strict Clippy and the native build. The HDR, standard image
processing and stabilization desktop cases passed on X11 and Wayland. The
HDR case verified immediate writes, Discard restoration, saving the new value
and restoring that saved baseline while the same preview remained active.

Two disposable guests using Linux Raw Gadget and V4L2 capture paths
(CachyOS 7.3.9-2 and 6.18.68-1 LTS) exposed the emulated StreamCam with the
standard binary backlight property. The ordinary-user service reported HDR,
verified 0 → 1 → 0, rejected a stale request, and kept the existing preview
running. In both guests the generated RGB mean was 119 → 151.5 → 119; the
fixture applied the simulated lighting change. Both observed exactly two
USB writes. The extracted Debian kernel lacked Raw Gadget and was not used
for this test. Additional generated USB products `046d:0943` and `046d:0944`
passed the same exact V4L2 write/read/restore test on CachyOS 7.3.9-2. The
otherwise identical simulated `046d:086b` retained the regular Backlight
Compensation name and integer kind. No physical camera was attached to these
guests.
