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
A brief loss shows **Activity unknown**. If the loss persists, the service
reopens the effects lease on the same input with the last applied settings.
It reports a failed restoration when the replacement graph cannot attach.

The private service test started Robot directly at 96 kHz, then applied the
preset through a saved-profile restart at 48 kHz. It measured processed PCM
after switching to 96 kHz and back to 48 kHz. A forced 32 kHz graph caused a
reported failure and dry capture. The test switched to 48 kHz, started the
effects again, and verified Stop restored the dry signal. The source and
recording identities, device list and defaults stayed the same throughout.
Mono AUX0 capture through the ALSA PipeWire PCM also passed the gain,
character-preset and cleanup checks on a forced 96 kHz graph. Generated
signals and private servers supplied the audio. Physical speech remains open.

The installed Arch package checks exercise these paths with the packaged
executable, audio helper, DSP module and WirePlumber script.
