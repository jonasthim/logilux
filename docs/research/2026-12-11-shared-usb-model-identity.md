# Shared USB model identity

The pinned catalogue has seven USB IDs assigned to multiple models. Four
are shared across mice or keyboards. The other three list racing bases and
accessories. Discovery previously assigned the first catalogue model for
each ID, which made identification depend on catalogue order.

USB captures distinguish the PRO Racing Wheel and RS50 base by the
physical USB product name. The PRO Racing Wheel reports `046d:c268` or
`046d:c272`. The RS50 base has been observed as `046d:c276` in native
mode and `046d:c272` in PRO compatibility mode.
[Pinned capture analysis, sections 1 and 5.1](https://github.com/mescon/logitech-trueforce-linux-driver/blob/3a1fceb63722a904cd95e203891f14fc07decb54/docs/PROTOCOL_SPECIFICATION.md#51-g-pro-pid-feature-set-rs50-in-compat-mode-and-real-g-pro)

The Xbox RS50 also uses `046d:c276` in PC mode, with the product name
`RS50 Base for PC`. A generated fixture verifies identification and
steering-range readback for that exact combination.
[Pinned driver hardware evidence](https://github.com/mescon/logitech-trueforce-linux-driver/blob/3a1fceb63722a904cd95e203891f14fc07decb54/udev/73-logitech-xbox-modeswitch.rules#L19-L22)

Discovery only uses these exact product names from a USB parent whose
vendor and product IDs match the HID device. The result must also be a
candidate for that USB ID in the catalogue. When a shared ID remains
ambiguous, Logilux keeps the Linux-reported device name and marks the
catalogue model unconfirmed. The same device connection remains available
for supported probes.

The generated sysfs cases cover the observed product names, the two wheel
models sharing `046d:c272`, missing descriptors, a near match, a different
USB parent's product ID, and a shared mouse/keyboard ID. The desktop
fixture passed on X11 and Weston Wayland. It checks the unconfirmed model
in Device and the resulting catalogue search after selecting a different
device type. The original catalogue scroll case also passed on both
backends. These desktop runs used synthetic inventory. Physical Logilux
verification on the two wheel models remains open.
