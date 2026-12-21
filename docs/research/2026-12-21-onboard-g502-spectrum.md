# G502 Spectrum format-2 onboard profiles

The independent G502 sector capture is explicitly identified as the Spectrum
product `046d:c332`, with the three-profile HID++ 0x8100 header, sixteen
256-byte sectors and eleven button slots. The model `g502_spectrum` is already
in the Logilux catalogue.
[Independent captured profiles and headers](https://github.com/OpenMouse-Project/mouse-protocol/blob/95f7226c16b68b509493c32992392b0ca5f9730a/src/drivers/logitech/onboard-profiles.test.ts).

The existing format-2 sector policy now includes that exact wired product and
model. It accepts the same observed three-profile header, preserves the
live geometry and connection checks, and supports name export, G-SHIFT
editing and the confirmed inactive-slot directory and sector operations.
The five-profile geometry remains specific to the HERO.

## Verification

- The format-2 transport test passed the exact name and button-slot-11 edit,
  sector restoration, directory enable/disable and restoration, with 72 flash
  reports per model. The same test rejects a mismatched live header.
- Five disposable Linux kernel guests (CachyOS current and LTS, Debian 6.12,
  Ubuntu 6.8 and Ubuntu 5.15) verified the additional Spectrum endpoint through
  the actual unprivileged service and hidraw path. Each guest also reran the
  existing Core, HERO and format-7 workflows and exited zero.
- Generated native X11 and Wayland workflows completed 54 commands and 26
  service requests. Each compared the clipboard's complete edited sector and
  sent one confirmed write request, with no fixture errors, physical writes
  or retained state. The desktop design screenshot uses the private fixture.
- Strict workspace Clippy, native build and headless test build passed.

Physical writes and stored scalar DPI/rate editing remain open.
