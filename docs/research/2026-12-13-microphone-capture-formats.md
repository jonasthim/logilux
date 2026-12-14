# Direct microphone capture at 44.1 and 48 kHz

## Windows reference

The pinned ClearVoice2 capture DLL with SHA-256
`21ab694f61b1558e092b5669c5564451065e9f3e81994e9c594562979763fc46`
processed the Broadcaster 1 preset at 44.1 and 48 kHz with mono and stereo
input. Four separate isolated Wine runs used 256-frame calls, known tones,
and different left and right level changes. The runs checked bypass, both
inputs driven, only left driven and only right driven. All 3,072 calls
preserved the buffer guards and returned finite samples.

| Input rate | Native reported delay | Native mono input | Native stereo input |
| --- | ---: | --- | --- |
| 48 kHz | 1,280 frames, 26.67 ms | Processed the first input and duplicated it | Kept each input on its own output |
| 44.1 kHz | 1,470 frames, 33.33 ms | Processed the first input and duplicated it | Kept each input on its own output |

With stereo input, each channel stayed silent when only the other channel
was driven. Driving both channels changed the active output of either
channel compared with driving that channel alone. The comparison establishes
linked behavior for the active preset on this signal. The isolated Windows
wrapper and the generated signal are described in the retained research
harness. [Earlier 48 kHz factory comparisons](2026-12-13-native-voice-multiband.md#full-factory-preset-comparison).

## Linux direct microphone

The published 0.35.0 helper preserved two distinct channels with a 44.1 kHz
source in a 48 kHz PipeWire graph. With the same source in a 44.1 kHz graph,
it located the microphone but could not attach the effect. The development
filter accepts both rates. At 44.1 kHz, a 64-tap windowed-sinc converter with
an exact 147:160 ratio feeds the existing 48 kHz voice stages and converts
their output back to 44.1 kHz. A full-scale step reached 1.20849 after
conversion before the processed output was bounded. The filter now clamps
converted output to full scale. Bypass uses the original samples. Processing
allocates its buffers and weights before callbacks. The graph stays on the
rate selected by PipeWire.
[PipeWire graph rate and stream conversion](https://docs.pipewire.org/page_man_pipewire_1.html).

The private stereo recorder captured 375 Hz on the left and 1,650 Hz on the
right. The 44.1 kHz graph delivered 4,987 and 3,191 amplitude units with the
6 dB limiter boost, from 2,499 and 1,599 before Start. Stop restored those
original values. The equivalent checks passed with a 44.1 kHz source in a
48 kHz graph and with both source and graph at 48 kHz. The recorder kept its
stream identity and the device list and defaults stayed the same. The native
service also started, updated and stopped saved microphone effects on the
regular source at both rates. The implementation measured here processed
stereo channel dynamics independently. A later measurement traces the native
linked stages and verifies the linked Linux path. Waveform equivalence at
44.1 kHz and physical speech verification remain open.
[Linked stereo microphone verification](2026-12-13-linked-stereo-microphone.md).

The LADSPA tests check one-shot and irregular processing, frequency and gain,
bypass, alias rejection and the existing 48 kHz signal path. The private
service test runs the normal Start, saved-profile Restart and Stop workflow
under each graph rate. X11 and Wayland passed 49 native character controls
commands each with the updated latency label.

The native guarded PCM receipts are retained outside the source tree. Their
SHA-256 digests identify the captures used in this comparison.

| Capture | SHA-256 |
| --- | --- |
| 48 kHz mono | `15b8222c2675e42db54dc403daa54f50fbbbdb2d4a556446fdf6a33d05c08fae` |
| 48 kHz stereo | `09466d2b5f1034993375c39694a7fe001440e7a16468643d6a2bad8cb5fa76bd` |
| 44.1 kHz mono | `2231b0d901fec84366138ef570fd1580360856f21215f82bac0ede88a1919bce` |
| 44.1 kHz stereo | `5f3d2dac2379f83c44ac3f9d99d67e2b5a82c5ea71c3ae531003c2e1dc388b17` |

## Stereo waveform and dry path follow-up

We replayed the retained dry stereo capture through the Logilux LADSPA
microphone using Broadcaster 1 and irregular 157-frame calls. The comparison
scored both channels over reference frames 2,048 through 48,127. For each rate,
we searched for one whole-frame shift that minimized the combined RMS error.
This accounts for the different processing delays and provides a comparison
of the overlapping waveforms.

| Graph rate | Logilux shift | Left RMS error | Right RMS error | Left peak error | Right peak error |
| --- | ---: | ---: | ---: | ---: | ---: |
| 48 kHz | 352 frames later | 0.000520 | 0.001164 | 0.002688 | 0.008822 |
| 44.1 kHz | 111 frames later | 0.005971 | 0.012994 | 0.115469 | 0.068724 |

A second guarded capture added 120 and 6,000 Hz to the left channel and
170 and 4,200 Hz to the right channel. With the full Broadcaster 1 settings,
the aligned left/right RMS errors were 0.004259/0.001451 at 48 kHz and
0.021407/0.012090 at 44.1 kHz. Testing the individual high-pass, noise
reduction, linked gate/compressor, EQ, band cleanup and limiter at 48 kHz
put their RMS error below 0.000007 per channel on this input. Removing EQ
from the full 48 kHz comparison lowered the RMS errors to 0.000044/0.000377.
Reversing the EQ and band cleanup order increased both full-chain errors, so
the established stage order stays in place. These experiments show which
combinations need further measurements.

With all stages off, the 48 kHz reference passed the test impulses through
unchanged. At 44.1 kHz the active reference wrapper still displaced and shaped
the impulses. The published Logilux plugin also resampled the signal in this
configuration. The development plugin preserves the sample words when every
Blue VO!CE stage is disabled and Character is Off. This matches the dry signal
Logilux reports for the configuration. Tests cover mono and stereo at 32,
44.1, 48 and 96 kHz, and verify that an enabled character effect still runs.

The richer stereo capture completed 1,536 guarded native calls at each rate.
The impulse capture completed 576 per rate. The native reference, harnesses
and untrimmed captures remain outside the source tree. No physical microphone
was used. Processed waveform differences at 44.1 kHz and physical speech
remain open.

| Follow-up capture | SHA-256 |
| --- | --- |
| Rich stereo, 48 kHz | `40d97a57e61a177236615ce3709c9d96d91cc27bc24b0543efb0ed880a557170` |
| Rich stereo, 44.1 kHz | `43c8c3d81095fea994eb6c2995c25a163a9a8ae64b590a698edcf72e0f9a9004` |
| Individual stage omitted, 48 kHz | `9fb82a83a0762069c6818421ed933d467ae795fae9ae496240764e0cb859479b` |
| Stereo impulse, 48 kHz | `e8e338de152c7c11a7124c4f6212aa391857d120eb2c498548777c089c49586c` |
| Stereo impulse, 44.1 kHz | `c3cba2a6e3f93c2ebb23d0c3ff11e34e958de6624312d129f110df60816017a4` |

## Conversion delay and EQ order

The retained 44.1 kHz conversion-only capture places the first impulse peak
at frame 274 after the input. The earlier Logilux conversion-only capture
places it at frame 61. The averaged response over 147 rational-clock phases
adds about 0.019 and 0.441 frames to those peaks, respectively, in the
200 Hz to 6 kHz passband. The conversion-only Linux capture predates the
all-effects-off dry path. This comparison characterizes processing when the
rate converters are active.

We ran the 0.46.0 package preview's LADSPA module on the retained stereo dry
inputs in 157-frame calls. For the rich stimulus, the table aligns reference
frames 2,048 through 48,127 with a whole-frame offset and a fractional
correction predicted from the impulse comparison. For stages with additional
latency, the correction also uses the fractional part of the 48 kHz delay
converted by 147/160. The offline comparison pairs reference frame `n` with
replay frame `n + offset + correction`. Positive values advance the replay
on the comparison timeline by selecting later samples from the replay buffer.
The fractional part uses a Fourier phase shift on the whole replay buffer
before slicing the comparison window.

| Enabled stages at 44.1 kHz | Whole-frame offset | Fractional correction, frames | Whole-frame RMS L / R | Fractional RMS L / R |
| --- | ---: | ---: | ---: | ---: |
| High-pass | −213 | +0.4216 | 0.020573 / 0.016649 | 0.000384 / 0.000264 |
| Noise reduction | +23 | −0.3784 | 0.017284 / 0.014242 | 0.000230 / 0.000269 |
| Gate and compressor | −183 | −0.1784 | 0.006189 / 0.007654 | 0.000475 / 0.000376 |
| EQ | −213 | +0.4216 | 0.045309 / 0.016951 | 0.000484 / 0.000278 |
| Band cleanup | −183 | −0.1784 | 0.008653 / 0.006951 | 0.000298 / 0.000233 |
| Limiter | −183 | −0.1784 | 0.013296 / 0.014145 | 0.002089 / 0.001320 |
| Broadcaster 1 | +111 | −0.1784 | 0.021099 / 0.011982 | 0.004569 / 0.002582 |

The same predicted full-chain correction on the earlier stereo input
measured 0.005701/0.004232 RMS. The measured 48 kHz rich-stimulus result was
0.004110/0.001408 RMS with whole-frame alignment. The remaining full-chain
differences include behavior beyond the fractional delay.

An experimental Rust build moved EQ before high-pass, before noise
reduction, before the gate/compressor, after band cleanup and after
limiting. Its baseline produced the same samples as the preview. The
current placement after the gate/compressor and before band cleanup
had the lowest or tied RMS error on both stereo stimuli at both rates.
On the rich 48 kHz input, EQ after band cleanup measured
0.008797/0.009320 RMS, and EQ before the gate/compressor measured
0.020180/0.018167 RMS. Complete waveform equivalence and physical speech
acceptance remain open.

The replay used the [downloaded package preview](https://github.com/jonasthim/logilux/actions/runs/49389654612)
at commit `eb887e0eec07ba98323de462891011db8f068c0d`. Its module SHA-256
was `e847c3d60af826f07383f1936acdf60155c81cb0b3f8d0050427e8a8e05ad87b`.
