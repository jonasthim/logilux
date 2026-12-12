# HID++ button mapping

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

For feature versions that support native remapping, the app offers targets
in the groups reported by the selected control. The default action maps
back to that control. Only the default action is available for primary and
secondary click. Receiver-connected devices require an identified logical
endpoint. The app preserves active reporting by declining remaps while the
button uses temporary or persistent diversion, raw or forced raw movement,
or raw wheel reports. Analytics reporting flags are preserved through the
setter and readback.
[Extended HID++ reporting flags in Solaar](https://github.com/pwr-Solaar/Solaar/blob/e7304c4c451cc9bb4f206a914844525e67856a28/lib/logitech_receiver/hidpp20.py)

An explicit **Apply button mapping** consumes the selected row's read
observation. The service checks the Linux HID connection, receiver address
and identity, and reads the selected control again. It writes the target
with the reporting flags untouched. The reply and follow-up read must agree
with the requested target and prior flags. An uncertain result requires a
fresh read. This command changes a temporary firmware mapping and leaves
the saved profile intact.
[Logitech remapping command](https://lekensteyn.nl/files/logitech/x1b04_specialkeysmsebuttons.html)

The original immediate mapping request used IPC 21 without changing the
profile format. See the saved mappings section below for the newer path.

Generated HID++ replies exercise supported and missing features, version 0
and version 2 descriptor fields, optional native functions, duplicate IDs
and a changing row count. Reporting fixtures include active and default
mapping, exact read-only payloads and a response for the wrong control.
Write fixtures verify the setter and report readback for an advertised
target and a default restore. They exercise an incompatible group, a replaced
connection, stale reporting state, software diversion and conflicting
readback.
The desktop worker refuses to send a queued remap while a device topology
change awaits processing. It invalidates in-flight replies on topology changes,
so the user can read the current mapping before another attempt.
The 20-command desktop fixture passed on X11 and Weston Wayland. It covers
automatic inventory, mapping and read failures, plus read on reconnect
without writing settings or profiles.
The 27-command remapping fixture passed on both desktops. It confirms no
write while selecting an action, one explicit apply, one default restore
and zero profile writes. In the forced movement and raw wheel cases it
confirms the row explains the active reporting mode and offers no Apply.
The saved-key fixture also runs on a device with a visible button table.
It confirms one inventory read, the two expected saved bindings and zero
mapping requests on both desktops. [Assignment capture](2026-12-11-assignment-key-capture.md).
The original workspace check passed 814 tests with 48 explicit ignores.
The reporting guard also passed all four assignment unit tests, 23 HID++
transport tests and strict library Clippy. Both desktop flows use simulated
devices.
[Mapping read screenshot](../images/assignment-device-buttons.png) ·
[Applied mapping screenshot](../images/assignment-native-remap.png).

## Saved native button mappings

**Save mapping to draft** records an advertised target or the default action
for this device. Saving or removing that entry edits the profile. **Apply saved
button mappings** checks the saved revision and resolves the original logical
HID++ endpoint. It reads the active control table, validates each target, checks
diversion and other software reporting, and reads back each write. An already
matching target needs no write. Uncertain transport or identity failures stop
further writes in the batch. A failed final identity check appears alongside
any earlier verified mappings and uncertain writes. The profile summary counts
native mappings and lists their devices, including devices with only mappings.

Profile schema 10 adds device-scoped native targets. The profile JSON limit
includes the extra byte used by the two-digit schema number, so existing backups
at the old limit still import and re-export. IPC 23 adds the explicit
application request. On X11 and Wayland, a synthetic desktop device verifies
that a current device target outside the advertised list cannot be staged.
Draft and profile edits send no write, and Apply sends the current saved
revision. A synthetic HID++ transport verifies that a lost second acknowledgement
preserves the first button's readback and both errors. Disposable CachyOS 7.3.8,
Debian 6.12 and Ubuntu 5.15
kernel guests exercise the real daemon over Unix IPC and kernel hidraw.
The emulated mouse confirms that Save and a stale revision leave its control
alone, then reads back the valid target and the default restoration.
See below for automatic profile application. G-SHIFT and physical mapping
writes remain open.

## Automatic native button mappings

Profile schema 11 stores the **Apply saved button mappings when active**
option. IPC 24 exposes active native changes during service upgrade checks.
The active profile uses the persistent override, foreground match, or selected
fallback in that order. Imports and copies retain mappings and require a new
opt-in. A profile cannot automatically arm a macro and set a native action
on the same control.

The service verifies a candidate action and the existing mapping, journals the
original target and reporting flags before writing, and checks the firmware
readback. On a profile change, service exit or restart it can restore a matching
control on the original connection in the same boot. It verifies connection
identity before its final reporting read. An outside mapping stays in place
across further daemon restarts while the same target and connection remain
selected. Returning to the original target also counts as an outside change
when the service can only observe the final state. A disappearing connection
will never receive a restoration write through a reused hidraw path.

Manual writes check the active profile before touching hardware, including
requests received immediately after saving or switching profiles. The rule
applies to a single remap, a batch of saved mappings and explicit macro
arming. The automatic path still waits for the profile to settle before
writing. A service test submits manual remaps back to back with profile
changes, including a persistent override, without running a reconciliation
tick or connecting a device.

The synthetic desktop flow covers opt-in and Save on X11 and Wayland. The guest
fixture checks profile selection, competing changes and daemon restart using
Linux hidraw and an emulated G502 X on CachyOS 7.3.8 and Debian 6.12. Private
X11 and KWin guests exercise the linked window, a persistent desktop override,
clearing that override, and choosing an unrelated window. They verify the
native action on one button while a macro runs on another.

The two-slot receiver guest loads a saved profile in a new daemon with an
empty endpoint registry. It verifies each unit's new target. Both units
share the same hidraw path. When a replacement appears in the first slot
with the same value as the outgoing profile, the service restores only the
sibling. The fixture refuses any write to the replacement. The first
unit's recovery record survives a daemon restart and restores when the
original identity returns to its slot, without a manual probe. The sequence
passed on CachyOS 7.3.8 and Debian 6.12 guest kernels with emulated devices.
Physical devices and other Wayland compositors remain open.
