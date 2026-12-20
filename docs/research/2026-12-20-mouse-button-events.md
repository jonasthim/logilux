# Physical mouse button events

The G-series Lua callback API includes numbered mouse button presses and
releases, with the primary button disabled by default until the script calls
`EnablePrimaryMouseButtonEvents`. Gaming mice that advertise HID++ `0x8110`
can report physical buttons separately from their configured native mappings.
[G-series Lua API](https://douile.com/logitech-toggle-keys/APIDocs.pdf) ·
[Logitech HID++ feature list](https://github.com/Logitech/cpg-docs/blob/master/hidpp20/README.rst).

The published version-zero implementation describes function 0 as the button
count, function 1 as the start request and function 2 as the stop request.
Notification zero contains the held physical slots as a big-endian 16-bit mask.
Functions 3 and 4 concern native mappings and are unnecessary for observing
press and release transitions. A device report for the G502 HERO confirms the
raw bitmap and 11 physical buttons. A separate G502 X PLUS report confirms
that the observer can work alongside the device's ordinary onboard behavior.
[Feature description](https://github.com/cvuchener/hidpp/blob/474ac10db5673da8f2f1c8911414d394c0eb6d12/src/libhidpp/hidpp20/IMouseButtonSpy.h) ·
[G502 HERO report](https://github.com/libratbag/libratbag/issues/1831) ·
[G502 X PLUS implementation and test notes](https://github.com/CharlieMc0/OpenLogi/blob/4e835ed2258cdad104e094205462b44299eaa78b/crates/openlogi-device/src/session/gesture/spy.rs).

The independent Rust adapter reads the reported button count before opening
an event session. The passive reader releases the HID command lock, ignores
other endpoints and unrelated reports, validates notification lengths and
supported mask bits, and converts state changes into ordered physical button
edges. Temporary spy start/stop requests use the discovered feature index and
allow the caller to validate the connection and record cleanup before writing.
No native mapping or profile-mode setter is used.

The saved profile optionally selects a mouse alongside its gaming keyboard.
A separate journal for each subscription records boot, connection and device
identity before enabling events. Both routes use the same guarded cleanup,
retry and bounded single-flight helper delivery. Losing a release restarts the
script to release held synthetic inputs. Retry of a failed mouse subscription
leaves a healthy keyboard subscription armed. The interpreter converts the
first three physical slots to left (1), right (3) and middle (2). Remaining
slots use their physical number. Primary reporting is initially suppressed.
Once a primary press is delivered, disabling primary reporting preserves its
matching release callback.

## Verification

The isolated UHID and evdev fixture passed on CachyOS 7.3.9-2 and
6.18.68-1-cachyos-lts. It observed ten ordered callbacks across both devices,
primary suppression and matching release, profile switching, crash recovery,
lost mouse start acknowledgement with the keyboard still armed, and both
subscriptions stopping. A replacement emulated receiver slot retains its
external spy state, and the original mouse is rearmed when it reconnects.
Native desktop fixtures exercise saving both selections, clearing the mouse
selection independently and removing the script. The fixture uses synthetic
device identities and does not issue physical writes.

```sh
python3 tests/macro_uinput_acceptance.py --profile-mouse-buttons --binary /path/to/verified/logilux --version 0.67.0 --ipc 40 --kernel-release 7.3.9-2-cachyos
```

Physical acceptance of wired and receiver mice and verification of button
numbering on other models remain open.

The shared receiver listener bounds command-lock verification deferral. It retains the original unit’s journal while a replacement occupies its slot and resumes cleanup when the original returns, even if the script was disabled meanwhile.

## Live button-state queries

The G-series Lua API documents `IsMouseButtonPressed` for buttons 1 through 5.
The interpreter checks the latest HID++ bitmap of the selected mouse (with the
same left, middle and right numbering as callbacks) and the script’s own held
virtual mouse buttons. The daemon sends bounded state frames independently of
single-flight callback frames. The helper's reader updates an atomic mask while
the interpreter is inside an event handler. It clears that state when the
transport closes. Primary callback filtering does not affect the state mask.
The hardware mask begins empty until a report arrives. No extra physical input
interfaces are opened and the existing callback deadlines remain in force.
[Lua API](https://douile.com/logitech-toggle-keys/APIDocs.pdf#page=21).

The extended UHID fixture held a side-button callback in flight, then changed
the primary button twice with primary callbacks disabled. The callback observed
both state changes and the side-button release before its queued release event
was delivered. The fixture passed on both CachyOS kernels along with the prior
G/M and direct-input regression flows. Generated interpreter checks cover
middle/right numbering, invalid button numbers and the synthetic pressed state.
Physical mouse acceptance and native remapping semantics on other models remain
open.
