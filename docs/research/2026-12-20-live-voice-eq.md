# Live microphone equalizer edits

## Native measurements

The standalone multiband equalizer in the PRO X 2 capture APO was measured in
private Wine sessions at 48 kHz mono and stereo. The existing guarded ABI
harness used the exported parameter update operation, an unchanged baseline,
a no-op update, a low-band gain edit, and a combined edit of all three bands'
frequency, gain and Q. Each live edit had a matching reset case. Processing
used 256-frame blocks and asymmetric tones with the parameter change at
frame 4096. Both independent runs produced identical receipts, each with 192
process calls per layout, exact parameter readback and intact guards. The
standalone EQ reported zero latency throughout. All cases matched the baseline
before the update, and the no-op output was byte-identical throughout.

| Receipt | SHA-256 |
| --- | --- |
| Mono | `836fa48b34622f8bde15c28bc8ad056e822788207fcde087384a3bd3adea9858` |
| Stereo | `3e75bfa45f2ce30ccd6573ddec837161e9914a44b33ef3df2c94862a022fa54d` |

The native live and reset outputs differed most during the first 256 frames.
The changes were still observable with zero reported latency, independently of
noise reduction, gating, limiting or the wrapper's buffered stages.

## Independent Rust implementation

Logilux retains the last two input and output samples of each existing RBJ
peaking filter. When the enabled EQ's parameters change, it reconstructs the
transposed filter state with the new coefficients and the retained history.
The other filters, microphone cleanup stages and resampling state stay live.
Unchanged bands retain their original state exactly. The same path handles
compatible EQ and noise attenuation changes together on the regular microphone
and linked profiles on the fallback microphone.

An offline replay through the built Rust LADSPA module compared the first 256
frames following each edit with the native live output. The same Rust module
was reactivated at the change boundary for the reset comparison. Values below
are absolute RMS sample error on normalized audio. The standalone baseline
RMS error was approximately 0.000037 on the left and 0.000015 on the right.

| Edit and channel | Live Rust error | Reset Rust error |
| --- | ---: | ---: |
| Low gain, mono or stereo left | 0.00369 | 0.06844 |
| Low gain, stereo right | 0.00556 | 0.04848 |
| Combined edit, mono or stereo left | 0.00378 | 0.04615 |
| Combined edit, stereo right | 0.00421 | 0.03169 |

The live errors are approximately 5–13% of the reset errors in this interval.
The error is smaller in the following 768 frames. The comparison supports
retaining filter history with the measured update behavior. It also leaves a
residual discrepancy in the transient and does not establish exact equivalence.
The vendor binary and raw comparison captures remain private research inputs.

## PipeWire verification

A regular-input DSP fixture closed its receipt server, edited the noise
attenuation, then simultaneously changed EQ frequency, gain and Q. Each edit
advanced the active generation once without recreating the processor. A second
fixture used the native helper and verified that each compatible edit opened
exactly one receipt reader connection. The 4 dB EQ boost increased the measured
Robot sidebands from approximately 2664 to 4097 in 16-bit PCM amplitude.
Both fixtures passed on PipeWire 1.6.12 and stock Ubuntu PipeWire 1.6.2,
including the latter's unavailable Props enumeration. The recording source,
stream, endpoints and defaults were preserved. Stop restored dry audio.

The full service fixture also edited a saved three-band EQ while processing
synthetic noise on the regular source at 44.1 kHz mono and 48 kHz stereo.
The measured RMS increased from 0.00608 to 0.00947 and from 0.00714 to
0.01002, respectively. Neither recording contained a silent 15 ms window
across the edit. The service retained its source and lease, and the preceding
noise attenuation and reconnection checks passed. The private sessions used
zero hardware devices and retained the defaults. The late-loading policy test
also passed with the updated component marker.

The Rust tests exercise native-rate and resampled mono/stereo processing,
direct-form history continuity, valid range checks, and compatible linked
profile switches. Other structural or unconfirmed microphone changes continue
through the graph replacement and verified rollback path. The current policy
advertises microphone version 3 to detect older loaded components. Physical
speech and complete vendor live behavior remain open.

The subsequent [live high-pass implementation](2026-12-20-live-highpass.md)
extends compatible edits to its cutoff and enable setting.
