# Private Wayland desktop acceptance

The unchanged 0.8.1 Rust desktop renders as a native Wayland client on a private
Weston 15.0.1 X11/Pixman/kiosk session. Its environment has no `DISPLAY` or inherited
Wayland socket; the client log records registry traffic and an attached buffer.
Rendered content is checked separately through the private compositor output.

The initial 19-command baseline reads draft JSON and a redacted support report using
`wl-paste`, including navigation after the reader briefly takes focus. The expanded
43-command sequence copies a draft named `Åäö — voix`, reads its exact UTF-8 JSON,
then pastes external JSON offered by a private foreground `wl-copy` into Import.
The fixture checks the complete received body, fresh identity and Robot character
setting, with exactly one import and zero save/device/macro/microphone operations.
Draft, import and report dialogs are captured at both sizes. The existing
40-command recovery flow also passes on Wayland: failed save, retry, separate
recovery copy, report and draft clipboard reads, modal keyboard guards and both
1280x800 and 940x640 windows. No device, macro or microphone operations run.
Weston's software pointer is moved clear before captures so it cannot obscure
button text during OCR. The same helper preserves the existing X11 recovery40,
character49, input27 and retry26 flows, with exact request assertions.

`tests/test_native_session.py` deliberately fails compositor startup after Xvfb
has started, then checks that the display was reaped and descriptors closed.
An injected X11 client connection failure initially escaped cleanup; the regression
now verifies failed completion, removed private state and a reaped display after
the whole setup was moved under the cleanup guard. Normal fixture results record
private state removal and successful completion.
The initial backend check failed against the earlier X11-only harness before the
Wayland helper was implemented. A listening compositor socket alone is insufficient.

Local tools: Weston 15.0.1, wl-clipboard 2.3.0 and Tesseract 5.5.5. Weston was
extracted without installation from the official Arch package archive; its SHA256
was checked against the installed repository database. A local wrapper selects
its extracted modules/libraries through `LOGILUX_WESTON_BINARY`. CI uses its distro
packages. All displays, clipboard clients and state directories are private;
the user's desktop, clipboard, existing preview and physical devices are untouched.

This establishes a reference compositor baseline. KWin 6.8.4's nested X11 backend
requires DRI3 1.2, unavailable in Xvfb; it exited despite creating a socket, so no
KWin acceptance is claimed. GNOME, physical GPU/input, live speech and individual
calling applications still require their own acceptance. Synthetic IPC verifies
desktop intent; actual service and hardware behavior retain their separate tests.
The Rust CI workflow installs Weston/wl-clipboard and explicitly runs both Wayland
sequences. Failures retain compositor/client/clipboard logs, captures and fixture
results. The release packaging workflow retains its existing X11 defaults and
Ubuntu 22/glibc 2.35 build baseline. No product Rust code, schema, IPC, version or
published 0.8.1 artifact changes in this acceptance branch.

The downloaded published 0.8.1 AppImage also passes the same 43-command native
Wayland clipboard/import flow. Store and character-persistence tests pass
(20 tests); both release-packaging contracts, three OCR selector tests and the
three cleanup tests pass. Published package provenance and checksums remain
recorded in the [0.8.1 acceptance](2026-12-08-microphone-continuity-acceptance.md).

Final review added the distinct saved-export route: one `ExportProfile`, then an
actual clipboard read matching the persisted ID, revision and complete body.
Owned process-group cleanup now handles an already-exited launcher and a child
that ignores SIGTERM, with both cases reproduced before the fix. A writable long
`TMPDIR` also reproduced an AF_UNIX bind failure; the fixture now uses a short
private `/tmp` runtime and guards socket setup as part of cleanup. Three cleanup
tests cover those cases plus compositor/display startup failure.

Delivery: [PR9](https://github.com/jonasthim/logilux/pull/9) merged as
`bebb9825f4491921dcd60dc7c066519ec33afca2`. Final Rust CI48088307370/48088290408
and package install/remove CI48088307420 passed. Both feature branches were
deleted. No release was published for this test/docs-only change.
