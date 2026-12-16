# Release camera capture when the desktop minimizes Logilux

A private KWin 6.8.4 Wayland session drove Gear and the StreamCam Image page
against the generated camera fixture. A compositor script minimized the exact
Logilux window and confirmed the window's minimized state. The Wayland trace
showed frame callbacks stopping without a minimize request from Logilux. The
previous development build still had an active preview and had produced 54
frames five seconds after the minimize.

Logilux now tracks when it last drew the preview card. When three seconds elapse
without a redraw, the desktop logic stops the current session through the
normal preview Stop path. Compositor-reported visibility and the app's own
minimize button still stop capture immediately. A visible preview continues
while another window has focus and redraws continue.

| Check | Result |
| --- | --- |
| Focus a small dialog on KWin without minimizing Logilux | Preview remained active and delivered 36 more generated frames over 3.5 seconds |
| Minimize via KWin | Clean Stop confirmed 3.39 seconds after the minimize request, with no remaining active capture |
| Restore the window | The original capture stayed stopped until Start preview was clicked |
| Start and Stop again | Second Stop acknowledged, two captures released, no pending session |
| Repaint timing regression | A brief delay kept preview running, a fresh redraw reset the deadline, and an expired deadline stopped the session |

The test used generated video and a private service socket. External minimize
with a physical camera and compositor-specific behavior outside the tested
KWin session remain unverified.
