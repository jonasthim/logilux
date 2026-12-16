# Wheel centering spring strength

The G923 guide describes a centering spring setting for games without their
own force feedback. The driver control pulls the wheel toward center.
In Logilux choose **Gear → wheel → Device**, set **New spring strength**, and
choose **Apply spring strength**. Zero disables centering. Games can change
this setting through the driver.
[Logitech G923 guide](https://www.logitech.com/assets/70204/g923_wheel_and_pedals_for_pc_qsg.pdf#page=11)

Logilux uses the documented `autocenter` attribute on the G29 with
new-lg4ff, the PlayStation G923 with a compatible driver, and identified
G PRO and RS50 wheels with the TrueForce driver. It enables edits in the
existing desktop mode on direct-drive wheels when the attribute is writable.
An Xbox G923 or G920 with the HID++ range interface doesn't get this control.
[Classic driver reference](https://github.com/berarma/new-lg4ff/blob/master/README.md#autocenter) ·
[TrueForce driver reference](https://github.com/mescon/logitech-trueforce-linux-driver/blob/3a1fceb63722a904cd95e203891f14fc07decb54/docs/SYSFS_API.md#autocenter)

The app displays a percentage and keeps the original driver value while
the displayed percentage stays unchanged. Apply uses the same service
worker as steering range and pedal modes. The worker checks the USB and
HID connection, attribute identity, and previous strength before writing,
then requires exact driver readback. When more than one interface reports
a value, the app only displays it if the values agree. It withholds writes
for ambiguous or read-only interfaces. The confirmation names the wheel,
so it still identifies the correct device if you navigate to another wheel.

IPC 32 carries this setting. Physical spring behavior, calibration and
broader force-feedback tuning remain open.

Generated driver tests verify writes and readback, unsupported bindings,
desktop and onboard mode, ambiguous interfaces, and rejection after an
external change or attribute replacement. Private X11 and Wayland fixtures
check that editing leaves the driver value alone until Apply, then confirm
a higher strength and a return to zero. The test devices and screenshot
are synthetic.
