# Keyboard consent for text macros on KDE Wayland

A disposable KDE Wayland session used KWin 6.8.4,
xdg-desktop-portal-kde 6.8.4 and xdg-desktop-portal 1.22.1. The session
used a virtual output, a private D-Bus instance and a synthetic GTK
text field. Logilux text macro playback still needs an adapter for this
path. This test exercised the compositor and portal directly.

## Application identity and keyboard permission

A fresh D-Bus connection registered the existing `logilux.desktop`
application ID with the host portal before creating a RemoteDesktop
session. The prompt showed **Logilux**. An earlier unregistered test
showed **Konsole**, the terminal that launched the process.
[XDG Portal Registry](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.host.portal.Registry.html).

The test selected keyboard device bit `1` and session persistence mode
`0`. KDE presented its general remote-control prompt, which mentions
pointer movement. The response after consent contained device mask `1`
and had clipboard access disabled. Consent took place in the disposable
compositor.
[RemoteDesktop session and keyboard methods](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.RemoteDesktop.html).

## Text delivery and cancellation

Once the synthetic text field had focus, `NotifyKeyboardKeysym` delivered
`A`, `€`, `🦀` and Return. GTK observed a press and release for each symbol
and its field contained `A€🦀` from that run. An earlier run typed `Y€a`
into the same field and also delivered both Return events. The probe closed
each completed session.

A separate session requested keyboard permission again. Escape dismissed
the prompt with response `1` and no granted device mask. The field content
and recorded key-event count stayed the same.

The macro editor can use this evidence to request keyboard permission
before the existing focus countdown. A verified grant must survive until
playback starts, and denial, portal restart or session closure must prevent
any queued text from being typed. GNOME and portal backends without keyboard
support still need separate acceptance.
