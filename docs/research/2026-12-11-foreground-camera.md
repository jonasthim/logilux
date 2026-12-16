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
No live capture is opened by this workflow. The physical check below covers
StreamCam brightness, focus, exposure and white balance. Other camera models
and physical replacement still need verification.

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

An in-flight restore retains the original baseline. After an interrupted
write or failed readback, the controller rereads the connection and control
values. It retries only with a fresh guard covering the original profile
values and the relevant mode. Unreadable values retain the pending restore
for that group while other verified controls can return to baseline. A definite disconnect, replacement or
outside value change releases the affected setting and its mode dependencies.
The service restores other verified settings on the same connection before
Image editing proceeds.
The service fixture interrupts a restore, checks that the editor is still
waiting, and verifies that the original values return when the helper recovers.
Controller tests cover partial restoration and a mode write that exposes a
previously unreadable manual control.

A foreground mode change includes a baseline for the currently writable
manual control, even if the linked profile only saves the automatic mode.
Missing or volatile readings prevent the profile from applying that mode.
The worker compares the manual value again immediately before the write.
The restore can still return a control to its original automatic mode where
there was no manual baseline. A service fixture presents unreadable manual
focus and verifies that the profile leaves autofocus unchanged. Driver
fixtures cover changed, unreadable and newly available values at the write
boundary, plus restoration to the previous automatic mode.

## Dependent settings and mode changes

Synthetic camera batches reproduced two writes that used an outdated mode.
Exposure time remained writable after an outside application changed from
shutter priority to manual, and it stayed writable when an outside change
followed Logilux's verified mode write. A guarded batch now reads the
relevant mode immediately before changing the dependent setting. If the
mode is unreadable or has changed, it reports the affected setting and
continues independent writes. Exposure time still applies when the
baseline or the verified mode stays current. These cases use generated
control values.

The production helper allows an independent write when a manual reading
changes or disappears after profile preparation. It checks the original
manual reading before the mode write, then skips a dependent write if the
mode is unavailable or the helper cannot establish a reversible manual
baseline. Tests with exposure and brightness verify this through the
helper's regular apply path. If the driver exposes a mode, the helper
requires a verified baseline or a mode change confirmed by the current
batch. A stable read-only mode can serve as the baseline. A driver that
exposes only the manual setting can still apply that setting. The same
changed manual baseline still prevents a restoration attempt.

## Physical StreamCam profile switching

The checksum-verified 0.64.0 AppImage preview built from
`cf7b56e25252060ea4db333163c81b34b3569591` ran its normal device service
in separate private X11 and KWin 6.8.4 Wayland desktops. Each service
started with its own profile database. A profile linked to a test window
saved one setting for a physical StreamCam (`046d:0893`), raising brightness
by one driver step from 128 to 129. The test read the value directly through
V4L2 after every transition and checked the original USB connection before
each measurement.

| Transition | X11 | KWin Wayland |
| --- | ---: | ---: |
| Initial value | 128 | 128 |
| Linked window becomes active | 129 | 129 |
| Linked window loses focus on X11 or exits on Wayland | 128 | 128 |
| Linked application becomes active again | 129 | 129 |
| Desktop profile is made persistent | 128 | 128 |
| Persistent override is cleared | 129 | 129 |
| The service grants the Image editor reservation | 128 | 128 |
| The editor reservation is released | 129 | 129 |
| Service shuts down normally | 128 | 128 |

The test requested and released the reservation through the same service
command the Image page uses. The service acknowledged the reservation
after restoring the baseline and reapplied the linked value on release.
Normal shutdown restored the baseline on both desktops. The checks used
service protocol 33 and profile schema 11. They used control readback only,
with brightness as the sole changed setting in these runs.
[GitHub package preview](https://github.com/jonasthim/logilux/actions/runs/49794641244).

## Physical StreamCam dependent controls

Separate private X11 sessions started from a readable manual baseline for
each control. One linked profile enabled the corresponding automatic mode.
When focus left that profile, the service restored manual mode and the
original manual value. A second linked profile changed the manual value by
one step. The service restored the baseline again on focus loss.

| Control | Automatic mode verified | Manual baseline | Linked manual value | Value restored on focus loss |
| --- | --- | ---: | ---: | ---: |
| Focus | Continuous autofocus | 30 | 31 | 30 |
| Exposure time | Aperture priority | 300 | 301 | 300 |
| White balance temperature | Automatic white balance | 5238 | 5239 | 5238 |

The checks used V4L2 control readback on the original connection. After
each private service stopped, the test restored the camera's original
automatic mode and confirmed its original reported value. Actual device
replacement and outside changes during the write still need physical checks.

## Restore settings independently after an outside edit

The 0.64.0 package preview applied brightness and contrast at 129 to a
physical StreamCam from a private X11 application profile. A separate
V4L2 client set brightness to 130. The release guard preserved 130 but
also left contrast at 129 instead of its original 128. Refocusing used
130 as the new brightness baseline. The test cleaned up both settings
and verified the starting values without opening a capture stream.

The controller can drop the affected controls from a guarded retry and
restore the remaining settings on the same connection. A skipped mode
also skips the associated manual value, and an outside edit to that
manual value skips the mode that could overwrite it. Before writing a
mode, the worker verifies previously observed manual values again. If a
mode or manual value was unreadable, the existing confirmation path still
applies. Diagnostics reports when outside changes were kept.

The local candidate left brightness at 130 and restored contrast to 128
on focus loss without an Image reservation. Diagnostics reported the
retained outside edit. Refocusing reapplied 129 to both settings. A second
focus loss restored the new baseline of 130 and 128. The test stopped the
private service and verified cleanup at the original 128 and 128.
Separate X11 tests on the same camera verified the original manual focus,
exposure and white balance after applying profiles that changed a mode or
one manual step. No test opened video capture. The focused camera suite
passed 64 tests. A simultaneous outside change during an individual ioctl,
physical replacement and additional camera models remain unverified.

## Restore readable settings during a control read failure

A private X11 daemon on the physical StreamCam received an injected I/O
error for contrast reads only. An independent V4L2 reader measured both
controls directly. The previous build held brightness and contrast at 129
until the error cleared. The candidate restored brightness to 128 while
contrast was still unreadable to the daemon and still measured 129.

An outside client then set brightness to 129 again. Once contrast reads
resumed, Logilux restored contrast to 128 and left brightness at 129. The
service cleared the pending restoration diagnostic. Test cleanup verified
both original readings at 128. No capture stream was opened. The error was
injected in the test process and the camera stayed connected.

A controller regression also holds exposure unreadable while brightness
returns to baseline. The pending retry keeps exposure and its mode together
and excludes brightness after its restoration is confirmed.
