# Wheel driver coverage

The Device page reads steering range from the bound Linux driver.
The G29, G920 and Xbox G923 paths retain the
[original driver coverage](2026-12-11-linux-wheel-readback.md).
The following paths extend the same read-only panel.

| Wheel | Active USB ID | HID driver binding | Attributes |
|---|---|---|---|
| PlayStation G923 | `046d:c266` | `logitech` from new-lg4ff or `logitech-dd` | `range`, 40–900°, and optional `combine_pedals` |
| Xbox G923 | `046d:c26e` | `logitech-dd` | `range` in classic mode or `wheel_range` in its direct-drive engine, 180–900° |
| G PRO Racing Wheel | `046d:c268` or `046d:c272` | `logitech-dd` | `wheel_range`, 90–2700° per the driver ABI |
| RS50 base | `046d:c276` or `046d:c272` in compatibility mode | `logitech-dd` | `wheel_range`, 90–2700° |

The catalogue identifies the G923 PlayStation and Xbox editions separately.
Their alternate IDs `046d:c267` and `046d:c26d` resolve to the same editions
while waiting for the active wheel mode. The readback
uses the active IDs in the table. The direct-drive rows require the
verified USB product name, since bases and accessories can share a USB
ID. The numeric bounds describe what Logilux accepts from each driver's
ABI. The driver reports the actual configured range.
[Shared USB IDs](2026-12-11-shared-usb-model-identity.md)
· [Pinned driver documentation](https://github.com/mescon/logitech-trueforce-linux-driver/blob/3a1fceb63722a904cd95e203891f14fc07decb54/docs/SYSFS_API.md)
· [Pinned new-lg4ff documentation](https://github.com/berarma/new-lg4ff/blob/2092db19f7b40854e0427a1b2e39eda9f8d0c3cd/README.md)

The classic driver ABI reports separate axes as 0 and accelerator and
brake combined as 1. The extended drivers use 2 for accelerator and
clutch combined. IPC 17 carries these modes explicitly.
[new-lg4ff pedal handling](https://github.com/berarma/new-lg4ff/blob/2092db19f7b40854e0427a1b2e39eda9f8d0c3cd/hid-lg4ff.c)
· [TrueForce classic engine](https://github.com/mescon/logitech-trueforce-linux-driver/blob/3a1fceb63722a904cd95e203891f14fc07decb54/mainline/dd-lg4ff.c)

The same connection and canonical driver binding must be present before
and after a read. Conflicting available values leave the reading unavailable.
Generated sysfs tests cover those checks, the classic and direct-drive
attributes, the G923 engine variants, alternate IDs, and missing identities.
The native X11 and Weston Wayland fixtures show PlayStation pedal mode,
RS50 steering range and the unavailable state after refresh. The existing
G29 and G920 fixture still passes on both backends. Physical wheel
acceptance, settings writes, axis calibration, and force feedback remain open.
