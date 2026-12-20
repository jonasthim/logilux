# Live microphone noise controls

## Native update measurements

Two independently repeated guarded standalone runs evaluated the reference
noise reduction processor at 48 kHz, in mono and stereo. Each layout
completed 3,840 processing calls over ten cases. The captures used
asymmetric deterministic noise and tones, including a changing speech-like
envelope. The update was issued at frame 49,152, on a block boundary.
The processor reported 768 frames of latency. Parameter readback and buffer
guards remained valid. Each pair of repeated receipts matched byte for byte.

| Layout | Receipt SHA-256 |
| --- | --- |
| Mono | `c925ceecf53d5e715e2cdf3d02b522b6e97cdf01b568a3c85bef1ae801b3a420` |
| Stereo | `31eb45c15945645de1ad32eab207d23a29ec678c38ef6e9e9f6e6a670680d6b7` |

The cases included an unchanged baseline, a no-op update, and live and reset
updates of sensitivity (5 to 25), bias (2 to 0.5), release (270 to 800 ms),
and all three together. The prefixes before the edit were identical, as was
the entire no-op case. Live sensitivity and bias edits affected the output
while preserving the buffered signal. Resetting the processor instead
produced a difference relative to its live output of approximately 88–91%
RMS over the first 1,024 frames. This fell to approximately 38–65% over the
following 3,776 frames, and to 2–3% in the final interval of roughly 30,000
frames. The live release edit produced the same PCM as the unchanged case
for these input signals, despite successful parameter readback. The reset
release case still lost processing history.

## Independent Linux implementation

Logilux retains the running reducer, learned estimate, transform overlap,
buffered PCM, and gain envelopes when updating an enabled noise stage.
Sensitivity, bias, maximum attenuation and release use the existing bounded
profile values. The previous independent release control adjusts the time
constant of gain recovery and is retained with that behavior. The native
release measurements above leave its reference behavior unresolved. Enabling
or disabling noise reduction changes processing latency and continues to use
verified graph replacement. The direct mono and stereo routes and linked
virtual-input profiles use the same compatible update checks. The native
binaries and PCM captures from this live noise-control experiment remain
in the local evidence directory.

## Offline Rust DSP replay

The built Rust LADSPA descriptors processed the same generated input at
48 kHz through aliased mono and stereo buffers. Alignment accounted for the
256-frame latency difference between the two processors. A no-op edit was
bit-identical to the local baseline, and all live edits retained its PCM
through the first buffered 256 frames after the edit. The baseline aligned
RMS error was below 1.8e-8 normalized PCM on each channel. Across all five
measured post-edit windows, isolated sensitivity and bias edits gave aligned
RMS errors of at most 2.46e-8. Resetting the Rust processor at the same edit
instead gave up to 0.0194 aligned RMS error. These two controls closely match
the measured native cases. The combined edit and isolated release edit have
larger errors because the independent release control changes gain recovery
where the native reference did not on these inputs. The largest measured
release-only aligned RMS error was 0.01024. These generated signals do not
establish full arbitrary-signal or full cleanup-chain equivalence.

## Live graph verification

Private PipeWire 1.6.12 and Ubuntu 26.04 PipeWire 1.6.2 sessions confirmed the
four scalar edits individually through the native helper. Each advanced the
running DSP receipt generation by two (8, 10, 12 and 14) and opened one
mapping connection for the helper's receipt reader. The same source and
recorder remained connected. Separate explicit graph-write fixtures advanced
the four controls with the DSP's mapping server closed. The older server
returned zero of the 67 controls in Props enumeration, so the active DSP
receipt provided the confirmation. Both tests retained their endpoints and
defaults, and an ownerless graph replacement returned to dry audio.
The host late-loading policy test also confirmed all compatible microphone
markers through version 5 and duplicate-owner rejection. The complete regular-input service fixture passed its existing
44.1 kHz mono and 48 kHz stereo noise attenuation, EQ and dry/high-pass
checks, including measured PCM and preservation of the microphone lease.
A separate 0.68.0-to-candidate service replacement retained the recorder,
source and defaults with the version 5 policy installed. All seven private
sessions disabled hardware monitors. Physical speech and arbitrary input
equivalence still need acceptance.
