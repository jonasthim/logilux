# G203/G102 LIGHTSYNC onboard profile geometry

The catalogue maps USB `046d:c092` to G203 LIGHTSYNC. An independent G102
LIGHTSYNC capture for the same product identifies format 4, with one user
slot, six buttons and sixteen 255-byte sectors. The captured payload header
is `01 04 01 01 01 06 10 00 ff 0a 01`; the capture was made in host mode.
Its saved directory has one enabled entry at sector `0001`, followed by the
end marker. The raw sector's CRC is `6827`, and its SHA-256 is
`73f02cf7df648b902304702f149d27dc9be5171e17bcdffd1ba730c0116bc857`.
The profile has three stored scalar stages (50, 2000 and 1600 DPI), a 1000 Hz
rate, and the name `PROFILE_NAME_DEFAULT`. The name starts at offset `a0`.
[Independent pinned capture and decoding tests](https://github.com/OpenMouse-Project/mouse-protocol/blob/95f7226c16b68b509493c32992392b0ca5f9730a/src/drivers/logitech/onboard-profiles.test.ts#L272-L300).

The existing native REA evidence establishes the selected-profile sector write
path. [Active write reference](2026-12-21-onboard-active-write-reference.md).
The implementation allows this identity and geometry only on a verified direct
wired connection. The sole positively flagged slot is editable after a live
onboard mode read. Selection or disabling the only slot is unavailable. The
service checks the original directory, sector, current profile, connection,
and current mode before and after the write. Scalar controls additionally
require the device's live supported DPI and USB report rates. This capture
supports the layout and the generated unit fixture; direct physical writes
and immediate runtime adoption remain unverified.

## Verification

The full workspace passed 1,379 tests (74 ignored) and strict all-target,
all-feature Clippy passed. The captured-sector unit replay edits scalar DPI
and report period, name and a normal G-SHIFT trigger together, then restores
all 255 original sector bytes. The exact same single-slot write and restoration
ran through the ordinary service and UHID/hidraw in five disposable Linux
kernels (CachyOS current and LTS, Debian 6.12, Ubuntu 6.8 and Ubuntu 5.15).
Each run asserted 36 flash reports for the LIGHTSYNC sector, no selection
commands, an unchanged directory and a successful final read. The guest
fixture also waits for the created device node before changing its permissions,
resolving a race observed in the Ubuntu 6.8 guest.

Native X11 and Wayland completed 52 fixture commands and 28 service requests
in total. Both compared the exported draft with the independently recomputed
sector and verified one confirmed active-slot write request followed by an
automatic device read. Both fixture state directories were removed. The desktop
screenshot uses generated data. There were no physical hardware writes.
