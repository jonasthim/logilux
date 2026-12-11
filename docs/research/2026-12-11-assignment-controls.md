# HID++ button readback

Assignments requests the selected mouse or keyboard's Special Keys and Mouse
Buttons table when the device has a long or very-long HID++ report interface.
The service discovers feature `0x1B04` and reads the count and indexed
descriptors. They retain control and default task IDs, position,
flags and remapping groups when the advertised version provides them. The
reader rejects duplicate or zero control IDs, invalid groups and a changed
row count. It uses one five-second deadline and verifies device identity and
the current Linux HID connection around the read.
[Logitech HID++ SpecialKeysMseButtons specification](https://lekensteyn.nl/files/logitech/x1b04_specialkeysmsebuttons.html)

The desktop reads on first opening **Assignments** and after reconnect. The
summary counts only physical controls the device marks as reprogrammable,
and the expanded list identifies controls capable of temporary software
reporting. The device's control ID is different from the Linux key code
used by the existing profile editor.

**Read current mapping** requests only the chosen control's reporting
state. The returned control ID must match. A zero or matching target
represents the default control. A different target is shown by ID so the
app can represent optional native functions as well as physical buttons.
The read retains the device's mapping flags and shows temporary, persistent
and raw movement diversion. A command failure stays visible on that row
and does not imply default reporting. A fresh device connection clears
the old mapping from the page.
[Pinned Solaar reporting parser](https://github.com/pwr-Solaar/Solaar/blob/e7304c4c451cc9bb4f206a914844525e67856a28/lib/logitech_receiver/hidpp20.py)

The app does not set control reporting or consume physical button events.
Device-specific event mapping, trigger delivery, G-SHIFT and physical
verification remain open.

The new request uses IPC 21. The profile format stays unchanged.

Generated HID++ replies exercise supported and missing features, version 0
and version 2 descriptor fields, optional native functions, duplicate IDs
and a changing row count. Reporting fixtures include active and default
mapping, exact read-only payloads and a response for the wrong control.
The desktop worker invalidates in-flight replies when the device reconnects.
The 20-command desktop fixture passed on X11 and Weston Wayland. It covers
automatic inventory, mapping and read failures, plus read on reconnect
without writing settings or profiles.
[Synthetic screenshot](../images/assignment-device-buttons.png)
