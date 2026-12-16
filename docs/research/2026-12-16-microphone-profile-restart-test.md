# Verify microphone restart after returning to the active profile

In a hosted Wayland test, the desktop showed the saved Robot settings and the
preview status still reported Giant as applied. The fixture returned to the
Desktop profile and targeted the center of **Restart microphone**. The Wayland
trace places the press and release in the same compositor millisecond. The
fake service recorded no RestartMicrophone request. All earlier Start, save
and profile-selection assertions passed.

The executable from that run passed the original flow twice in local Weston.
The native fixture now presses the same OCR-located control for 80 ms to model
a regular mouse click. It checks the resulting applied voice and verifies the
request used the same device-associated input as Start. The three save
requests, one restart request and zero Stop or device Apply requests are still
asserted. The adjusted flow passed on X11 and Weston using the checksum-verified
executable from the failed run.

[Hosted failure and diagnostic artifacts](https://github.com/jonasthim/logilux/actions/runs/49822069229/job/153514122729).
