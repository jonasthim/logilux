# Active onboard profile write review

A current-slot write can reach the device even if its acknowledgement or
full-sector readback is lost. Each attempted active-slot write with an outcome
other than a matching unchanged response now retires the device's cached
live HID++ controls and verification proof, then requests a read-only refresh.
The original connection-bound onboard backup can still be read or copied, even
when the subsequent automatic read fails or omits its onboard mode field. The durable service
reservation still requires reconnecting when the flash outcome is uncertain.

The G502 LIGHTSPEED guest replay now dispatches actual service requests with
each of four separately established ownership conditions: an active macro
reservation, a persisted diversion recovery, a persisted mouse script input
route, and a pending native mapping recovery. In each condition, a write to
the active slot is rejected. Once another slot is enabled, changes to that
slot are rejected too. Rejected requests retain their connection-bound approval
and do not reserve a flash write. In the disabled-slot phase, every owner
permits a real edit and restoration. The fixture checks the entire directory,
sector and original selection, and asserts precisely 324 flash reports (144
from the original replay, 144 from the four disabled edits and restorations,
and 36 to enable and disable the test slot). This total excludes any flash
commands from blocked writes. All journals and the macro worker are retired
before the existing service replay continues.

## Verification

The full workspace passed 1,380 tests (74 ignored) and strict all-target,
all-feature Clippy passed. All five disposable kernels completed the expanded
HID replay with `LOGILUX_GUEST_EXIT=0` and the input-owner assertion. Native
X11 and Wayland each verified an unconfirmed active-slot write, subsequent
automatic read, manual backup refresh, and the still-present reconnect notice.
The private fixture state was removed, and no physical hardware was written.

The integrated review also exercises subsequent automatic reads that fail
(Wayland) or omit the optional onboard mode field (X11). Both private desktop
cases copied the original complete backup, requested a fresh read, and
retained the reconnect notice with no second write. The two cases completed
44 commands and 28 service requests in total with no retained fixture state.
The five exact-version guest checks and strict Clippy passed after the USB
identity correction.
