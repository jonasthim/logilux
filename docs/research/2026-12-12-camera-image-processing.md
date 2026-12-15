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

The host StreamCam did not expose these three controls in its V4L2 inventory.
The desktop tests use synthetic controls and generated video. Physical checks
on a camera that exposes the controls, and Logitech-specific HDR and
stabilization paths, remain open.
[Linux V4L2 camera control reference](https://docs.kernel.org/userspace-api/media/v4l/ext-ctrls-camera.html).
