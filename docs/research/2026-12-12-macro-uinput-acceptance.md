# Manual macro playback through Linux uinput

The published Logilux 0.24.0 AppImage supplied the app and audio helper for
two disposable QEMU/KVM Linux guests. The guest booted from memory with
no network, disks or host input devices attached. The test read the virtual
keyboard through the guest kernel's event device. The shipped daemon ran
as UID 1000 with a private state directory and used IPC 20.
[Logilux 0.24.0 download](https://github.com/jonasthim/logilux/releases/tag/v0.24.0).

Both kernels passed the same sequence.

- A saved text macro returned the keyboard-layout error and created no
  input device.
- With write access to the guest's `/dev/uinput` removed, a key-code macro
  reported the permission error and created no input device. Restoring
  access allowed the next run to succeed.
- A two-cycle macro delivered two exact key presses and releases. An
  overlapping Start was rejected while another macro held Ctrl.
- `logilux macros stop` released the held Ctrl and reported completed
  cleanup. The next macro reused the same kernel input device.
- An orderly daemon shutdown removed the input device. The test saw ten
  matching key events and ten synchronization packets on each kernel.

| Guest kernel | Exact events and cleanup | Observed Stop and release |
|---|---|---:|
| CachyOS 7.3.8 | Pass | 21 ms |
| CachyOS LTS 6.18.67 | Pass | 21 ms |

The 0.25.0 AppImage passed the same sequence on both CachyOS kernels with
IPC 21 and host umask 077. Stop and key release took 20 ms on 7.3.8 and
21 ms on 6.18.67 LTS. The Debian 6.12.121 kernel also passed with the same
0.25.0 AppImage, loading both `evdev` and `uinput` from its matching xz-packed
modules. Its Stop and key release took 21 ms. The two CachyOS kernels provide
evdev as a built-in driver. [Logilux 0.25.0](https://github.com/jonasthim/logilux/releases/tag/v0.25.0).

The timing samples include launching the Stop command and receiving the
release in the guest. The fixture verifies kernel delivery and cleanup.

## Focused Xorg client

The 0.25.0 AppImage also ran on the CachyOS 7.3.8 and 6.18.67 LTS kernels in
the guest with a private Xorg server and dummy display. The evdev driver
opened only the Logilux virtual input node. The server used a US test layout.
An unprivileged process opened and focused its own Xlib window and saw six
key events on each kernel: two `a` presses and releases, then Ctrl down and
Ctrl up after **Stop**. The client received the events through Xorg's device
input path. The host received no key events. A guest `udevadm input_id` check
classified the virtual node as both keyboard and mouse.

## Native Wayland input discovery and playback

Weston 15.0.1 used its DRM backend, seatd, libinput, and a VKMS output in
separate CachyOS 7.3.8 and 6.18.67 LTS guests. The focused native Wayland
client mapped its own window before the Logilux output existed. Starting
playback created the virtual device. Udev classified it, then libinput added
it to the compositor's seat without any application-specific input rule.
The client received the two `a` presses and releases from the first macro
run, then Ctrl down and Ctrl up after **Stop**. Weston saw the input device
removed when the daemon shut down. Each test used the published 0.25.0 app
and a private software display. No host peripherals were attached.

The fixture also passed on Ubuntu 24.04's 6.8.0-155 kernel and Ubuntu
22.04's 5.15.0-208 kernel. On 5.15, the builder staged eight modules ahead
of VKMS, including DRM and the KMS helper. Weston discovered the keyboard,
the focused client received all six key events, and the fixture removed the
output at shutdown. In a separate Debian 13 guest on 6.12.117, the builder
loaded modular evdev and uinput and passed both raw playback and focused
Xorg delivery. These runs used the published 0.25.0 build and an umask of 077.
[Linux module dependency discovery](https://man7.org/linux/man-pages/man8/modprobe.8.html).

These Weston runs confirm automatic discovery in the tested guests. Native
Wayland text and physical desktop acceptance remain open.
[Repeat the test](../../CONTRIBUTING.md#kernel-level-macro-playback).
[X11 text playback verification](2026-12-14-x11-text-macros.md).
