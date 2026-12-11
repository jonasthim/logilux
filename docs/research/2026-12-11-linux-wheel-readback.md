# Linux racing wheel readback

The G29, G920 and Xbox G923 Device page shows the current steering range
reported by the bound Linux driver. A G29 also shows the combined accelerator
and brake mode if the driver reports it. The panel reads settings and
**Refresh wheel** obtains a new device snapshot.

| Wheel | USB ID | Linux driver | Driver attributes |
|---|---|---|---|
| G29 | `046d:c24f` | `logitech` with LG4FF | `range` in 40–900°, optional `combine_pedals` |
| G920 | `046d:c262` | `logitech-hidpp-device` | `range` in 180–900° |
| Xbox G923 | `046d:c26e` | `logitech-hidpp-device` | `range` in 180–900° |

The Linux v6.18 HID ID table and driver bindings identify the supported USB
variants. The LG4FF range reader returns one unsigned value in degrees.
The HID++ driver uses the G920 force-feedback class for both the G920
and Xbox G923 and also reports one unsigned value. The independently
published LG4FF pedal ABI describes a combined accelerator and brake axis.
[HID IDs](https://github.com/torvalds/linux/blob/v6.18/drivers/hid/hid-ids.h),
[LG4FF implementation](https://github.com/torvalds/linux/blob/v6.18/drivers/hid/hid-lg4ff.c),
[HID++ implementation](https://github.com/torvalds/linux/blob/v6.18/drivers/hid/hid-logitech-hidpp.c),
[LG4FF sysfs ABI](https://github.com/torvalds/linux/blob/v6.18/Documentation/ABI/testing/sysfs-driver-hid-logitech-lg4ff).

Readback uses USB HID identities from the same discovery scan. The read
checks the canonical driver binding and the same HID and USB directories
before and after the attributes are read. It checks all matching endpoints
to find the correct interface of a composite wheel. Conflicting readings
yield an unavailable state. Invalid ranges, unsupported variants and stale
connections yield no settings. The ABI is readable by ordinary users.

The synthetic fixtures cover separate units with the same reported serial,
composite HID interfaces, malformed and symlinked attributes, a wrong driver
binding with the correct basename, conflicting readings, and replacement at
the same USB port and HID node. A real private service socket returns the
observed value, rereads a changed value and removes the reading after
detachment. The native desktop fixture passed 13 commands on each of
X11 and Wayland, covering independent values for the G29 and G920, the
unavailable state and refresh recovery. Both runs removed their private state
and issued zero hardware writes.
The same initial G29 desktop assertion failed on the preceding build
because it showed only the catalogue identity.
Physical wheel acceptance, settings writes, axis calibration and force
feedback remain open.
