# Private Wayland desktop acceptance

The unchanged 0.8.1 Rust desktop renders as a native Wayland client on a private
Weston 15.0.1 X11/Pixman/kiosk session. Its environment has no `DISPLAY` or inherited
Wayland socket; the client log records registry traffic and an attached buffer.
Rendered content is checked separately through the private compositor output.

The 19-command baseline reads draft JSON and a redacted support report using
`wl-paste`, including navigation after the reader briefly takes focus. The existing
40-command recovery flow also passes on Wayland: failed save, retry, separate
recovery copy, report and draft clipboard reads, modal keyboard guards and both
1280x800 and 940x640 windows. No device, macro or microphone operations run.
Weston's software pointer is moved clear before captures so it cannot obscure
button text during OCR. The same helper preserves the existing X11 recovery40,
character49, input27 and retry26 flows, with exact request assertions.

`tests/test_native_session.py` deliberately fails compositor startup after Xvfb
has started, then checks that the display was reaped and descriptors closed.
Normal fixture results record private state removal and successful completion.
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
UTF-8 external paste/import and CI integration are the next acceptance task.
