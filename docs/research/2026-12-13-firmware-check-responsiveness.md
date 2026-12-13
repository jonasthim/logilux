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

The fixture uses `bwrap`, `dbus-run-session`, Python D-Bus bindings and
PyGObject. It supplies its own bus and USB inventory.

```sh
cargo build --locked --bin logilux
python3 tests/firmware_updates_concurrency.py target/debug/logilux
```
