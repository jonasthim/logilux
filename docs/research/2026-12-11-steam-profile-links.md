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
Actual Steam or Proton game launches remain to be verified.

Both focus fixtures restart the daemon with a linked app already focused.
The X11 fixture observes the monitor thread before the first IPC request.
The KWin fixture queries the compositor and observes the focus script
before connecting to the service. Then each verifies the Steam-linked
profile. The checks failed against the previous build and passed after the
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
