# Stored format-7 profile names and unconfigured timeout

A recovered vendor component and independent G HUB device captures identify a
48-byte UTF-16LE name at `0xa0` through `0xcf` of the format-7 PRO X Superlight 2
sector. A configured name has a zero terminator, with zero padding, and an
untouched factory slot has an erased name region. The independent encoder limits
names to 23 basic Unicode characters so a terminator fits.
[Recovered layout and captured name](https://github.com/OpenMouse-Project/mouse-protocol/blob/95f7226c16b68b509493c32992392b0ca5f9730a/docs/logitech-onboard-profiles.md#base-v6-layout).
[Independent name limits](https://github.com/OpenMouse-Project/mouse-protocol/blob/95f7226c16b68b509493c32992392b0ca5f9730a/src/drivers/logitech/onboard-profiles.ts).

Logilux accepts names only on that verified model and sector geometry. Empty
regions can receive a name. The decoder requires a valid terminated name and
zero padding, or an all-erased region. A malformed original remains untouched.
The encoder validates nonblank basic Unicode names, clears the complete name
region, writes the little-endian characters and recalculates the sector CRC.
The desktop displays the stored name and edits it in the existing guarded
onboard draft. The user can apply a name alone or combine it with sensitivity,
bunny hopping and G-SHIFT changes using one eligible inactive wired user sector.

The independently captured factory profile also uses `0xff` for unconfigured
bunny hopping, distinct from the explicitly disabled zero. IPC 67 represents
Unset, Off and a valid time separately. Unknown other values remain preserved.
An unrelated sensitivity edit preserves the unset byte; a user can enable an
unset timeout or switch a configured timeout off.
[Independent erased-state test](https://github.com/OpenMouse-Project/mouse-protocol/blob/95f7226c16b68b509493c32992392b0ca5f9730a/src/drivers/logitech/onboard-profiles.test.ts).

## Verification

- A generated format-7 endpoint verified a single combined DPI, polling,
  bunny-hopping, button and name change and a complete restoration. It also
  verified a name-only write and restoration, each with 18 flash reports.
  Independent sector comparisons include the name padding and CRC. The edge
  cases cover an erased name, a 23-character name, a shorter renamed profile,
  accented characters, invalid length and characters, unknown original bytes,
  and distinct unset, unknown and configured bunny-hopping values.
- Five disposable kernel guests used the unprivileged service and real hidraw
  with the emulated mouse. The combined stored name and sensitivity/button
  changes and restoration passed on CachyOS 7.3.10-1, CachyOS LTS 6.18.69-1,
  Debian 6.12.117, Ubuntu 6.8.0-155 and Ubuntu 5.15.0-208. The prior 73-report
  flash and two runtime selection checks passed in each guest; all exited zero.
- Native X11 and Weston Wayland verified a name-only edit and exact exported
  backup, explicit confirmation and one write request. Both also verified
  enabling an erased bunny-hopping timeout and combining it with the other
  sensitivity and G-SHIFT settings. All four flows completed 128 commands and
  59 requests without fixture errors, physical writes or retained private state.
- The workspace passed 1,362 tests with 73 ignored integration contracts.
  Strict workspace Clippy, native build and headless test build passed.

Physical write and display acceptance remains open.
