# Direct microphone graph recovery

The 0.36.0 package preview reported an eligible direct input at 96 kHz, but
Start failed when WirePlumber tried to attach its effects. In a separate
private session, Robot produced 305 Hz and 445 Hz sidebands on a 375 Hz input
at 48 kHz. Forcing the graph to 96 kHz removed both sidebands while the service
still reported **Processing**. Returning the graph to 48 kHz kept the signal
dry and the recorder connected.
[0.36.0 package preview](https://github.com/jonasthim/logilux/actions/runs/49096977607).

The development processor keeps its DSP stages at 48 kHz and converts samples
from a 96 kHz PipeWire graph in both directions. Its stereo limiter shares
gain without mixing the channels. The helper checks the PipeWire clock
settings and verifies the effects controls before reporting live processing.
A clock change invalidates the previous graph observation because PipeWire
can keep exposing its old control values. A brief loss shows **Activity
unknown**. If the loss persists, the service opens a fresh effects lease
on the same input with the last applied settings. It reports a failed
restoration when the replacement graph cannot attach. The helper also checks
for a verified clock when no recorder is connected. A suspended source can
omit its controls while idle. The helper uses the native enumeration sequence
to ignore Props replies from previous requests.
[PipeWire node enumeration](https://docs.pipewire.org/group__pw__node.html).

The private service test started Robot directly at 96 kHz, then applied the
preset through a saved-profile restart at 48 kHz. It measured processed PCM
after switching to 96 kHz and back to 48 kHz. A forced 32 kHz graph caused a
reported failure and dry capture. The test switched to 48 kHz, started the
effects again, and verified Stop restored the dry signal. With the recorder
closed, forcing the clock to 32 kHz reproduced the old helper getting stuck
in **Waiting for audio**. The corrected helper reported the failed recovery.
Deleting the effective clock setting during an active recording also produced
a reported failure and dry capture. Restoring the setting allowed Start to
process the original recording stream again.
During the recording, the source and recording identities stayed the same.
The device list and defaults stayed the same throughout. Mono AUX0 capture
passed gain, all four character voices, bypass and cleanup checks at 44.1 kHz
through PulseAudio and 96 kHz through the ALSA PipeWire PCM. Generated signals
and private servers supplied the audio. Physical speech remains open.

The installed Arch package checks exercise these paths with the packaged
executable, audio helper, DSP module and WirePlumber script.

The mixed-version test loaded the published 0.36.0 DSP module and WirePlumber
policy with the development service. A change from 48 to 96 kHz initially
left the recorder dry while PipeWire still exposed the old effects controls.
The clock check replaced that stale processing state with **Activity
unknown**, then **Failed** when the old module could not attach at 96 kHz.
After replacing the DSP file in the private session with the development
module, another Start restored Robot at 96 kHz on the original recorder.
