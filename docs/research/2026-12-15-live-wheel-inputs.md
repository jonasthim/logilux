# Live wheel input checks

Logitech's G923 guide describes testing the steering wheel and pedal response
in the device software. In Logilux, open the wheel’s **Device** page and
expand **Wheel inputs**. Steering is expressed as travel across the range
reported by Linux. Individual pedals show the percentage of travel from the
released position. [Logitech G923 guide](https://www.logitech.com/assets/70204/g923_wheel_and_pedals_for_pc_qsg.pdf#page=11)

Supported layouts cover G29, G920, G923 PlayStation and Xbox, and identified
PRO Racing Wheel and RS50 devices in desktop mode. On drivers that expose
pedal mode, the individual meters require separate pedal axes. The panel
continues showing steering with combined pedals and explains how to check
each pedal. [Linux TrueForce axis mappings](https://github.com/mescon/logitech-trueforce-linux-driver/blob/master/docs/BUTTON_MAPPING.md#pedals-connected-to-wheel-base) ·
[Oversteer device mappings](https://github.com/berarma/oversteer/blob/master/oversteer/device.py#L388-L460) ·
[Travel direction](https://docs.librecorsa.org/porting/wheel-hardware/#pedals-and-axes)

The service opens the matching input character device read-only and asks
Linux for the current absolute-axis positions. It checks the sysfs input
node and driver binding before accepting the result. The desktop uses its
existing Linux joystick permissions. The panel reports missing access on
systems where logind or an equivalent policy hasn't granted it.
[Linux input events](https://docs.kernel.org/input/event-codes.html#ev-abs) ·
[systemd seat rules](https://github.com/systemd/systemd/blob/main/rules.d/70-uaccess.rules.in)

Generated sysfs tests cover two identical wheels, unrelated input nodes,
permission failures, endpoint replacement and ambiguous matches. A separate
Xbox G923 case reproduces two driver layout matches for one HID interface.
The service reads that interface once and still rejects multiple input nodes
with usable steering axes. Native X11
and Wayland fixtures exercise live changes, combined pedals, switching wheels
and stopping reads on close or navigation without sending device writes.

The wheel input request uses IPC 31. Profile storage is unchanged.

Physical steering and pedal measurements, calibration, force feedback and
controls on separately connected pedal adapters remain open.


## Wheel buttons and D-pad

Hold a wheel button or D-pad direction while the Wheel inputs panel is
open. Pressed wheel buttons use numbers in the driver's game-controller
order. Digital and analog D-pad directions use the same labels, so a
driver that reports a direction twice shows one entry.
[Logitech G923 guide](https://www.logitech.com/assets/70204/g923_wheel_and_pedals_for_pc_qsg.pdf#page=11) ·
[Linux gamepad event conventions](https://docs.kernel.org/input/gamepad.html#events)

The button state query runs on the same connection-checked input node
as the steering read. It first verifies that the node advertises only
game-controller buttons. If a node also advertises keyboard or mouse
keys, Logilux skips its button bitmap and uses the D-pad axes when
present. Samples describe the controls held at the time of each read.

Unit tests verify game-button numbering, release, rejection of mixed
keyboard interfaces and matching digital and analog directions. Both
private desktop fixtures verify a held button and D-pad direction, then
confirm that the indication clears. The fixtures use generated data and
send no settings writes.

## Keep the Linux input open while sampling

The 0.59.0 package preview could read the G29's 900° range in a booted
guest, but the live meters kept the initial values when Logilux was the
only reader. Opening the same event node in a second process let the stock
kernel driver receive the generated reports. Its USB HID input can stop
collecting reports when the last input reader closes.
[Linux USB HID open and close](https://github.com/torvalds/linux/blob/master/drivers/hid/usbhid/hid-core.c).

The service now holds the verified read-only event descriptor across polls
and rechecks the input identity and the desktop user's permission before
sampling. Each connected wheel keeps its own reader. One second without
sampling releases the descriptor, including after leaving Wheel inputs or
closing the app. A failed or removed input is released on its next read.

Rust regression tests verify reuse across polls, independent readers for two
wheels, idle expiry, permission loss and replacement of the event node.

A local Arch package passed the corrected workflow on CachyOS 7.3.8. Two
generated G29s used Linux's USB HID and Logitech wheel drivers. The
unprivileged service read independent steering and pedal levels, Button 1
and D-pad right, then saw the controls clear. After a virtual-terminal
switch revoked access, the service returned a permission error and closed
both descriptors. Switching back let the active user's readers reopen. Unplugging one wheel stopped its
reads and left the other wheel available. Stopping requests released the
last descriptor and polling reopened it.

The stock driver reported a 900° range and separate pedals through read-only
attributes. This test used generated USB reports and exercised no wheel
settings writes. The native X11 and Wayland wheel panel fixtures passed
24 commands each. Physical wheel verification remains open.
