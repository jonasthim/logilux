# Keyboard consent and text delivery on Wayland

A disposable KDE Wayland session used KWin 6.8.4,
xdg-desktop-portal-kde 6.8.4 and xdg-desktop-portal 1.22.1. The session
used a virtual output, a private D-Bus instance and a synthetic GTK
text field. This test exercised the compositor and portal directly. The
separate [KDE text macro change](https://github.com/jonasthim/logilux/pull/233)
records the application-level verification.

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

## KDE text delivery and cancellation

Once the synthetic text field had focus, `NotifyKeyboardKeysym` delivered
`A`, `€`, `🦀` and Return. GTK observed a press and release for each symbol
and its field contained `A€🦀` from that run. An earlier run typed `Y€a`
into the same field and also delivered both Return events. The probe closed
each completed session.

A separate session requested keyboard permission again. Escape dismissed
the prompt with response `1` and no granted device mask. The field content
and recorded key-event count stayed the same.

## GNOME text delivery

A separate private Ubuntu 26.04.1 container ran GNOME Shell 50.1,
xdg-desktop-portal-gnome 50.0 and xdg-desktop-portal 1.21.1. The registry
accepted Logilux when the desktop entry pointed to the packaged executable.
The consent dialog used the generic **Remote Desktop** title. Selecting
**Allow Remote Interaction** and **Share** granted device mask `1`.

The repeated probe focused the GTK field after consent and waited 800 ms
before sending input. It requested `aAY€🦀` followed by Return. GTK recorded
only the release of the initial `a`, both events for `A`, `Y`, the euro sign
and Return, and zero events for the emoji. The field contained `AY€`. A
third run first sent a virtual Shift release and moved the emoji ahead of
`A`. It produced the same field content and event sequence. The portal
acknowledged each keysym call in both runs.

A follow-up sent a virtual Shift press and release before typing. This time
GTK received both events for the initial `a` and the field contained `aAY€`.
The direct emoji still produced zero events. The GTK widget also received
`Control+Shift+U`, then the key events for `1f980` and Return. Its text ended
in the literal `1f980`. This run used the isolated GNOME Shell 50.1 image
without an IBus daemon. It establishes a way to initialize the portal
keyboard before the first letter. Unicode composition still needs a
separate verified input path.

A complete macro needs to deliver its first character and every character
the editor advertised. Requesting keyboard access before the focus
countdown keeps the permission dialog out of playback. The session can
close between consent and playback. The GNOME delivery differences,
and physical desktop acceptance remain open.

## GNOME input-method follow-up

Disposable GNOME Shell 46.2 and 50.1 Wayland sessions exercised the Shell
input method with a temporary test extension. In both sessions, a focused
GTK 4 text editor using its default input method received Latin letters,
a euro sign, an emoji, Japanese text and an embedded line break exactly.
The wrapper called `Main.inputMethod.commit(text)` once, with the whole
string. [Mutter InputMethod API](https://gnome.pages.gitlab.gnome.org/mutter/clutter/class.InputMethod.html).

Starting the same editor with `GTK_IM_MODULE=simple` left its buffer empty
on both versions. The temporary method still returned success because
`commit()` has no delivery result. A Shell method call therefore cannot
confirm that a target's input method received text. These runs used private
GNOME sessions without a host clipboard or user data. The released macro
transport is unchanged. GNOME macro playback still needs a path that can
handle an application without a compositor text-input context and report
unsupported targets before sending partial text.
