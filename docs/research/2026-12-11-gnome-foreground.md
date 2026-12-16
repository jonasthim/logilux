# GNOME Wayland foreground application profiles

The Profiles editor installs the bundled **Logilux App Profiles** extension
into the current user's GNOME Shell extension directory. Its two files are
staged together, so GNOME discovers them only after a complete installation.
Repeated installation verifies the existing bundle. A different extension
under the same ID is preserved. After signing in again, enable **Logilux App
Profiles** in GNOME Extensions. The equivalent command is
`gnome-extensions enable logilux-app-profiles@jonasthim.github.io`.

The extension exports a read-only D-Bus method from the GNOME Shell process.
It returns the compositor display name and the current focused window's PID.
Logilux pins the unique Shell bus owner, checks the user and process namespace,
and matches the returned display to the service's Wayland display before
using an observation. PID 0 represents no focused application. The Shell
extension returns PID 0 in the overview and on a locked desktop and removes
its D-Bus object on disable. The service uses its existing executable and Steam
App ID matching and fallback rules.
[GNOME extension lifecycle](https://gjs.guide/extensions/topics/extension.html)
and [Mutter window PID implementation](https://github.com/GNOME/mutter/blob/46.0/src/core/window.c).

Mutter 46 obtains Wayland client PIDs from the connection's credentials
and queries XRes for Xwayland client PIDs. The extension sends the two values
through the local user session bus. Window titles and program arguments are
outside that interface.
[Wayland client PID](https://github.com/GNOME/mutter/blob/46.0/src/wayland/meta-window-wayland.c)
and [X11 client PID](https://github.com/GNOME/mutter/blob/46.0/src/x11/window-x11.c).

The same Ubuntu 22.04-built Logilux binaries passed on GNOME Shell 46.0
in Ubuntu 24.04 and GNOME Shell 50.1 in Ubuntu 26.04, both in private
software-rendered Wayland sessions. The fixture uses a generated GTK
Wayland window and a generated Xwayland terminal. Its test-only extension
focuses those windows through GNOME Shell and the production extension
observes the resulting focus. Each run verifies executable and simulated
Steam links, a persistent profile, overview fallback, extension disable
and re-enable, rejection of a different display, window exit, Shell restart
and private session cleanup. Live game launches and physical device
transitions remain open.
[Ubuntu 26.04 GNOME version](https://documentation.ubuntu.com/release-notes/26.04/summary-for-lts-users/).

The 12-command Weston fixture runs the desktop installation flow twice and checks the
actual installed files, private cleanup and absence of profile or hardware
writes. The native app contains both extension files, so the setup is the
same for AppImage, native packages and local builds.

The 0.56.0 candidate repeated the foreground check on GNOME Shell 46.0 and
50.1. The 46.0 run used the checksum-verified GitHub CI executables for the
release pull request. Wayland and Xwayland windows selected their linked
profiles, the simulated Steam link took priority, and a persistent profile
overrode both. The service returned to its fallback in the overview and
when an application exited. It ignored observations from a different
display, resumed monitoring after the extension was enabled and recovered
after a Shell restart. Each test used a container with no network and
removed its private state afterward.
[0.56.0 native CI build](https://github.com/jonasthim/logilux/actions/runs/49648284108).
