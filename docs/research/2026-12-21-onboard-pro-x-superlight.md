# Original PRO X SUPERLIGHT onboard profile geometry

The catalogue identifies `046d:c094` as the original PRO X SUPERLIGHT. An
independent capture for this product reports the format-4 profile header
`01 04 01 05 01 05 10 00 ff 0a 04`: five user slots, five buttons per profile,
and sixteen 255-byte sectors. Its factory sector 1 has a valid CRC `dd75` and
SHA-256 `434a65891278d8bc82d4f74af534d776e56ad764d4e863b39bbaff3e0a52e89b`.
The profile has one scalar 800 DPI stage, a 1000 Hz rate and an erased name
field. The original captured response uses receiver index 1. This establishes
the stored layout and does not establish a direct-wired hardware write.
[Independent pinned capture and decoding tests](https://github.com/OpenMouse-Project/mouse-protocol/blob/95f7226c16b68b509493c32992392b0ca5f9730a/src/drivers/logitech/onboard-profiles.test.ts#L1221-L1260).

Logilux accepts the model only when the direct USB endpoint has index `ff`,
the HID interface and its observed USB parent both report `046d:c094`, and
the device returns the captured geometry. The existing guarded slot selection, enable/disable, name, G-SHIFT,
and scalar DPI/report-rate paths then apply. Scalar editing requires the
actual advertised legacy limits. A receiver-routed endpoint cannot gain
flash-write eligibility through the stored format. The original device has
no stored per-stage lift-off field in this captured base-v1 layout. Physical
acceptance of the direct USB write and immediate runtime adoption remain open.

## Verification

The full workspace passed 1,380 tests (74 ignored) and strict all-target,
all-feature Clippy passed. The captured factory sector test verifies the
original five-button and scalar representation, a reversible DPI/rate draft
with exact bytes, and explicit rejection of a receiver-routed flash write.
Five disposable guest kernels (CachyOS current and LTS, Debian 6.12, Ubuntu
6.8 and Ubuntu 5.15) verified full-sector and directory replacement and
restoration through the unprivileged service. Each original SUPERLIGHT
emulation asserted 144 write reports and restored its original selection,
including changes to disabled, enabled and currently selected user slots.
The captured sector is retained as sector 1; the editable sector and directory
in the guest are generated fixtures.

The native X11 scalar editor and Wayland name/G-SHIFT editor completed 53
commands and 25 service requests in total. Both compared the complete exported
backup and confirmed one write request. Both private state directories were
removed. No physical device was written.

Integrated review regressions reject approval when either the physical USB
parent product or vendor differs, and retire an existing approval when its
parent product changes. Changing only the advertised button count in an
otherwise matching direct format-4 endpoint rejects a directory write without
sending flash frames. All five guest checks passed after this correction.
