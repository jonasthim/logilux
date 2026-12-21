# Enable and disable a verified onboard user profile

## Reference evidence

REA analyzed bounded, immutable slices of the acquired G HUB agent using Ghidra
12.1.4. The agent SHA-256 is
`fee879d9c091fd0d585e68dbb1b044ec9c35d3805b7e82978eda33cfa4bac9fc`.
The enable path at `0x1418c1598` and the disable path at `0x1418c02dd` pass
one and zero respectively into the shared function at `0x1422de960`. The
function locates a directory entry, bounds its index against the four-byte
record list and updates its third byte at `0x1422de995`. Its slice SHA-256 is
`cefbf38b002c98a8b458bc58e7e2f6d5c280fddf4d4365ad0744bf2a2abbf41d`.
The REA instruction evidence is
`ev_1189d94863025e4575482609b781031ea2f3809bf16ade52d4fef616777eb503`.
The two operations change availability independently of the current selection.

This interpretation agrees with the independent directory implementation in
[libratbag](https://github.com/libratbag/libratbag/blob/f77322f9c8fa3d6ef27685628a5bed8080954ac9/src/hidpp20.c#L2531-L2543)
and its enumeration of enabled profiles separately from the active profile in
[the HID++ driver](https://github.com/libratbag/libratbag/blob/f77322f9c8fa3d6ef27685628a5bed8080954ac9/src/driver-hidpp20.c).
The independent G HUB capture for format 8 also establishes a sector-zero
directory write using the standard HID++ 0x8100 write transaction.
[Directory and captured reset](https://github.com/OpenMouse-Project/mouse-protocol/blob/95f7226c16b68b509493c32992392b0ca5f9730a/docs/logitech-onboard-profiles.md#profile-directory).
The existing format-7 sector-writing implementation uses that same command
sequence; the application continues to limit writes to the verified wired model,
format and geometry.

## Implementation

A fresh connection-bound approval exposes a toggle for an inactive user slot
when the selected user slot is known and enabled and all directory flags are
recognized. The service validates the exact original directory, target sector,
selected address and physical connection before writing the flag and CRC to
sector zero. Each operation uses the guarded flash sequence and readback. The
service checks the resulting directory, target sector and unchanged selected
address. Uncertain replies retain the existing reconnect gate. Active device
input subscriptions and recovering button mappings block the directory edit.
IPC 68 introduces a typed operation and response. The desktop asks for explicit
confirmation, invalidates the consumed approval and refreshes the verified backup
and eligible selections after success.

## Verification

- The generated format-7 endpoint verified a single enable and disable with
  exact directory bytes and CRC, and restoration of the original directory.
  The selected address and profile sector remained unchanged. Active-slot,
  unknown-flag, changed-selection and stale-backup requests made no writes.
  A lost commit produced the uncertain-write result after one 18-report
  transaction without a retry.
- Five disposable kernel guests used the unprivileged service and real hidraw
  with the emulated mouse. The service enabled an inactive slot, selected it
  and returned to the original slot, then disabled it and verified the original
  directory and profile sectors. Each guest also repeated the previous combined
  profile edit, restore and recovery checks. A total of 109 flash reports was
  observed per guest, including 36 directory reports; the two runtime selection
  commands did not write flash. CachyOS 7.3.10-1, CachyOS LTS 6.18.69-1,
  Debian 6.12.117, Ubuntu 6.8.0-155 and Ubuntu 5.15.0-208 all exited zero.
- Native X11 and Weston Wayland tests verified confirmation, cancellation,
  enabling a slot, switching to it and back, disabling it, and exporting the
  exact refreshed backup. Both also repeated the combined sensitivity and
  G-SHIFT edit. Four flows completed 130 commands and 82 requests without
  fixture errors, physical writes or retained private state.
- Workspace testing passed 1,364 tests with 73 ignored integration contracts.
  Strict workspace Clippy, native build and headless test build passed.

Physical acceptance of Logilux's directory write remains open.

The subsequent development build extends the directory operation to the captured
wired format-2 G502 geometries. [Format-2 verification](2026-12-21-onboard-g502-format2.md).
