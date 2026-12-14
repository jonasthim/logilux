# Text macro playback on X11

The service uses the active layout group and lock state of the local X11
keyboard. It checks all text against that layout before starting and reads
it again before each text step. A text stroke presses the required Shift or
AltGr modifiers, types its key and releases those modifiers in reverse order.
Text with no corresponding stroke reports the first unavailable Unicode
code point. Users can include tabs and line breaks. Dead-key composition
and input-method composition have no translation in this adapter.

## Verification

The desktop fixture added a text step and saved its two lines exactly on
X11 and native Weston. It also checked that saving did not start playback.

The development build ran in isolated QEMU guests with CachyOS kernels
7.3.8 and 6.18.67 LTS, software Xorg displays and unprivileged users. The fixture set the X11
layout to German. A focused Xlib window received the two usual `a` presses
and releases, Ctrl down and up on Stop, and ten key events for `Y€` followed
by a line break. The app refused `Y🦀` before the window received any text.
The fixture also verified recovery from a permission error, reuse of the
output on successive runs and its removal at shutdown. A headless 7.3.8 guest
accepted ordinary key strokes and refused text before creating an input
device. No host peripherals were used.
[Repeat the test](../../CONTRIBUTING.md#kernel-level-macro-playback).

Rust tests cover group selection, Caps Lock, AltGr, unmapped characters,
CRLF normalization and modifier release after an output failure.

Fresh, unfocused native Wayland clients received keymaps from both KDE
Plasma and Weston but did not receive modifier or group events during the
probe. Native Wayland text and physical desktop acceptance remain open.
[Wayland keyboard protocol](https://wayland.freedesktop.org/docs/html/apa.html).
