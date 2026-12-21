# Stored scalar G502 sensitivity and polling

The independently recovered base-v1 profile layout and the three CRC-valid
G502 Spectrum sectors establish a USB period at byte `0`, default and shift
stage indices at bytes `1` and `2`, and five little-endian scalar DPI values
at bytes `3` through `12`. The captured rates use periods of 1 and 2 ms.
The recorded Spectrum settings include 1700, 1350 and 2400 DPI. No independent
X/Y records or per-stage lift-off bytes exist in the base-v1 layout.
[Recovered base layout](https://github.com/OpenMouse-Project/mouse-protocol/blob/95f7226c16b68b509493c32992392b0ca5f9730a/docs/logitech-onboard-profiles.md#base-v1-layout) ·
[Captured sectors and tested encoders](https://github.com/OpenMouse-Project/mouse-protocol/blob/95f7226c16b68b509493c32992392b0ca5f9730a/src/drivers/logitech/onboard-profiles.test.ts).

The Rust editor uses the exact existing format-2 product/geometry gate and
reads the live legacy HID++ `0x2201` and `0x8060` options. It offers editing
when the original sector checksum, DPI grid, report interval and stage indices
validate. The report-rate menu includes the live advertised USB periods, displaying
integer Hz consistently with the existing live report-rate controls. The model-specific DPI grid comes from the device and
can differ between the G502 Core, Spectrum and HERO. A missing capability
read keeps the verified raw backup available, with scalar editing unavailable.

The scalar draft distinguishes its single DPI and rate values from format-7
X/Y, lift-off and separate-link settings. Enabled stages must be consecutive,
and both indices must select enabled stages. Temporarily disabled values
are retained in the draft. Encoding changes only the relevant values and CRC,
including preservation of unchanged erased inactive records. Before the
existing guarded write begins, the service reads the live capability set again
and requires it to match the verified backup. IPC 69 supports the typed
scalar draft. The name, button tables and directory controls retain their
existing guards.

## Verification

- The scripted transport test verifies all three wired G502 geometries,
  live per-model limits, a combined rate/stage/shift change, complete sector
  equality and exact restoration. A changed capability set rejects the
  request before flash traffic. Separate tests verify unchanged erased
  records, missing limits, USB period mapping and the actual AccessKit names,
  numeric DPI values and selector labels.
- Five disposable kernel guests used the unprivileged service and real hidraw
  on CachyOS 7.3.10-1, CachyOS LTS 6.18.69-1, Debian 6.12.117, Ubuntu
  6.8.0-155 and Ubuntu 5.15.0-208. Each completed the combined scalar,
  name and eleven-button edit and restoration for Core, Spectrum and HERO,
  along with directory changes, runtime selection and the existing format-7
  workflow. All five exited zero.
- Private X11 (Spectrum) and Wayland (HERO) tests changed the wired rate and
  DPI, compared the entire exported backup and sent one confirmed write
  request each. Both completed 52 commands and 26 service requests in total
  without physical writes, fixture errors or retained private state.
- The final workspace passed 1,375 tests with 74 ignored integration contracts.
  Strict workspace Clippy, native build and headless test build passed.

Physical device acceptance and additional profile formats remain open.
