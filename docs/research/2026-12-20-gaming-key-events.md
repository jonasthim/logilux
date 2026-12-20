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

The initial two generated transport tests verify read-only reader setup,
G1/G32 and M-key transitions, repeated masks, unrelated receiver reports,
malformed frames, and explicit diversion requests to the resolved index.
This worktree is still in development. Before exposing the feature, the
profile scripting service needs to own the selected keyboard's routing,
validate its connection on both acquisition and release, deliver events
through bounded internal helper messages, and handle profile switches,
service termination, and interruption. Physical keyboard acceptance remains
open.
