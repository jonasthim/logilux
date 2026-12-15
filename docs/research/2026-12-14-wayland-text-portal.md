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

## Accessibility text insertion

A separate test used AT-SPI `EditableText.InsertText` with a GTK 4 editor
using its simple input method. It identified the editor's process and
required exactly one focused, editable text object before calling the
method. The private X11 session and a native Wayland client on nested
GNOME Shell 46.2 both inserted the complete Unicode string and line break
at character offset 7, after an existing non-ASCII prefix. In X11 the
fixture clipboard text remained the same. In the nested GNOME run the
original clipboard content provider stayed attached. Moving focus to a
read-only text object left both buffers as expected and sent no edit.
[AT-SPI InsertText](https://gnome.pages.gitlab.gnome.org/at-spi2-core/libatspi/method.EditableText.insert_text.html).

The headless GNOME Shell 50.1 fixture never reported a focused editable
object, so this path was not exercised there. Accessibility insertion also
needs acceptance on other toolkits and with selections or focus changes
before it can serve as macro playback. Typing Return and inserting a line
break are distinct operations in applications that bind actions to keys.

## Browser editors on GNOME Wayland

Chromium 156.0.8078.4 with renderer accessibility enabled exposed its
focused HTML textarea as editable to AT-SPI on nested GNOME Shell 46.2.
The object supported `Text` and omitted `EditableText`, so the probe sent
no accessibility edit. The original DOM value and the input event count
stayed the same.

The Shell input method inserted the whole test string, including emoji and
an embedded line break, at the caret in the same native Wayland browser.
Chromium passed with its default options and with `--enable-wayland-ime`.
The page reported input events with no extra keyboard event. A separate
probe replaced a highlighted substring while retaining the surrounding
text. Its temporary Shell handler rejected an incorrect target PID and
refused the read-only field after focus changed. Both rejected requests
left the page unchanged. The guard used GNOME Shell’s current input focus
state, which is an internal API.
[GNOME Shell 46.2 input method](https://github.com/GNOME/gnome-shell/blob/46.2/js/misc/inputMethod.js).

These tests support investigating a GNOME input-method route for ordinary
browser and GTK editors. The experimental fixture has no published macro
endpoint. Product integration still needs session consent, focus and
lock handling, cancellation, and native coverage on newer GNOME sessions.
