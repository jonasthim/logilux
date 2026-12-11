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
readback and receiver identity checks. Automatic application on profile
switch and physical coverage of the updated path remain open.
