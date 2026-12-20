# Live microphone de-popper and de-esser controls

## Reference measurements

Guarded ClearVoice2 reference captures isolated the low and high cleanup
bands at 48 kHz, in mono and stereo. Generated signal segments combined
120 Hz, 500 Hz, 1 kHz, 4.5 kHz and 6 kHz tones at varying levels with
low-level noise. Each case used 192 blocks of 256 frames. The update was at
frame 24,576. The component's stage enable flag was checked separately from
the two band switches, and the isolated low and high captures each reported
128 frames of latency. All other cleanup stages were bypassed.

The 16 cases for each isolated band included a baseline, a no-op, and live
and reset edits of threshold (-20 to -30 dB), center frequency (120 to 500 Hz
for the low band, 4,500 to 6,000 Hz for the high band), width (1 to 4), maximum
attenuation (-20 to -3 dB), attack (1 to 40 ms), release (80 to 250 ms), and
all six together. Four additional cases with both bands enabled tested the
baseline, no-op, live and reset combined twelve-value edit. Parameter
readback, buffer guards and finite PCM checks passed throughout. Each of
the two independently repeated runs matched byte for byte.

| Configuration | Layout | Calls per run | Receipt SHA-256 |
| --- | --- | ---: | --- |
| Low band | Mono | 3,072 | `127689a2ffdfeb77387c62e5406bb160436aa0ada81c106f9b8a86b1ac74f46b` |
| Low band | Stereo | 3,072 | `b03e4ca737f3cb58d0923e781dc542768b353de8fbca5c3d68b552f271c8f239` |
| High band | Mono | 3,072 | `56bc63d56a2e937d7a24c54489cec898fe54473142d2406e8be2fba2c24e8406` |
| High band | Stereo | 3,072 | `b50ae9d207188b1545dbc7d27986b843e57f008862098702e4f49ad7800e02fb` |
| Both bands | Mono | 768 | `25ba87c7758ed8e223a871b955b4d82c422b46cc75ab952872f5ae626359c075` |
| Both bands | Stereo | 768 | `2b197fd7244ec0c4a3cb562abf5dcc1e09599741bf319bdfdf0a1206ed017c52` |

Every capture matched its baseline before the update and the no-op cases
matched throughout. All live edits changed output. Resetting the reference
processor discarded its delayed signal. The static reference inspection
also located its band geometry parameter transition. It advances the
frequency and bandwidth targets once per API processing block, using the
50 ms transition, integer processing block rate (187 Hz for these calls)
and 0.01 parameter snap tolerance. The detector and output filter width
factors are applied before smoothing.

## Independent Linux implementation and replay

Logilux retains the per-channel bandpass states, shared level and gain
history, delayed signal and partial read buffer. The threshold, maximum
attenuation and timing settings update the active stage immediately. The
geometry advances on a fixed internal 256-frame cadence at 48 kHz with the
measured 50 ms transition and snap threshold. This preserves time behavior
across different application read lengths and keeps each channel's filter
history. A new target can interrupt an existing transition. Unchanged
geometry incurs no coefficient work. Existing profile bounds apply. Changes
to the band enable flags remain on the verified graph-replacement path.

The built Rust LADSPA descriptors processed the same generated input through
aliased mono and stereo buffers. Alignment accounted for the 32-frame
additional Rust stream delay. The local no-op was bit-identical and each
edit preserved the existing 32 buffered frames. Replacing the filter
coefficients immediately while retaining the transposed state gave initial
128-frame RMS errors as large as 0.005364 normalized PCM. Reconstructing
state from prior inputs and outputs without smoothing gave similar errors.
Advancing the measured smoothed geometry while retaining the transposed
state reduced those initial RMS errors to below 2.40e-7 for the low band
and 1.88e-9 for the high band. The combined twelve-value edit's initial
error was below 1.18e-7. Resetting the Rust processor at the same edit gave
up to 0.02531 initial RMS error.

Across six measured post-edit intervals, the largest low-band error was
6.71e-5 in the attack-only case. All isolated high-band edits stayed below
3.00e-8, and the both-band edit stayed below 4.75e-7. The baseline aligned
RMS was below 1.89e-6 for the low and combined stages and 1.66e-8 for the
high stage. These comparisons establish close agreement for the measured
signals, selected settings and isolated stages. Full arbitrary-signal,
complete cleanup-chain and physical speech equivalence remain open.
No vendor binary or captured reference PCM is added to the repository.

## Private audio verification

A filter-level unit fixture verifies the first transition step, retargeting
an active transition, convergence and retention of filter state. A generated
mono/stereo PCM fixture changes each scalar after a partial 32-frame block.
It checks unchanged buffered output, a measurable control effect, finite PCM
and identical output with different read sizes. The linked profile and native
and resampled LADSPA fixtures also exercise combined live updates.

Private PipeWire 1.6.12 and Ubuntu 26.04 PipeWire 1.6.2 sessions confirmed all
12 scalar edits individually through the native helper, advancing DSP
receipt generations from 56 to 78 by two each time. Every edit opened one
reader connection, with no processor reactivation. Explicit graph writes
confirmed the same controls through the active DSP after closing the mapping
server. The older server returned zero of the 67 control values through
Props enumeration. The recording client, original input, available endpoints
and defaults were preserved.

The full saved-profile service fixture applied all twelve settings together
on the 44.1 kHz mono and 48 kHz stereo regular input. Recorded broadband RMS
fell from 0.01081 to 0.00405 and from 0.01163 to 0.00586 respectively. Both
recordings had continuous PCM and kept the same native service lease. The earlier noise, EQ, high-pass, limiter and
gate/compressor regressions also passed. Late loading verified all compatible
earlier microphone markers through version 8 and duplicate-owner rejection.
The published 0.68.0 service, followed by the candidate, passed idle and active
replacement with the original synthetic recording source and client. All
seven private sessions disabled hardware monitors and preserved their
defaults.
