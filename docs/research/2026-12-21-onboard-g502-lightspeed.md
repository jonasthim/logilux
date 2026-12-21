# G502 LIGHTSPEED direct USB format-3 onboard settings

The independent `046d:c08d` capture contains a format-3 HID++ 0x8100 header
with five user slots, eleven buttons, sixteen sectors of 255 bytes and
macro format 1. Its directory has five entries with slot 1 enabled. The
configured sector stores 600/1000/1500 DPI, a 1 ms polling period and the
standard UTF-16LE name region. Sectors 2–5 contain the captured factory
values 400/800/1600/3200/6400 DPI. The existing base-v1 scalar, name and
G-SHIFT regions use the same offsets as format 2.
[Captured headers, directory, sector and encoder fixtures](https://github.com/OpenMouse-Project/mouse-protocol/blob/95f7226c16b68b509493c32992392b0ca5f9730a/src/drivers/logitech/onboard-profiles.test.ts).

Logilux accepts the `g502_wireless` model only with the direct USB product
`046d:c08d` and the exact expected reported header. It reuses the 255-byte
sector transaction, the verified disabled and unselected target guards and
complete readback. The directory's five entries and eleven-button layers
remain intact outside the requested fields. The scalar editor uses live
legacy DPI and rate options when available and verifies them again before
writing. A missing capability read still allows the verified raw backup and
recognized name/button export. Receiver-attached writes remain outside the
currently verified connection policy.

## Verification

- A native transport fixture exercised the complete five-entry directory and a
  255-byte sector, verified a combined name, scalar and button-slot-11 change,
  exact sector restoration, directory enable/disable and exact directory
  restoration. A mismatched live header and receiver endpoint were rejected.
- Five disposable Linux kernel guests (CachyOS current and LTS, Debian 6.12,
  Ubuntu 6.8 and Ubuntu 5.15) verified the additional LIGHTSPEED endpoint
  through the unprivileged service and hidraw, including both runtime slot
  selections. Each guest repeated the format-2 models and format-7 workflow
  and exited zero.
- Private X11 scalar and Wayland name/G-SHIFT workflows completed 53 commands
  and 24 service requests. Each compared the full exported sector and sent
  one confirmed write request, with no fixture errors, physical writes or
  retained private state.
- The workspace passed 1,376 tests with 74 ignored integration contracts.
  Strict workspace Clippy, native build and headless test build passed.

Physical writes and additional profile formats remain open.
