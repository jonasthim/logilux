# Guarded onboard profile writes for G502 format 2

The independent HID++ 0x8100 fixtures establish a three-profile G502
format-2 geometry and a five-profile G502 HERO geometry, both with sixteen
256-byte sectors and eleven button slots. The three stored-sector captures
are identified as PID `046d:c332` (G502 Spectrum) in the source. Logilux's
G502 Core (`046d:c07d`, catalogue `g502_core`) implementation requires the
same three-profile geometry to be reported live. The five-profile HERO
(`046d:c08b`, catalogue `g502_hero`) uses its independently recorded header.
The Core's exact physical geometry still needs confirmation. The base-v1 layout has normal and alternate button records at `0x20` and
`0x60`. The name is a 48-byte UTF-16LE region at `0xa0`. The captured G502
names are terminated and zero-padded. [Captured headers, directory, sector and
name fixtures](https://github.com/OpenMouse-Project/mouse-protocol/blob/95f7226c16b68b509493c32992392b0ca5f9730a/src/drivers/logitech/onboard-profiles.test.ts).
[Independent G502 HERO validation checklist](https://github.com/OpenMouse-Project/mouse-protocol/blob/95f7226c16b68b509493c32992392b0ca5f9730a/docs/logitech-testing.md#g502-hero-direct-connect-hid-device-index-0xff).

The Rust implementation binds the exact product and model to the reported
header. A different format, size, profile count, button count or unsupported
connection cannot obtain an authorized write. The existing flash operation now
uses the verified sector length and button count, including a complete final
16-byte report for a 256-byte sector. The name decoder and G-SHIFT editing
reuse the known base-v1 offsets. The existing isolated inactive-sector write,
explicit confirmation, full-sector and directory readback and uncertain-write
reconnect gate remain in effect. Directory availability edits use the same
verified geometry and keep the selected slot unchanged. Stored scalar DPI and
polling-rate editing require further implementation; physical writes through
Logilux remain open.

## Verification

- Generated format-2 endpoints for both captured geometries verified a name and
  button-slot-11 edit, the complete restored sector, directory enable/disable,
  and the complete restored directory. Each endpoint executed exactly 72 flash
  reports. The sector write requested 256 bytes. A mismatched model geometry
  rejected additional writes.
- Five disposable kernel guests used the unprivileged service and real hidraw
  with both emulated G502 variants. Each variant completed the name and
  eleven-button-table changes, restoration, directory enable and disable, and
  two runtime slot selections. All five guests exited zero on CachyOS 7.3.10-1,
  CachyOS LTS 6.18.69-1, Debian 6.12.117, Ubuntu 6.8.0-155 and Ubuntu
  5.15.0-208. The original format-7 service and recovery workflow also passed
  in each guest.
- Native X11 (G502 Core) and Weston Wayland (G502 HERO) verified a combined
  rename and button-slot-11 draft, exact 256-byte clipboard sector, confirmation
  and one write request. Both flows completed 54 commands and 26 requests
  without fixture errors, physical writes or retained private state.
- Workspace tests passed 1,365 checks with 74 ignored integration contracts.
  Strict workspace Clippy, native build and headless test build passed.
