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
Input delivery to physical desktop clients, text playback and device-triggered
assignments remain open. [Repeat the test](../../CONTRIBUTING.md#kernel-level-macro-playback).
