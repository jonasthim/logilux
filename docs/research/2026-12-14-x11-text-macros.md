# Text macro playback on X11

The service reads the active X11 layout group and lock state. It identifies
its own virtual keyboard by the kernel event node and checks the keymap on
that X11 device as well. Text playback requires an agreed stroke on both
keyboards. The service checks all text before starting and refreshes the
mapping before each text step. A stroke presses the required Shift or AltGr
modifiers, types its key and releases those modifiers in reverse order.
The ISO key can serve as AltGr when it is mapped to the third level. The
service reports the first Unicode code point with a differing or unavailable
stroke. Users can include tabs and line breaks. The adapter types characters
available directly from the keyboard layout.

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

The guest also held German on the active seat while configuring the Logilux
keyboard for US English. Logilux refused the text before sending any key
and kept the same virtual keyboard. Restoring German on that keyboard let
the next run type the saved text. Rust tests cover group selection, Caps
Lock, the remapped ISO key, unmapped characters, CRLF normalization and
modifier release after an output failure.

Fresh, unfocused native Wayland clients received keymaps from both KDE
Plasma and Weston but did not receive modifier or group events during the
probe. Native Wayland text and physical desktop acceptance remain open.
[Wayland keyboard protocol](https://wayland.freedesktop.org/docs/html/apa.html).
