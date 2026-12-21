# Selecting an onboard user profile

The existing HID++ 0x8100 backup reader records the selected user address.
The independently implemented Solaar setting uses function 2 to read
onboard/host mode, function 4 to read the current sector address, and
function 3 with a two-byte big-endian address to select a profile. Its
choices are derived from flagged directory entries. OpenMouse's format-7
capture independently records the two mode values and shows a directory in
which the flag tracks the current profile. This means flag semantics beyond
the positively reported entries need further hardware investigation.

[Solaar reference](https://github.com/pwr-Solaar/Solaar/blob/e7304c4c451cc9bb4f206a914844525e67856a28/lib/logitech_receiver/settings_templates.py#L531-L596) ·
[OpenMouse format-7 evidence](https://github.com/OpenMouse-Project/mouse-protocol/blob/95f7226c16b68b509493c32992392b0ca5f9730a/docs/logitech-onboard-profiles.md#profile-directory).

The existing software-control action handles onboard/host mode and lighting
ownership. With onboard mode active, a verified backup offers another user
slot whose directory flag is 1. The approval is bound to the device identity,
connection and exact backup. Selection checks the original directory, the
verified profile sectors, geometry, mode and current address; it reserves
readback time before sending one function-3 request. It verifies the new
address, mode and identity. The desktop rereads the backup and device
settings after success. An unconfirmed request invalidates the approval and
requires a fresh read before another attempt. The service does not repeat
an uncertain setter and blocks selection while device input subscriptions,
recovering mappings or unconfirmed flash work are present. The protocol
advances to 64.

## Verification

- The scripted native HID++ fixture verified the selected address, disabled
  host-mode selection, stale current and directory observations, substituted
  selection, and a lost acknowledgement with exactly one setter attempt.
- Five disposable kernel guests used the existing emulated format-7 endpoint
  and real hidraw interface on CachyOS 7.3.10-1, CachyOS 6.18.69-1 LTS, Debian
  6.12.117, Ubuntu 6.8.0-155 and Ubuntu 5.15.0-208. The unprivileged service
  selected a second flagged slot, rejected a consumed approval, reread the
  selected slot, and restored the first slot. The emulator verified the two
  exact selection addresses and a restored original backup with no additional
  flash setters. The original 73-report guarded flash regression passed in
  each guest. All five guests exited 0.
- Native X11 and Wayland flows verified both directions of selection, a rejected
  request, preservation of the old backup, required reread and isolation of
  profile writes. The two selection flows completed 34 commands and 48 service
  requests without physical writes or retained private state. The original
  backup and guarded G-SHIFT desktop regressions also passed on both backends.
  All six flows completed 118 commands and 103 service requests without
  fixture errors.
- The final workspace passed 1,359 tests with 73 ignored integration
  contracts. Strict Clippy, the native build and headless test build passed.

![Generated onboard profile selection](../images/onboard-profile-selection.png)

Physical selection and flag interpretation on other models, disabled slot
activation, factory slots and persistent profile contents remain open.

A subsequent development iteration adds a verified enable/disable directory
transaction for the wired format-7 PRO X Superlight 2. A newly enabled slot is
then eligible for the same runtime selection workflow.
[Directory enable and disable evidence](2026-12-21-onboard-profile-enable.md).
