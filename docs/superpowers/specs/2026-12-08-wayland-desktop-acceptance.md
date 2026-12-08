# Existing desktop acceptance on Wayland

Continue the authorized 1.0 quality loop without adding product features. Verify
current native Rust rendering and clipboard copy/paste through a real Wayland
connection, using only private synthetic fixtures. Published 0.8.1 remains frozen.

Use a private Xvfb display with Weston's X11 backend, Pixman renderer and kiosk
shell. XTest events go only to this private parent display; Logilux must connect
to the child Wayland socket with DISPLAY absent. Existing fixture IPC remains
synthetic/current wire7. Real clipboard consumers/producers connect only to that
private socket, never the user's compositor or clipboard. App/service state and
runtime paths are private and short enough for Unix sockets. No physical input,
audio capture, device writes or real preview changes. Owned processes are cleaned
on normal exit and failed startup. Existing X11 fixture behavior stays the default.

The local KWin 6.8.4 nested X11 backend requires DRI3 1.2+, unavailable in Xvfb.
Socket creation alone did not establish compositor health; the process exited.
A checksum-verified unprivileged Weston 15.0.1 tool archive passes an actual
private Wayland registry round trip with Pixman. No system installation is needed
for local QA. CI can install its distribution's Weston and wl-clipboard tools.
This proves a reference-compositor baseline, not KWin/GNOME/hardware compatibility.

Acceptance must establish all of:
- The actual app renders through Wayland, with no silent X11 fallback.
- Existing profile/draft/report Copy reaches the operating-system clipboard.
- UTF-8 data is preserved, including a non-ASCII profile name.
- External clipboard JSON pastes into the existing Import dialog and reaches the
  intended import request without accidental hardware/macro/audio operations.
- Both supported window sizes remain usable; dialogs and keyboard routes work.
- Startup failure and normal shutdown leave no owned compositor/client processes.

If a product defect is reproduced, fix that existing behavior with a regression
and updated docs; do not broaden features or declare success from fixture state
alone. Version/release a new patch only if product behavior changes. Otherwise
merge acceptance tooling/docs without replacing published artifacts or notes.
