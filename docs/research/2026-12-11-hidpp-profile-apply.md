# Bounded HID++ profile application

The service's explicit Apply path takes a fresh HID interface observation.
It checks the same interface before opening and after the protocol identity
check before sending settings. Paired receivers also require a matching
unit identity. A registry read refresh is retained only while the same
connection remains present.

An absolute six-second service budget covers opening the interface, the
identity check, settings transactions and any follow-up hardware reads.
Individual commands retain a 350 ms limit inside the overall deadline.
The service can return partial results, with success requiring the existing
per-setting verification. A reply received after the command deadline fails
the current session. If the operation is already expired, the transport
receives no new request.

The transport and sysfs tests simulate a late packet, an expired operation
and reuse of the same HID node name with matching device text. The existing
captured-wire tests exercise DPI, report-rate and lighting commands, plus
readback and receiver identity checks.

## Application activation

The linked profile has an explicit opt-in. The service compares only DPI,
polling rate and lighting for devices configured in both the foreground
and fallback profiles. It waits for the focus target to settle for 350 ms.
One control is attempted at a time through the same bounded HID++ path.
Existing onboard mode prevents an automatic write. An unavailable or
failed setting is reported in Diagnostics and backs off before retry.
An uncertain write is still eligible for restoration. Connection changes
invalidate confirmed values. When the linked app loses focus or the
service exits cleanly, it attempts to restore the saved fallback.

A service fixture with a recording backend verifies that rapid focus
changes cause zero writes, a settled focus sends a single DPI change, and
leaving restores the fallback DPI. State tests verify the retry backoff,
reconnection and graceful shutdown. A private X11 daemon follows a real
fixture window and reports a scheduled write for a synthetic disconnected
mouse. The desktop opt-in is saved only by an explicit profile save.
The downloaded 0.15.0 AppImage executable refused the candidate's schema
7 database. A byte comparison confirmed that the opted-in database
remained intact.
Automatic hardware acceptance on physical mice and keyboards, restoring
disconnected hardware after service exit, and automatic audio and camera
settings remain open.
