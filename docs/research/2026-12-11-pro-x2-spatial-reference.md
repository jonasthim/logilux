# PRO X 2 Windows render reference

The G HUB driver INF maps PRO X 2 USB interface 0 (046d:0af7) to HX2E playback.
Its render component uses the APO class from LOGI_AUDIO_HX2E_RENDER_APO.INF.
Keep the alternative headset and speaker APOs separate when comparing behavior.
The retained DLL SHA-256 is
`c56348dc9857f35385808c0208e4c0a62b32adaa56baae7e3487a65c77894d0b`.

REA with Ghidra 12.1.4 resolved the render call at `0x180055ce0`.
It passes the stored input channel count and a two-channel output to the
pipeline. Its input helper at `0x180056940` has 2-, 6-, and 8-channel paths.
The format negotiation wrappers and the stream parameter setter are retained
in the evidence manifest. The documented Windows audio processing object
interfaces provide the next reference boundary.
[Microsoft APO interfaces](https://learn.microsoft.com/en-us/windows/win32/api/audioenginebaseapo/)

A read-only Wine namespace loaded the exact DLL with no host audio or hardware.
The probe invoked only the input channel reorder helper on finite tagged
PCM buffers. It ran one, four, and five frames per layout, covering the helper's
scalar tail, unrolled loop and combined path. All nine cases returned success
with intact buffer guards.

| Channels in | Input positions after reorder |
| --- | --- |
| 2 | 0, 1 |
| 6 | 2, 0, 1, 4, 5, 3 |
| 8 | 2, 0, 1, 3, 4, 5, 6, 7 |

Raw measurement SHA-256
`9fe1220b1e485791219f390c9c8e2078ed8d41eed67b25bdf45ecc6ac113413e`.
The measurement covers positional reorder only. It does not measure rendered
PCM, physical acoustics, accepted speaker masks or user setting effects.


## Linux channel transport

The existing Pulse/PipeWire FIFO export implementation uses two channels.
A private prototype exercised the same pipe-sink transport with explicit 6-
and 8-channel maps. Synthetic producers sent a different tone per channel.
Ubuntu 22.04, Ubuntu 26.04, and Arch retained channel order and level, with
no cross-channel tone above the test threshold. The proof covers transport
to the FIFO. Full surround routing and binaural rendering remain to be implemented.

## Rendered Windows reference

The internal renderer constructor, initialization, stream configuration,
effect-state setter and Process method run as a group in the same private
Wine environment. No vendor installation, audio server, physical device, or
Windows device property store is used. REA resolved the stream method at
`0x180055fb0`. The implementation passes the sample rate and the room or
stereo selector in integer registers. An initial probe used the float types
in the decompiler output. It left the selected sample rate unreliable and
produced identical output across the two effect states. The measurements
below use the integer signature established from the instructions.

At 48 kHz, the reference received 16 blocks of 256 frames per case. One
input slot received an impulse of 0.25 after the first silent block. Each
case used a fresh renderer. All 32 cases returned finite stereo output with
intact input and output guards, and two independent runs produced identical
receipts. All 16 input-slot pairs changed when the effect was enabled. The
first stereo input slot appeared only on the left when bypassed. With
processing enabled and stereo selector 1, both ears received signal, and
the near-ear peak was greater than the far-ear peak.

| Layout | Input slots exercised | Changed outputs when enabled |
| --- | ---: | ---: |
| Stereo | 2 | 2 |
| Six-channel | 6 | 6 |
| Eight-channel | 8 | 8 |

A second 71-case matrix repeated each enabled impulse at 128-, 256- and
512-frame blocks with its absolute input position fixed. The output word
fingerprint matched for all 16 slots across all three block sizes.
Halving impulse amplitude gave nearly proportional peaks. Relative to exact
quarter-energy scaling, the largest absolute difference was 2.92% for
slot 3 of the multichannel layouts. Matching a single impulse is therefore
insufficient to establish behavior across levels.

The second matrix also varied the internal stereo selectors 0 through 3
and multichannel room selectors 0 through 2 for the first input slot.
Stereo selector 0 used one output channel for this test with processing
requested. Selectors 1 through 3 each differed. Multichannel room selectors
1 and 2 agreed for this one impulse, and both differed from selector 0.
The configuration descriptors enumerate user-facing choices. The direct
internal measurements do not establish which choices and defaults G HUB
passes through the Windows device property store.

| Receipt | SHA-256 |
| --- | --- |
| Two matching 32-case state measurements | `49ae588d84cbcc9a14a08c7b296a7d786d4ed3d76bde2e7afbf1cd33cc660eb0` |
| 71-case block, level and selector matrix | `85a63a500de6c96bbfdbd050bd2572f51c01d7ec0659a683b9ed3cdbafadec8d` |

The Windows channel mask defines speaker positions and their stream order.
The internal reference masks and the observed reorder helper do not establish
which Windows masks this APO accepts. Input slot labels in the measurements
are positional. [Windows channel masks](https://learn.microsoft.com/en-us/windows-hardware/drivers/audio/channel-mask)

## Original Rust renderer experiment

A standalone Rust program rendered stereo, 5.1 and 7.1 PCM through measured
filters from SADIE II D2, the University of York KEMAR dataset. It used the
256-tap, 48 kHz SOFA file, selected nine measured horizontal directions and
converted the selected coefficients to binary32 with no resampling. The
left receiver in the source is at positive Y. Data.Delay is zero for both
receivers. The original measurements by Cal Armstrong, Lewis Thresh, and
Gavin Kearney are licensed Apache-2.0.
[SADIE II dataset and license](https://zenodo.org/records/12092466)

All 16 isolated channel impulses produced finite output. Each off-center
speaker peaked earlier and had more energy in its nearer ear. The
prototype uses a separate, centered low-pass path for LFE and saw equal
energy in both ears. An optimized single-host benchmark rendered 144,000
eight-channel frames in about 50 ms. This measures the kernel on one host.
Linux route latency and scheduling, speech and game material, higher-level
effects, and headset listening require separate tests.

The experiment ran outside the shipped app. The stable Rust playback
route continues to expose its existing stereo export. Integration needs
a typed multichannel input layout that is verified during export startup
and retained for exact crash cleanup. Keep the existing per-headset
stereo output selection and default-device behavior. Test the new path
through the owned route using actual Pulse/PipeWire producers and look
for mapping errors, fragmented frames, dropouts, level changes and
cleanup under cancellation. Define room and stereo controls from
confirmed setting behavior before exposing them in Headphones.

The later [room and stereo reference](2026-12-20-pro-x2-room-and-stereo-modes.md) records the internal selector names and the measured channel-balance differences across all input slots.
