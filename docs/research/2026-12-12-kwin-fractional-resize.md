# KWin Wayland window resizing at 100% and 125%

A private KWin 6.8.4 Wayland session reproduced a startup size issue in the
released 0.23.0 AppImage. At 125% scaling, an output with 2000 × 1250 physical
pixels offered a 1600 × 1000 logical area. KWin sent a surface scale of 1.25,
while the output reported an integer buffer scale of 2. Eframe uses that
integer scale for its clamp before the window is mapped, so Logilux opened at
about 1000 × 625. Its first drag increased the height to the 640-point minimum
even when dragging the east edge horizontally. [Eframe's startup clamp](https://github.com/emilk/egui/blob/0.38.0/crates/eframe/src/native/epi_integration.rs#L48-L59) · [0.23.0 download](https://github.com/jonasthim/logilux/releases/tag/v0.23.0).

The candidate applies a single correction when the fractional Wayland
surface reports its logical monitor dimensions. The correction fits the
1280 × 800 default within the available area. The first compositor configure
can still report the smaller size before assigning the window to an output.
Later frames leave window sizing to the compositor and the user's controls.
A regression test starts with a provisional integer scale and no monitor
dimensions, then supplies the fractional scale and dimensions together.

| Check | 100% | 125% |
|---|---:|---:|
| Startup after reading the monitor dimensions | 1280 × 800 | 1280 × 800 |
| Drag east edge | 1360 × 800 | 1360 × 800 |
| Drag southeast corner | 1420 × 840 | 1420 × 840 |
| Drag northwest corner | 1450 × 860 | 1450 × 860 |
| Drag to the minimum | 940 × 640 | 940 × 640 |
| Maximize, then drag an edge | 1600 × 1000 | 1600 × 1000 |
| Restore | 940 × 640 | 940 × 640 |
| Close | Clean exit | Clean exit |

The fixture used KWin's virtual output and changed the scale on that output
with `kscreen-doctor`. Synthetic pointer events drove the actual app grips and
title-bar buttons. A KWin script observed committed geometry, and the Wayland
trace showed four `xdg_toplevel.resize` requests at each scale. A private IPC
fixture served empty snapshots and allowed no device operations. [KWin geometry API](https://develop.kde.org/docs/plasma/kwin/api/) · [KDE input protocol](https://github.com/KDE/plasma-wayland-protocols/blob/cd65734cccdf2c60b2e446b0e6416400e697755d/src/protocols/fake-input.xml).

Openbox/X11 and Weston Wayland also passed their existing seven resize
checks. Mixed-scale physical monitors and hardware input remain open.
[GNOME Wayland coverage](2026-12-13-gnome-resize-and-pro-x2-routing.md).

The 0.56.0 candidate repeated all eight checks on KWin 6.8.4 at 100% and
125% with both the local development build and the checksum-verified GitHub
CI executables. It opened at 1280 × 800, reached the 940 × 640 minimum,
suppressed border drags when maximized, restored its size and closed cleanly.
The foreground profile fixture also verified executable and simulated Steam
links, a persistent override, fallback after compositor loss, selection
after KWin restarted and removal of the focus script when the service stopped.
[0.56.0 native CI build](https://github.com/jonasthim/logilux/actions/runs/49648284108).

## Move one window between two outputs

The public 0.62.0 AppImage and the local 0.63.0 rehearsal AppImage passed
in a private KWin 6.8.4 session with two virtual outputs. Both outputs
reported 2000 × 1250 physical pixels. The left output used 100% scaling
and the right used 125%, giving the right output 1600 × 1000 logical
points. The 0.62.0 AppImage matched its published SHA-256. Both AppImages
used their normal FUSE launch path.

Each binary opened once on each output. The same window then moved to the
other output and back using the title bar. The Wayland traces recorded
preferred-scale events of 120 → 150 → 120 and 150 → 120 → 150. A
KWin script recorded the committed logical geometry in every case.

| Check | Starting at 100% | Starting at 125% |
|---|---:|---:|
| Startup and first title-bar move | 1280 × 800 | 1280 × 800 |
| Native east resize on the other output | 1340 × 800 | 1340 × 800 |
| Maximize on the other output | 1600 × 1000 | 2000 × 1250 |
| Restore and move back | 1340 × 800 | 1340 × 800 |
| Drag to the minimum on the original output | 940 × 640 | 940 × 640 |

Each run recorded two native resize requests and closed cleanly. The
session used synthetic pointer events and empty device snapshots. Physical
monitors and GNOME moves between differently scaled outputs remain open.
