# KDE Wayland text macro playback

An isolated KDE Plasma session ran KWin 6.8.4, xdg-desktop-portal 1.22.1 and
xdg-desktop-portal-kde 6.8.4. The built Rust service used a private session bus,
a synthetic GTK3 target and a separate state directory. The daemon ran with
an empty sysfs and a private `/dev` without `/dev/uinput`.

The portal prompt identified Logilux. The service validated the keyboard
grant, then typed `A€🦀` and one Return from the saved macro’s CRLF. The target
received four paired presses and releases. Starting the macro before consent
left the target empty. On a second macro, withdrawing permission after `x`
stopped playback before `y`. Dismissing a later prompt left the text and all
ten recorded events as they were. A subsequent Run returned a permission error.

In the native app, **Allow text playback** opened the same portal prompt.
The three-second countdown cancelled when the Logilux window retained focus.
On the next run, moving focus to GTK typed the saved `Hello from Logilux!`
greeting with 19 presses and 19 releases.
[Synthetic permission screen](../images/macro-text-wayland.png).

The service registers its desktop entry with the portal, requests the keyboard
with session persistence disabled and waits for explicit consent. Text-only
macros use the desktop portal. A macro with physical key steps still needs
access to `/dev/uinput` for those steps. The grant belongs to the running
service, and Logilux can remove it from Macros. KDE can also end the session.
[Portal keyboard API](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.RemoteDesktop.html) ·
[Portal application registration](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.host.portal.Registry.html).

The automated private-bus fixture checks the exact keyboard grant against
absent and invalid masks, denied consent and cancellation during Start. It
also checks that session closure, removal of permission and portal owner
loss prevent subsequent key events. [Run the fixture](../../CONTRIBUTING.md#kernel-level-macro-playback).

## Emulated device triggers

A separate QEMU fixture on CachyOS uses the Linux UHID and hidraw interfaces
and an isolated test portal on a private D-Bus session. The fixture emulates
a Logitech G502 HID++ mouse. The daemon refused to divert the trigger before
keyboard consent. After consent, holding the trigger delivered three `€`
press and release pairs through the portal. Releasing it during the delay
cancelled the rest of the text. Explicit revocation and closing the portal
session restored the original HID++ reporting flags and prevented subsequent
text events. With uinput enabled for a second assignment on the same mouse,
revoking text access kept its held Ctrl active. Releasing that trigger sent
Ctrl up through the same virtual keyboard.
[Run the guest fixture](../../CONTRIBUTING.md#kernel-level-macro-playback).

The earlier GNOME probe lost the initial letter and emoji, so the development
build makes the portal workflow available on KDE. Physical device triggers,
GNOME and other Wayland compositors remain open.
