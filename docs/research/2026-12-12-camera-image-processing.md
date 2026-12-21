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

## Additional BRIO and Reach model coverage

The recovered G HUB device definitions for `4kpro` (046d:086b), `brio`
(046d:085e), `brio_501` (046d:0946), `brio_505` (046d:0919), `brio_705`
(046d:091d) and `reach` (046d:0948) declare a manual HDR control with binary
values. The MX Brio 705 definition also declares field-of-view angles 65°,
78° and 90°. These are model-specific declarations from the installed
reference software. The existing REA/Ghidra trace of the native agent's
backlight compensation wrappers and the independent report of Logi Tune's
model mappings support the existing standard UVC control route. The report's
additional-model mappings are reported, rather than measurements on those
individual physical cameras.
[Independent model mapping and provenance](https://github.com/petrochen/brioctl/blob/1641d4aa6a45b577d1153049f73ded556767f703/docs/registers.md#experimental-models).

The development build now describes the binary backlight property as HDR on
these six models in addition to the three originally supported. The same
metadata, separate-standard-HDR precedence and readback checks still apply.
C920 models, C930n/s and the other catalogue cameras without the recovered
HDR declaration keep their ordinary driver control. The MX Brio 705 uses the
existing Video Pipe field-of-view control when its active USB interface
advertises the correct GUID, selector and one-byte reply. The mode value
must match one of the known angles; read and write permissions are checked
and every adjustment uses the same connection-bound readback path.

The generated USB camera fixture ran each additional HDR product and a
negative C920 product (`046d:082d`) through UVC and the ordinary-user service
on CachyOS 7.3.9-2. The six additional products exposed HDR; the C920 kept
Backlight Compensation. Each test verified 0 → 1 → 0, rejected a stale
write and retained the live preview. The generated RGB means were 119 →
151.5 → 119, with two writes observed in each case. The MX Brio 705 also
reported the three field-of-view choices, changed 78° to 65°, rejected a
stale edit, and restored 78° with exactly two additional wire writes. The
BRIO 4K Stream Edition and MX Brio 705 repeated these checks on Linux
6.18.68-1-cachyos-lts. All nine guests exited successfully. These are
emulated USB devices with generated frames. Actual optical HDR or framing
behavior on the additional camera models remains to be verified.

The BRIO 4K Stream Edition and original StreamCam HDR desktop scenarios
passed on X11 and Weston Wayland. All four flows completed 96 commands
and 62 requests, including live preview, verified writes, Save and Discard
restoration. Their private state was removed, with zero physical writes.
[BRIO HDR screenshot](../images/brio-hdr.png).

The reference device-definition file digests are retained for reproducibility:

| Definition file | SHA-256 |
| --- | --- |
| `devices_0002.json` | `d6bd3c12481481787f649bf4e070b307a525f25f05c48216f30e5f8fd0684621` |
| `devices_0017.json` | `a65395d1dd2cea4de289197483879a924c8be167a3dc2f5e14cb8a274ffdb2f8` |
| `devices_0031.json` | `3bf607129033b5db5ae28e2a3d27e2336ce9db3fabe3f372803d030329ad3daf` |
| `devices_0043.json` | `ea2edd66d11748a1ca8118a8161d71293211b3239f2eb802b4d50c87320fc7c2` |
