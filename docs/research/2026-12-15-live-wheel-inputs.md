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
