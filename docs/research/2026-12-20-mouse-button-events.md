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

This is the initial protocol reconstruction. Before exposing the Lua callbacks,
add profile-scoped mouse selection, helper event delivery and primary-button
opt-in, recovery on profile and connection changes, and guest and desktop
acceptance. Raw physical slot numbers need translation into documented Lua
button numbers where the model's button order is known. Physical acceptance
remains open.
