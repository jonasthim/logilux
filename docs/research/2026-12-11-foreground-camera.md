# Foreground camera settings

A linked profile has an explicit camera opt-in. The service uses the same
two-second bounded worker as manual Apply and Image adjustment. A single
camera connection and its stable values are captured before applying
the saved map. The worker verifies those values and the connection again
before writing. Final readback and the actual writes identify the settings
to restore. Automatic exposure, white balance and focus may generate
temporary values. Restoration sets their previous modes before restoring
values that were manually controlled at baseline.

The desktop reserves the camera while editing. If an automatic profile
owns the camera, the service restores its baseline before acknowledging
the reservation. The editor then reads fresh controls. The reservation
is renewed while the editor is focused or has outstanding live edits. It
expires if the desktop goes away. The reservation heartbeat leaves
Save and Discard available. A lost connection or a detected external
change prevents an old restore from overwriting the new value. The
service reports incomplete results in diagnostics. A forced termination
can interrupt automatic restoration.

A private camera service fixture verified apply, baseline restoration
before editing, a newly observed manual baseline and refusal to restore
onto a replacement connection. Mode tests use synthetic control metadata.
No live capture is opened by this workflow. Physical camera acceptance
and library-wide camera behavior remain open.

Private X11 and Weston Wayland desktop tests each completed 14 commands for
profile opt-in and 14 for the edit handoff. They verified that a pending
reservation keeps the controls unavailable, successful release refreshes
them, and Discard restores the fixture values. The test recorded no
hardware writes. The profile screenshot uses synthetic data.

The service samples USB video inventory alongside its existing one-second
device connection check. A camera appearing or re-enumerating while the
app stays focused gets a fresh read and a new baseline. The inventory
observation schedules the work and the helper still checks the exact open
connection. The synthetic service test covers initial absence and direct
replacement on the same port between observations. On focus loss, the
replacement restores its own baseline. A USB fixture separately verifies
that an unchanged saved device ID can have a different connection token.
