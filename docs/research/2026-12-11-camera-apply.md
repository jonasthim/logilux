# Apply saved camera settings

The existing **Apply to device** operation verifies the saved profile revision
in the service. An owned camera-control helper then resolves the selected
device and performs the batch on its validated file descriptor. The two
second helper deadline and cleanup path cover the whole operation.

Mode controls run before values that depend on those modes. Each write
requires current control metadata and immediate readback. A final read
checks all candidate successes against the current camera values. This
detects a later write that changed an earlier control. Connection proof
is rechecked before a write and after final readback. If the helper
loses its response, the app requests a refresh before retrying.
Foreground application records a successful driver write even when immediate
readback fails. If the final read reports the requested value, the controller
can retain the previous value for restoration. The report still shows the
immediate readback failure.

Synthetic driver tests verify mode ordering, loss of a connection between
writes and a later setting invalidating an earlier readback. Private
service tests verify a stale saved revision produces no worker and a
reply with a mismatched device ID reports an uncertain result. The
existing reversible live-control helper tests cover cleanup and stalled
driver behavior. Physical saved Apply on the new helper and automatic
camera profile activation remain open.
