# Stored format-7 sensitivity and polling rates

The independently recovered format-7 component layout and PRO X Superlight 2
captures establish separate wireless and wired rate indexes in bytes 0 and 1,
zero-based default and G-SHIFT stage indexes in bytes 2 and 3, and five
five-byte DPI records starting at byte 4. Each record contains little-endian X
and Y values and a lift-off value from 1 to 3. An unused record contains five
zero bytes. The observed model's DPI grid is 100 through 32000 in increments
of 50. Its captured wireless rate ceiling is 8000 Hz and wired ceiling is
1000 Hz.
[Independent recovered layout and physical capture](https://github.com/OpenMouse-Project/mouse-protocol/blob/95f7226c16b68b509493c32992392b0ca5f9730a/docs/logitech-onboard-profiles.md#base-v6-layout).

The Rust decoder requires the verified model, format, length and directory and
sector checksums, and exposes editing only when the stored values are valid.
The draft retains the position of each stage. The encoder checks the X/Y grid,
lift-off levels, active default/shift indexes and separate link rate limits.
A disabled stage is encoded as all zeroes. It changes only the sensitivity
bytes and checksum, preserving unrelated components. A combined sensitivity
and G-SHIFT draft uses one existing guarded format-7 sector transaction.
The current disabled/unselected wired-target prerequisite, identity checks,
original directory and sector comparison, durable unconfirmed-write gate and
whole-sector readback remain in effect. IPC 65 generalizes the single write
request to cover both categories of edits.

## Verification

- The scripted format-7 endpoint verified a combined change and full restore
  in two 18-report sector transactions. The expected independent byte-level
  comparison covers split link rates, default/shift indexes, a newly enabled
  asymmetric stage, G-SHIFT records and the CRC. Invalid wired rate, off-grid
  DPI, disabled default stage and invalid original records were rejected.
- Five disposable kernel guests used the generated PRO X Superlight 2 endpoint
  and real hidraw on CachyOS 7.3.10-1, CachyOS 6.18.69-1 LTS, Debian 6.12.117,
  Ubuntu 6.8.0-155 and Ubuntu 5.15.0-208. The unprivileged service verified a
  combined sensitivity/button write and restoration as part of the existing
  73-report guarded flash workflow. The separate runtime selection and
  restoration regression passed with no additional flash reports. All five
  guests exited 0.
- X11 and Wayland verified independent 8000/250 Hz choices, editing one X DPI
  value to 1600, changing the default stage, adding a G-SHIFT edit, exporting
  the exact combined backup, cancellation, and the final one-request
  confirmation. Existing selection and guarded G-SHIFT flows repeated on
  both backends. All six desktop flows completed 146 commands and 89 service
  requests without fixture errors, physical writes or retained private state.
- The full workspace passed 1,361 tests with 73 ignored integration
  contracts. Strict Clippy, native and headless builds passed.

Physical writes and acceptance, other formats and other profile components
remain open.
