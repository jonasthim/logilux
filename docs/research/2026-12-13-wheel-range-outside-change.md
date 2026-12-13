# Preserve outside wheel range changes

A service fixture uses a wheel with a 540° fallback and a 720° linked
profile. An outside writer puts 650° into the same driver's range attribute
while the linked profile owns 720°. The previous service restored 540° on
focus loss. The candidate leaves 650° when focus is lost or the service
shuts down, and releases the profile's ownership.

The service checks the connection and the current value of the driver range
before it attempts a restore. A successful write owns its readback value. If
readback fails after a write may have begun, the possible values are the
attempted value and the previous value if it already belonged to the
profile. The driver worker rechecks the live value before the write.

A private X11 session exercised the normal service socket and foreground
application monitor with the same simulated wheel. The downloaded 0.40.0
AppImage restored 540° in both cases. The candidate kept 650° after focus
loss and 660° after service shutdown. A fresh activation between the two
cases still applied the linked 720° range. No physical wheel was connected
to the test namespace.

```sh
cargo test --locked --lib foreground_range_retires_restoration_on_replacement_and_reapplies_to_the_new_connection
cargo test --locked --lib uncertain_wheel_write_owns_only_possible_profile_values
```
