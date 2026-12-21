# Gaming-key event reconstruction

The G-series Lua callback API identifies G and M key transitions by their
one-based key number and the hardware family. HID++ names dedicated gaming
key features `0x8010` and `0x8020`. The intended keyboard callbacks are
`G_PRESSED`, `G_RELEASED`, `M_PRESSED` and `M_RELEASED`, with family `kb`.
[G-series Lua API](https://douile.com/logitech-toggle-keys/APIDocs.pdf) ·
[Logitech HID++ feature list](https://github.com/Logitech/cpg-docs/blob/master/hidpp20/README.rst).

Published implementations identify the version-zero G-key notification as
a little-endian 32-bit held-key mask and the M-key report as a mask for the
mode buttons. The M-key count is returned by function 0. Bit position zero
represents G1 or M1. G-key feature function 2 sets temporary diversion to the
host with a one-byte argument. It has no documented readback for the preceding
diversion state. The independent Rust reader resolves the observed indices,
releases the command lock, deduplicates unchanged held masks, reports releases
before presses, and validates notification sizes, receiver endpoint and the
reported M-key count. The explicit RAM-only setter is separate from the
reader. [Source protocol notes](https://github.com/hex-dump/perihub/blob/main/docs/protocols/logitech-keyboard-lighting.md#g-keys-m-keys-and-mr-0x8010-0x8020-0x8030) ·
[Solaar feature reference](https://github.com/pwr-Solaar/Solaar/blob/master/docs/features.md).

## Profile activation and recovery

The initial two generated transport tests verify read-only reader setup,
G1/G32 and M-key transitions, repeated masks, unrelated receiver reports,
malformed frames, and explicit diversion requests to the resolved index.
The profile script can opt in to routing for one saved keyboard identity.
The service verifies the keyboard, opens the independent reader before
activation, and persists the recovery record before the routing request.
The private script helper receives only numbered key events, with one
callback in flight and bounded queues. The Lua interpreter retains its state
between callbacks and uses the existing per-callback processing limit. A
missing release, reader failure or connection replacement retires the
script's owned virtual inputs before attempting a new session. Leaving the
profile or stopping the service releases routing on the verified original
connection. A lost acknowledgement leaves recovery work pending until the
keyboard's response confirms the release. Earlier boots and replaced units
cannot authorize a restoration write.

The development build passed a disposable Linux guest with an emulated
G915 HID++ interface and actual kernel hidraw and evdev nodes. It confirmed
that a disabled script leaves routing unchanged, a saved enabled script
receives G1 and M2 press and release transitions in order, and a repeated
held bitmap emits no extra transition. A key held by the helper was delivered
through evdev and retired when leaving the profile. The test also terminated
the private daemon while a key was held and verified recovery on restart,
then simulated a lost enable reply and verified release and retry. A hardware
callback that exceeded its deadline retired the held input and released the
keyboard's routing. The keyboard's last routing command on graceful shutdown
was a release. In a separate emulated receiver session, a replacement unit
kept its externally selected routing and the original unit was rearmed only
when it returned. These checks passed on CachyOS kernels 7.3.9-2 and 6.18.68-1.
Native X11 and Weston Wayland fixtures each complete 21 commands, selecting and
clearing the G915, saving the opt-in, then removing the script. Each session
made exactly three saves and reported no errors. The direct Lua input guest
also passed at service protocol 39. The full workspace passed 1,201 tests
(71 ignored), and Clippy passed.
The fixture runs without attaching host disks, networks or input devices.

```sh
python3 tests/macro_uinput_acceptance.py --profile-gaming-keys \
  --binary target/release/logilux --version 0.67.0 --ipc 39
```

At this stage physical keyboard and receiver acceptance, M-bank selection,
LED control, and newer gaming-key transports remained open. See [mouse-button callbacks](2026-12-20-mouse-button-events.md) for the subsequent implementation.

![Synthetic gaming-key script selection](../images/profile-scripting/active-gaming-keys.png)

Receiver identity verification has a bounded deferral when another process holds the command lock. A displaced original keyboard retains its recovery record until the verified unit returns. The fixture checks recovery after switching away from the scripted profile.

The extended kernel fixture holds a callback in flight while later button events queue, verifies their order after completion, fills the 64-event queue and checks that the next edge stops the helper and retires its held input.


## M-key bank selection in Lua

The G HUB 2026.8.1032159 reference executable (SHA-256
`fee879d9c091fd0d585e68dbb1b044ec9c35d3805b7e82978eda33cfa4bac9fc`)
registers `GetMKeyState` and `SetMKeyState` at RVAs `0x1bf30a6` and
`0x1bf30c7`. The Lua wrappers dispatch to `0x1bf01b0` and `0x1bf0c50`.
The setter accepts banks 1–3 and defaults the family to `kb`; the family
checks also accept `mouse`. The LuaEngine getter at `0x1be9d2d` reads the
stored family bank and returns 1 for an absent entry at `0x1be9d32`.
The setter directly updates that family entry at `0x1beb028` before
forwarding the change at `0x1beb056`. The keyboard host component initializes
bank 1 at `0x234f67a`, updates the bank at `0x2350190`, and dispatches the
indicator change at `0x23501a7`.

The native `0x8020` indicator setter uses one byte, with banks 1, 2 and 3
mapping to `01`, `02` and `04` at `0x1fa1ec1`, `0x1fa1eb7` and `0x1fa1ead`.
It passes function 1 at `0x1fa1eea` before dispatch at `0x1fa1eef`.
REA/Ghidra assembled seven byte-identical slices and decoded 21 selected
instructions across the Lua wrappers, stored family state, keyboard
initialization, host bank change and indicator command. This corroborates the [published protocol notes](https://github.com/hex-dump/perihub/blob/main/docs/protocols/logitech-keyboard-lighting.md#g-keys-m-keys-and-mr-0x8010-0x8020-0x8030).

The Rust helper keeps the script's separate `kb` and `mouse` banks, both
initialized to 1. `SetMKeyState` updates its software state immediately;
physical keyboard M presses select the keyboard bank before their Lua
callback. The daemon forwards the latest requested keyboard bank to the
opted-in keyboard using its existing recovered routing reservation, live
feature discovery, reported count and identity and connection checks. An
acknowledgement records accepted indicator selection. The existing per-endpoint
HID++ journal reserves a software ID before the command and retires it if a
reply may still arrive. An uncertain command clears the previous indicator
acknowledgement and records a keyboard status error. A later explicit request
uses a distinct available ID and clears the error after acknowledgement. When a
subsequent request fails before its command is reserved, explicitly selecting
the bank that is still acknowledged clears the stale status error without a
hardware write. No indicator command is issued for the mouse family. Leaving
the profile uses the established routing restoration. There is no verified getter for the
previous LED state, and physical indicator behavior and native device
assignment banks remain open.

The expanded ordinary-user fixture verifies the software bank for each family,
M3 indicator selection during profile activation, the physical M2 bank
transition, and independent receiver-slot identity. It drops an indicator
reply after the command reaches the emulated keyboard, verifies that no
automatic repeat is sent, and then injects the old reply before the next
explicit selection's reply. The distinct software IDs and recovered status
passed through actual guest hidraw on CachyOS 7.3.9-2, Debian 6.12.117,
Ubuntu 24.04 6.8.0-155 and Ubuntu 22.04 5.15.0-208. The direct Lua input and
combined mouse-button guest regressions passed on CachyOS. All 1,333
workspace tests (73 ignored integration contracts), strict Clippy and the
native build passed.

Six native X11 and Weston Wayland editor workflows completed 124 commands
and 75 requests, including the updated M-key bank support label and the
existing gaming-key and mouse selections. No fixture errors, physical
writes or temporary state remained.

The 0.72.0 integration adds an independent contention check. The fixture
locks the existing per-endpoint journal, attempts a different bank, then
reselects the acknowledged bank before releasing the journal lock. The old
implementation timed out with the stale error still present. The corrected
build clears the error without sending an extra indicator write. The full
fixture including lost-reply recovery and receiver identity checks passed on
CachyOS 7.3.9-2, Debian 6.12.117, Ubuntu 24.04 6.8.0-155 and Ubuntu 22.04
5.15.0-208.
