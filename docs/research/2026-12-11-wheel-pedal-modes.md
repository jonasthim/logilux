# Apply racing-wheel pedal modes

A G29 or PlayStation G923 with a writable `combine_pedals` attribute can
switch between separate axes and combined accelerator and brake. The
stock LG4FF driver clamps values above 1 to 1. The extended new-lg4ff
driver and the classic PlayStation engine of the TrueForce driver can
also combine accelerator and clutch. On a `logitech` binding, Logilux
checks for the extended `spring_level` and `damper_level` attributes
on the same HID interface before offering that third mode.
[Stock LG4FF](https://github.com/torvalds/linux/blob/v6.18/drivers/hid/hid-lg4ff.c)
· [new-lg4ff attributes](https://github.com/berarma/new-lg4ff/blob/2092db19f7b40854e0427a1b2e39eda9f8d0c3cd/README.md#new-sysfs-entries)
· [TrueForce classic engine](https://github.com/mescon/logitech-trueforce-linux-driver/blob/3a1fceb63722a904cd95e203891f14fc07decb54/mainline/dd-lg4ff.c)

Under **Gear → wheel → Device**, select a supported mode and press
**Apply pedal mode**. Logilux rechecks the USB and HID identity, bound
driver, attribute identity and last observed mode before a single write.
The panel displays the verified result only after rereading the same
connection. Duplicate eligible interfaces and stale observations prevent
a write. After an uncertain response, use **Refresh wheel** to reread the
live settings. The unprivileged service uses the permissions already
granted by the kernel and any driver installation. This control changes
the current Linux driver setting.

IPC 19 sends both range and pedal mode choices through the same bounded
worker. The service-upgrade status uses the existing wire field so older
services can still report a steering adjustment in progress.

The generated sysfs tests confirmed an exact service round trip, rejection
of an unsupported third mode, stale settings, a replaced attribute and
multiple matching interfaces. Private X11 and Weston Wayland fixtures each
selected a mode, confirmed that selection alone sent no write, and checked
the new mode after one Apply. The range and readback fixtures also passed.
The eight desktop runs exercised 110 commands. The Rust suite passed 792
tests with all features and 607 with default features disabled. Physical
wheel and pedal-axis acceptance remains open.

## Keeping edits to both wheel controls

With a generated G29, applying accelerator and clutch mode previously
reset a staged 720° range to the driver's last reading of 540°. The
development app keeps the range draft when the driver still reports the
same connection and steering baseline. Applying the range also keeps a
pending pedal mode when that control's original reading and connection
still match.

The private X11 and Weston Wayland fixture stages both settings, applies
pedal mode, stages another pedal mode, applies the range, and then applies
the remaining pedal edit. It verifies all three driver requests in order
and confirms that staging sends no command. The fixtures use a synthetic
driver and private display.
[Pedal confirmation and pending range](../images/wheel-pedal-modes/wheel-independent-drafts.png).
