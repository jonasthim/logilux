# Automatic Gear reads on the physical StreamCam and PRO X 2

The GitHub-built Logilux 0.64.0 AppImage preview at
`a4004cc3ea4c1f1c18c9a1c372faae1964e5de92` opened Gear with fresh private
state on X11/Openbox and native Weston Wayland. Both desktops used a
separate real Logilux service with the physical StreamCam `046d:0893` and
PRO X 2 LIGHTSPEED receiver `046d:0af7`. The test confirmed the Wayland
surface rendered a frame through the compositor.

Each app sent one automatic device-read request per connected model. The
service read 18 StreamCam controls with current values and returned PRO X 2
battery, sidetone, sleep timer and all five onboard EQ bands. Gear showed
both **Hardware read verified** badges, the camera control count and the
battery percentage from that session's receipt. The receiver returned
24% in the verified X11 session and 52% in the verified Wayland session.
This check verifies delivery and display of those readings. Battery
measurement accuracy and the cause of the different readings remain open.

The private relay forwarded the app's reads to the real daemon and checked
the replies. It saw no manual read, settings write or capture request. The
app was opened without sending pointer or keyboard events. The helper
stopped the isolated service and confirmed that its socket was removed.
No device was disconnected during these startup checks. Physical hotplug,
a sleeping headset, other camera models and audio routes are outside this
check.

The public 0.64.0 AppImage repeated the startup check on X11 and Weston
Wayland. Each run read both devices once and showed both verified badges.
The receiver reported 31% in both public-build sessions.
[Release acceptance](2026-12-16-0.64.0-release-acceptance.md).
