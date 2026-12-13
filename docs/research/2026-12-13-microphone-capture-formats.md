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
