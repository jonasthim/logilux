# Service responsiveness during firmware lookup

A private fwupd fixture delays its device inventory until the test releases
it. The 0.40.0 daemon could only finish a concurrent macro cancellation after
that inventory returned. The candidate completes cancellation while the
inventory is still pending. The check then returns the available firmware
version for the generated BRIO camera.

The worker performs the read-only lookup. The service keeps the client
socket and continues its normal loop. A duplicate check receives a busy
response while the first worker owns the lookup. The service verifies the
observed USB connection again before sending its answer. The fixture
changes the camera's USB device number at the same port and confirms that
the old request fails instead of reporting upgrades for the replacement.

Service tests exercise the timeout with a Unix socket pair. The service
sends one timeout and closes the reply, including when a result is already
queued at the expiry check. A stalled worker still occupies the lookup
slot. Its late result is discarded and frees the slot for the next check.

The desktop worker sends this single read on a separate socket and keeps
ordinary requests moving. The worker fixture holds the lookup, completes
macro cancellation, rejects a duplicate, and discards a reply after the
device topology changed. The next request can return normally. The desktop
fixtures also hold the reply and check the pending label.

The physical StreamCam and PRO X 2 LIGHTSPEED returned the same **Not listed**
result from the host fwupd service in 0.40.0 and in the candidate. Their
read-only checks made no firmware changes. The published build also read
all 17 StreamCam video controls and read bootloader 0.02 from the receiver
and headset. The positive upgrade result remains synthetic.

The fixture uses `bwrap`, `dbus-run-session`, Python D-Bus bindings and
PyGObject. It supplies its own bus and USB inventory.

```sh
cargo build --locked --bin logilux
python3 tests/firmware_updates_concurrency.py target/debug/logilux
```
