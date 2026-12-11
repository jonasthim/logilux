# Steering range changes

In the wheel's Device page, **New range** and **Apply range** appear when
the Linux driver exposes one writable range attribute for the observed
connection. They use the bounds for that driver and model. This changes
the live driver setting. Profiles continue to store the fields covered by
their existing schema. G PRO and RS50 use the currently selected desktop
mode. Onboard mode keeps the panel read-only, and Logilux leaves the mode
and slot selection alone. [Wheel drivers](2026-12-11-wheel-driver-coverage.md)
· [Linux LG4FF ABI](https://github.com/torvalds/linux/blob/v6.18/Documentation/ABI/testing/sysfs-driver-hid-logitech-lg4ff)
· [Direct-drive ABI](https://github.com/mescon/logitech-trueforce-linux-driver/blob/3a1fceb63722a904cd95e203891f14fc07decb54/docs/SYSFS_API.md#wheel_range)

Apply carries the latest observed connection and expected range. The
service rechecks the USB and HID identities, bound driver and range
attribute, then checks the exact requested value against the driver's
bounds. After a single write it reads the driver value on the same
connection. A stale selection needs a new observation. An uncertain
result calls for refresh before another attempt. The driver readback
does not measure the wheel's physical movement or force feedback.

The service owns one outstanding wheel write, including a write still
pending after the request deadline. Service upgrades account for active
adjustments. Kernel attribute permissions apply to the unprivileged user.

Generated tests cover an exact service round trip, mismatched bounds,
attribute replacement, competing measurements, mode preservation and
topology fencing. The X11 and Weston Wayland fixtures both sent one
adjustment after pressing Apply, displayed the confirmed range and kept
another synthetic wheel read-only. Physical driver and wheel acceptance
for writes remains open.
