# Steam application profile links

A saved profile can link to an absolute executable path or an explicit
Steam App ID. This allows different games that share a launcher or Proton
executable to use different profiles. A unique matching Steam link wins over
an executable link. Conflicting links use the manual fallback. The persistent
profile keeps its existing priority.

The desktop picker reads local Steam manifests, including external library
folders, without starting Steam or making network requests. Selection writes
the app ID to the profile draft. The user saves the draft explicitly. Only
the chosen ID is added to the profile.

The service checks the local foreground process on X11 and KDE Plasma 6
Wayland. It reads a bounded copy of the process environment only when a
Steam link is saved. It considers `SteamAppId`, `SteamGameId` and
`STEAM_COMPAT_APP_ID`, and requires the visible identifiers to agree on a
positive 32-bit App ID. Environment values and library paths are excluded from
diagnostic output. Valve's Proton code documents the [compatibility app ID](https://raw.githubusercontent.com/ValveSoftware/Proton/proton_11.0/proton#L1332),
[game ID](https://raw.githubusercontent.com/ValveSoftware/Proton/proton_11.0/proton#L1729)
and [app ID](https://raw.githubusercontent.com/ValveSoftware/Proton/proton_11.0/proton#L1908).

Private X11 testing focused two windows from the same executable with
different App IDs, then verified native-path fallback. The private KWin
fixture focused a native Wayland client with matching Steam variables,
verified the linked profile and returned to the native profile on exit.
Rust fixtures cover conflicting or invalid App IDs, duplicate links,
multiple library folders, and malformed, mismatched and uninstalled app
manifests. The 17-command desktop picker fixture passed on X11 and Weston
Wayland. It filtered two synthetic games by App ID, cancelled without
saving, and verified that choosing and saving generated exactly one
`SaveProfile` for `steam:971234` with no hardware writes.
The Proton process checks below were added after these initial fixtures.

Both focus fixtures restart the daemon with a linked app already focused.
The X11 fixture observes the monitor thread before the first IPC request.
The current KWin fixture observes the window subscription before connecting
to the service. Then each fixture verifies the Steam-linked profile. The checks failed against the previous build and passed after the
service began configuring its monitor at launch.

## Keeping a KWin focus observation tied to one process

The service opens the process directory when KWin reports the focused
window. Subsequent samples for that observation read the executable and
Steam ID through the same directory descriptor. When the original process
exits, its link becomes unavailable until KWin reports the new focus.

A Rust fixture replaced a generated process directory with a second
process at the same path. The original observation retained its executable
and Steam ID while its directory remained readable, then returned no match
when the directory was removed. A new observation resolved the replacement.
The private KWin 6.8.4 session verified executable and Steam profile
selection, fallback after exit, and recovery after compositor and service
restarts. The private X11 foreground fixture also passed. Physical desktop
and Steam game launches remain open.

## Proton Windows processes on private X11 and Wayland desktops

The published 0.59.0 Debian binary selected two profiles for two copies of
the same generated Win32 window under Proton Experimental
`experimental-11.0-20261209-x86_64`. Both windows reported a
`wine64-preloader` process. The three App ID variables agreed on the first
synthetic ID for one window and the second ID for the other. Focusing each
window selected its own profile. The persistent override took priority,
the service recovered the focused profile after restart, and closing the
last window returned to the manually selected Desktop profile.

The X11 fixture used Openbox and Xvfb. A second fixture ran the same
two generated Windows windows through GE-Proton11-3 with its native
Wayland backend on KWin 6.8.4. The sandbox supplied the private Wayland
socket with no X11 display. Logilux selected each App ID and switched
to the executable-linked profile while native Wayland Konsole had focus.
Closing Konsole restored the second Proton profile. Persistent override,
service restart and returning to the desktop after exit also passed.

Both fixtures used `proton runinprefix` and disposable prefixes. They supplied generated App IDs and a generated Windows
executable, and ran the Proton children in a private network namespace
without a Steam account. This verifies the actual Windows window and process
boundary. Launches initiated from the signed-in Steam client remain open.
[Published build](https://github.com/jonasthim/logilux/releases/tag/v0.59.0).

## Reading KDE foreground state from Wayland

KWin 6.8.4 can return an occupied D-Bus path when a script is unloaded and the
loader reuses its numeric ID. With an earlier script unloaded and a later
one present, the published 0.62.0 binary reported application detection
unavailable. The D-Bus script interface exposes no script identity for that
path. [KWin loader source](https://raw.githubusercontent.com/KDE/kwin/v6.8.4/src/scripting/scripting.cpp).

The development daemon uses `org_kde_plasma_window_management` on a separate
Wayland connection. It accepts a peer in the local user and process namespace,
reads the compositor's active flag and owner PID, and retains the original
process directory. It ignores window titles, and resolves a linked profile
only for one reported active window. Loss of the window interface, socket or
compositor replies falls back to the manually selected profile. KDE sessions
that expose version 13 or later of the interface can use this transport.
[KWin window state source](https://raw.githubusercontent.com/KDE/kwin/v6.8.4/src/window.cpp)
· [Plasma window protocol](https://github.com/KDE/plasma-wayland-protocols/blob/master/src/protocols/plasma-window-management.xml).

The private KWin fixture left a gap in its script IDs and checked that a
retained script stayed loaded without running. It selected executable
and Steam-linked profiles, applied a persistent override and restored
the fallback when the window exited. Freezing the private KWin process
made detection unavailable. Resuming and restarting KWin restored
detection. The fixture also observed a fresh Wayland subscription on
daemon restart before querying the service. The same fixture passed through the
FUSE-mounted AppImage from the hosted package preview of this KDE change.
The downloaded inputs archive and all packaged release checksums matched.
[Hosted package preview](https://github.com/jonasthim/logilux/actions/runs/49759895258).

GE-Proton11-3 also ran two generated Windows windows on the private native
Wayland backend. The daemon selected their distinct Steam App IDs, switched
to the native Konsole profile, restored the Proton profile afterward and
passed persistent override, daemon restart and exit fallback.

A separate private KWin XWayland session ran the same two generated Windows
apps through GE-Proton11-3 in separate prefixes. Both processes used the
same Wine executable. Focusing each window selected its own Steam App ID.
The session also covered switching to native Konsole and back, a persistent
override, daemon restart and exit fallback. The generated windows used no
signed-in Steam launch.

An isolated daemon on the live KWin 6.8.4 desktop selected the linked
profile for an already running Steam Proton game and restored it after
clearing a temporary persistent override. The test did not launch a new
game or change window focus. The pre-existing script paths were the same
before and after the check.
