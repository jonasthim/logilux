# HID++ button readback

Assignments requests the selected mouse or keyboard's Special Keys and Mouse
Buttons table when the device has a long or very-long HID++ report interface.
The service discovers feature `0x1B04` and uses only the count and indexed
descriptor commands. Descriptors retain control and default task IDs, position,
flags and remapping groups when the advertised version provides them. The
reader rejects duplicate or zero control IDs, invalid groups and a changed
row count. It uses one five-second deadline and verifies device identity and
the current Linux HID connection around the read.
[Logitech HID++ SpecialKeysMseButtons specification](https://lekensteyn.nl/files/logitech/x1b04_specialkeysmsebuttons.html)

The desktop reads on first opening **Assignments** and after reconnect. The
summary counts only physical controls the device marks as reprogrammable,
and the expanded list identifies controls capable of temporary software
reporting. The device's control ID is different from the Linux key code
used by the existing profile editor. The app does not set control reporting
or consume physical button events. Device-specific event mapping, trigger
delivery, G-SHIFT and physical verification remain open.

The new request uses IPC 21. The profile format stays unchanged.

Generated HID++ replies exercise supported and missing features, version 0
and version 2 descriptor fields, optional native functions, duplicate IDs
and a changing row count. The desktop worker invalidates an in-flight reply
when the device reconnects. The same 15-command fixture passed on private X11
and Weston Wayland, including automatic read, failure, and read on reconnect.
No settings or profiles were written. [Synthetic screenshot](../images/assignment-device-buttons.png)
