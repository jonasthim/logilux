# Live microphone noise attenuation

## Windows comparison

A guarded 48 kHz stereo synthetic recording exercised the installed PRO X 2
capture APO in a private Wine environment. The seven cases covered dry audio,
an active cleanup baseline, a no-op parameter update, live and
reset EQ gain edits, and live and reset noise attenuation edits. The input
used asymmetric tones and noise. The edits crossed a block boundary at frame
65,536. Two independent private runs produced byte-identical receipts, each with
3,584 guarded processing calls. The SHA-256
is `80f641be3b215029c1f61ed13be692c2c1513607727b69668a68ceaf4d1ba9f9`.
The active processor reported 1,280 frames of latency, with zero for dry
processing. All active comparisons were byte-identical before the edit and
the no-op update was byte-identical throughout.

Changing maximum noise attenuation from -10 dB to -20 dB through the native
parameter update preserved the buffered signal. Relative RMS difference
between the live edit and resetting the processor was approximately 99.96%
for both channels in the first 1,280 frames after the edit, falling to
13.85% and 13.91% during the next 4,800 frames, then 6.88% and 9.07% in the
next 4,800 frames, and 0.54% and 1.08% in a later 9,600-frame interval.
The live edit also changed output relative to the unchanged baseline.
Live EQ edits showed a similar initial reset difference. The measurements
establish that retaining processing history matters when changing values.

These are aggregate observations of the reference. The Logilux implementation
uses its existing independent noise estimator, overlap buffers, and gain
calculation. No vendor binary or PCM is included in the repository. Full
waveform equivalence across arbitrary live parameter changes remains open.

## Logilux implementation

Changes to maximum attenuation alone update the existing mono or stereo noise
reducers at the audio block boundary. Resampling and transform overlap,
learned background, and unrelated cleanup stages are retained. The DSP can
publish updated active controls through the existing graph receipt without
acquiring locks or creating mappings in the audio callback. A stale processor
cannot overwrite the receipt of a replacement. The helper verifies the new
value and uses its graph replacement and rollback path when the live edit
cannot be confirmed. Other parameter changes still use that path. Linked
profile switching on the optional virtual input retains identical processors
and applies the same attenuation-only update without the usual crossfade.

## Private PipeWire verification

PipeWire 1.6.12 with WirePlumber 0.5.21 verified synthetic noise through the
regular microphone at 44.1 kHz mono and 48 kHz stereo. The -10 dB to -20 dB
edit reduced measured RMS from 0.00719 to 0.00573 and from 0.00819 to 0.00687,
respectively. Neither capture contained a silent 15 ms window across the edit;
both kept the same service lease. After the recorder closed and reopened,
RMS remained reduced at 0.00480 and 0.00567. The surrounding service fixture
also exercised all ten supported graph rates, a graph/source rate mismatch,
mono and stereo layouts, and fallback for an unsupported graph clock.

A separate fixture requested DSP receipt verification, closed its mapping
server after activation, and edited only the attenuation port. The existing
DSP advanced its receipt generation by two and remained active; the recorder,
source, available endpoints and defaults were unchanged. A subsequent graph
replacement without an owner became dry and released the activation. Both
private sessions completed with zero hardware devices and unchanged defaults.
The receipt-only test was repeated in a network-isolated Ubuntu 26.04
container with PipeWire 1.6.2 and WirePlumber 0.5.13. On that server none of
the 67 effect controls was returned by Props enumeration; the live DSP
receipt advanced and the same recording and source were preserved. The native
helper also completed Start, an attenuation-only update, and Stop on 1.6.2.
The update opened exactly one receipt connection (the helper’s reader), and
the generation advanced once. This confirms it did not activate another DSP.
The full service fixture could not launch the host-built CLI on Ubuntu
because its libm imports require GLIBC 2.44, while that container provides
2.43. The direct full-service fixture was verified on PipeWire 1.6.12;
the earlier server is covered by the native helper and DSP tests.

The Rust plugin fixture checks the same live update at native and resampled
rates with mono and stereo aliased buffers, and requires exact agreement with a
continuously running Rust processor. A combined structural edit is rejected
by the live path. The linked-profile fixture verifies that identical settings
and an attenuation-only change retain the current processor. Physical speech
and live equivalence for other controls remain open.

The subsequent [live EQ implementation](2026-12-20-live-voice-eq.md) extends
compatible updates to enabled EQ frequency, gain and Q. The subsequent
[live noise controls implementation](2026-12-20-live-noise-controls.md)
extends the running noise update to sensitivity, bias and release.

## Package upgrade policy

The microphone policy advertises compatible mono and stereo capabilities for
both version 1 and version 2. A published helper can therefore use a newly
installed policy during a package upgrade. The new helper requires version 2
before it can use the live attenuation control. The shared retirement and DSP
receipt markers still identify duplicate policy owners.

A private PipeWire 1.6.12 session using the published 0.68.0 application and
helper, followed by the candidate service and DSP, passed idle and active
service replacement with the same physical-source fixture, recording client
and defaults. A separate late-loading check confirmed both marker versions,
retirement and receipt markers, and duplicate-owner rejection. Both sessions
had hardware monitors disabled.
