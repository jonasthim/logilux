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

The timing sample includes launching the Stop command and receiving the
release in the guest. The fixture verifies kernel delivery and cleanup.
Input delivery to physical desktop clients, text playback and device-triggered
assignments remain open. [Repeat the test](../../CONTRIBUTING.md#kernel-level-macro-playback).
