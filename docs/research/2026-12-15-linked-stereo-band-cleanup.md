# Stereo de-popping and de-essing share each band’s attenuation

The PRO X 2 ClearVoice2 reference processed two different 48 kHz input
channels. Changing the other channel changed the band-stage output on
either side. Swapping the two inputs swapped the output channels sample
for sample. The test isolated de-popping and de-essing with the Classic
Radio settings, then repeated the same input with the other channel set
to zero. Every frame was generated and processed in an isolated Wine
session using reference DLL SHA-256
`21ab694f61b1558e092b5669c5564451065e9f3e81994e9c594562979763fc46`.

Logilux now detects the strongest filtered peak across both channels
for each band. It applies the same smoothed attenuation to both channels.
The left and right filters keep their own histories. The band stage still
has 128 frames of lookahead and a 32-frame adapter. The solo band-stage
comparison used 960 guarded reference calls and measured a maximum
sample error of 0.00001170 after the adapter alignment. Previous processing
had a maximum error of 0.09281 on that same signal. A [stereo regression
fixture](../../tests/fixtures/native-cleanup-bands/README.md#linked-stereo-capture)
replays an aligned window across irregular application read boundaries.

## All factory presets

The same unequal left and right stimulus passed through all 12 complete
factory chains. A separate dry case supplied the exact input PCM. Each
case processed 245,760 frames in 960 guarded calls. The reference reports
1,280 frames of delay. Logilux adds 352 frames from its stream adapters.
The comparison uses all 245,408 aligned frames on each channel.
The reference capture SHA-256 is
`a3058f4e44e4a81b0975106773c3a05647e0a341348ab753ad6afd47c6d2cfd8`.

| Preset | 0.54.0 RMS error, left / right | Linked bands RMS error, left / right |
| --- | ---: | ---: |
| Warm and Vintage | 0.000468 / 0.000393 | 0.000110 / 0.000392 |
| Low Voice - Loud | 0.002103 / 0.006276 | 0.000028 / 0.000136 |
| Low Voice - Soft | 0.016284 / 0.009347 | 0.000060 / 0.000396 |
| High Voice - Soft | 0.006382 / 0.021039 | 0.000070 / 0.000314 |
| High Voice - Loud | 0.002776 / 0.011382 | 0.000042 / 0.000167 |
| FM | 0.007774 / 0.008804 | 0.000053 / 0.000170 |
| Crisp and Warm | 0.012882 / 0.007467 | 0.000050 / 0.000171 |
| Classic Radio | 0.002710 / 0.022207 | 0.000054 / 0.000233 |
| Broadcaster 2 | 0.003846 / 0.002101 | 0.000152 / 0.000158 |
| Broadcaster 1 | 0.002283 / 0.001114 | 0.000035 / 0.000179 |
| Bass Boost | 0.002631 / 0.004319 | 0.000170 / 0.000158 |
| AM | 0.005043 / 0.003419 | 0.000037 / 0.000473 |

Classic Radio's right-channel RMS error fell from 0.022207 to 0.000233.
The largest remaining RMS error among all the measured stereo channels
was 0.000473. In isolation, the measured high-pass and limiter results
matched sample for sample. The Rust output clamps sample values to
±1.0 at the output boundary. Accounting for that clamp made the isolated
gate/compressor result sample-identical and left the isolated EQ error
below 0.000057 RMS per channel.

## Original microphone in PipeWire

A private PipeWire session ran the same published-candidate audio helper
and WirePlumber policy with each version of the DSP module in turn.
A generated stereo source put a louder 6 kHz tone on the left. The
de-esser reduced the two channels to 15.2% and 100.0% of their dry levels
with the 0.54.0 candidate module. The linked module measured 15.2% on
both sides. Each run kept the original recording stream, source and
default devices. Stopping restored the initial levels.

The same generated PipeWire check measured about 15% gain on both channels
at 44.1 kHz and 96 kHz. The existing recording returned to dry on Stop. On the
separate 88.2 kHz Broadcaster 1 capture, the previously fixed alignment gives
RMS errors of 0.002782 and 0.001991 with linked bands. The 0.54.0 values were
0.005887 and 0.007244. Rate conversion still contributes measurable differences.
[88.2 kHz reference and alignment](2026-12-15-microphone-source-rates.md#conversion-and-combined-cleanup).

These checks use generated signals and static settings. Physical speech,
broader native rate comparisons and live parameter changes remain open.
[Earlier stereo dynamics measurements](2026-12-13-linked-stereo-microphone.md).
