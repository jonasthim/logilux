# Character voices on the regular microphone

The published Logilux 0.29.0 audio helper and LADSPA plugin passed the
package microphone fixture on both a native PipeWire Mono input and an AUX0
input shaped like the PRO X 2 receiver's capture channel. A generated 48 kHz
source supplied tones at 50, 375 and 12,000 Hz. The fixture used a private
PipeWire session with hardware monitors disabled.

| Selection | Measured change |
| --- | --- |
| Giant | The 375 Hz carrier shifted to approximately 250.28 Hz. |
| Chipmunk | The carrier shifted to approximately 561.87 Hz. |
| Robot | Sidebands appeared at 305 and 445 Hz. |
| Radio | The carrier retained about 74% of its amplitude. The 50 Hz and 12 kHz tones retained at most 10% of theirs. |
| Off | The three original tones returned to within 10% of their prior amplitudes with the same cleanup configuration. |

Each change retained the recorder's PipeWire object serial, the device list
and the default input and output. Cleanup after a WirePlumber restart was
also verified on Mono. The native Arch packaging workflow runs the same
fixture on both layouts. Physical speech quality and capture in third-party
apps remain open.

## ALSA capture through PipeWire

`arecord` captured the original source through the ALSA PipeWire PCM on both
Mono and AUX0. All four effects and Off passed with the published 0.29.0
helper and plugin. The existing recording stream stayed connected, and
the device list and defaults stayed the same. A PipeWire loopback feeds the
virtual source with 48 kHz tones pulled at the graph clock. This avoids
timing gaps from a separately scheduled FIFO writer. The Arch package check
repeats the AUX0 capture through the installed plugin and checks the measured
PCM. Direct ALSA hardware capture bypasses PipeWire.
The test uses generated audio and a standard ALSA recorder. Speech and Dilla
acceptance remain open.

[Logilux 0.29.0 release notes](../releases/v0.29.0.md)
