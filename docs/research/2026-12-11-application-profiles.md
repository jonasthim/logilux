# Foreground application profile verification

Logilux resolves a unique saved absolute executable path against the same-user
foreground process. The active profile is the persistent override when set,
otherwise the foreground match or the saved manual fallback. The selected
fallback is persisted, and the foreground match is held in memory.

X11 reads the window manager's active window and asks X-Resource 1.2 for its
local process identity. It verifies its own X-Resource PID before accepting
window owners. A private Openbox/Xvfb test distinguished separate programs
with the same basename and a client-reported PID belonging to a different
program. It also checked the persistent override, duplicate paths, an unrelated
window, exit and display loss. [EWMH root window properties](https://ebassi.pages.freedesktop.org/xdg-specs/wm-spec/1.4/ar01s03.html) · [X-Resource specification](https://sources.debian.org/src/xorgproto/2025.1-1/resproto.txt)

KDE Plasma 6 Wayland uses a session-scoped KWin script to report activation
and the active window PID. The service validates the sender against the KWin
connection and disregards stale observations. The private KWin 6.8.4 fixture
used real Konsole windows and covered fallback, a callback from a different
bus connection, the persistent override, compositor loss and recovery, removal
of the last application link, and cleanup when the daemon stopped. [KWin scripting API](https://develop.kde.org/docs/plasma/kwin/api/)

The desktop fixture shows a synthetic linked profile and checks that viewing
the result issues zero selection, save, apply or audio requests. A Rust editor
test verifies an in-progress draft through a changed foreground profile.
Physical device switching, launcher identity and other Wayland compositors
remain open.
