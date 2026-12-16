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
Connection changes invalidate confirmed values. On focus loss or service
shutdown, the service checks the live DPI and polling rate on the same
locked HID++ connection before restoring the saved fallback. It preserves
a changed value, including an independently changed Y axis. After an
ambiguous write it can restore a matching attempted value or a preceding
readback already owned by the profile. The service rechecks the physical
connection and paired unit immediately before each numeric write and
before each lighting zone. It checks them again after the last acknowledgement
or readback before recording success. An unreadable identity defers a write
that has yet to start. A confirmed replacement releases the displaced unit's
control record.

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


## DPI and polling rate release verification

A simulated HID++ mouse switched from 800 DPI and 1000 Hz to 1600 DPI and
500 Hz through the existing profile controller and transport. One run
restored both axes and the polling rate during shutdown. In another run,
outside changes to Y and the polling rate remained after loss of focus.
The test records each setter and verifies that the two outside values
receive no restore packets even when the saved fallback is unsupported.
When a value is still owned, the fallback must be supported before the
service verifies the connection and sends the write.

```sh
cargo test --locked --lib foreground_mouse_restores_only_still_owned_axes_and_polling_rate
```

A generated transport loses DPI and polling-rate setter replies and returns
incorrect readback in separate runs. Releasing the profile restores the
attempted values and any still-owned preceding values. An unrelated prior
value, an outside polling-rate change, and a change to only the DPI Y axis
are preserved.

```sh
cargo test --locked --lib uncertain_mouse_writes_restore_only_values_the_profile_may_own
```

A second simulated receiver changes its unit after the DPI or polling-rate
read and between two lighting zone writes. The replacement receives no
setter. The fixture checks the guard after the current-value read and again
before sending the second zone.

The fixture also replaces the paired unit as the final lighting setter
replies, and in separate runs as the DPI and polling rate setters reply.
The former implementation accepted the completed lighting replies as a
successful change to the original device. With the final identity check,
all three completed transactions report a connection change and leaving
the app schedules no stale fallback write. The fixture uses generated
HID++ replies and does not change a physical device.

```sh
cargo test --locked --lib automatic_mouse_profile_checks_the_paired_unit_through_the_last_reply
```
