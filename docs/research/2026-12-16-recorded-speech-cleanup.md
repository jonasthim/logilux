# Factory microphone cleanup on recorded speech

The PRO X 2 ClearVoice2 capture reference and the Rust cleanup chain
processed the same four LibriSpeech recordings. Each stereo case uses
different readers on the two channels. One pair has digital silence before
speech. The other has a generated background present from the start.
The recordings come from Panayotov, Chen, Povey and Khudanpur's
LibriSpeech test-clean set, distributed under CC BY 4.0.
[OpenSLR SLR12](https://www.openslr.org/12).

## Input and alignment

Each channel uses the first four seconds of its utterance. FFmpeg 9.1
resampled the 16 kHz mono source to 48 kHz. Peaks were scaled to 0.24 on
the left and 0.19 on the right, with 28,800 frames preceding speech and
24,960 after it. The background case adds separately generated low-pass
noise at RMS amplitudes of 0.004 and 0.008 from the first input frame. The
background used NumPy's PCG64 generator with seed 16122026, then
`y[n] = 0.94 * y[n - 1] + 0.06 * x[n]`, starting at zero.

| Input | Left utterance | Right utterance | Interleaved float32 SHA-256 |
| --- | --- | --- | --- |
| Clean | `121-121726-0000` | `61-70968-0000` | `40f7dcbfa44e6c197529ab6100cf5cabf1cc59e6c13d766249084206bd9c9a81` |
| With background | `237-126133-0000` | `260-123286-0000` | `1aa52aa27d1ca0e8b046234d35235dfad4f939cbbd375bc4d1102c76ec602e82` |

Both sweeps ran all 12 factory presets plus bypass, with 12,480 guarded
reference calls each. Bypass matched the input bytes. Every enabled reference
case reported 1,280 frames of delay. The Rust chain took 157-frame reads and
added 352 frames of buffering relative to the reference. The comparison
used all 245,408 aligned frames on each channel. The reference DLL and preset
settings are the same ones used for the earlier factory comparison.
[Reference provenance](2026-12-15-linked-stereo-band-cleanup.md#all-factory-presets).

## Startup silence and background learning

The shipped 0.61.0 Rust DSP matched the noisy recordings more closely
than the clean recordings with a silent lead-in. The prototype let the
noise stage advance through initial digital silence and kept its existing
calibration behavior once the channel had received a signal.

| Highest measured error across presets and channels | 0.61.0 DSP | Prototype |
| --- | ---: | ---: |
| Clean RMS sample error | 0.018889 | 0.000783 |
| Clean peak sample error | 0.278489 | 0.046763 |
| Clean RMS error as a share of the reference RMS | 16.74% | 0.60% |
| With background RMS sample error | 0.000439 | 0.000439 |
| With background RMS error as a share of the reference RMS | 0.30% | 0.30% |

All 24 clean preset outputs improved in RMS and peak error. The background
renders remained byte-identical across the two Rust builds. The prototype
passed the existing mute-and-return regression after calibration. It failed
the existing test for learning steady noise after startup silence. In that
test it let 99.7% of the noise amplitude through in a window that requires
less than 62.5%. The prototype remains outside the shipping audio path.

A matched control replaced only the leading zeros in the clean case
with a constant `1e-9` sample value. Every sample from the start of
speech onward stayed the same. After speech started, the native outputs
for the two inputs differed by at most 0.000012 RMS. With the nonzero
lead-in, the shipping Rust chain's maximum RMS discrepancy from the
reference fell to 0.60%. This isolates the exact-zero startup path.

| Guarded reference capture | SHA-256 |
| --- | --- |
| Clean | `bec68af60433c582462134f49343d459baf0f72da43b4456b4b1600ffcfb8066` |
| With background | `7c35906a732c748289bc83eca31c817bc1b6b8a3d702f570ded19172254404fc` |
| Clean with nonzero lead-in | `09abecf59550f731519a832614c9fb4375b8502e3ab6527fbdeaa3ef07f15ddb` |

These are offline runs using recorded speech and fixed preset settings.
Physical microphone response, live input changes and full vendor
equivalence remain open.
