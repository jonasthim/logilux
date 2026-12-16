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

PipeWire can select an allowed rate while the graph is idle. Its `clock.rate`
setting remains the configured default. A private remapped microphone kept
`clock.rate` at 48 kHz and `clock.force-rate` at zero as successive recorders
selected running rates of 48, 96 and 32 kHz. The earlier helper kept the old
effects lease at 96 kHz. The corrected helper reads the running driver clock
for the selected source from PipeWire's profiler. It opened a new lease at
96 kHz and reported failure at 32 kHz. The fixture kept the endpoint list and
defaults stable and restored its private routes on completion.
[PipeWire clock configuration](https://github.com/PipeWire/pipewire/blob/f0db3ddb7ce17b15df2aca860a10472f2aa6da5c/doc/dox/programs/pipewire.1.md#L55-L64) ·
[PipeWire profiler records](https://docs.pipewire.org/group__spa__param.html).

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

The locally built 0.37.0 release candidate also ran Dilla 0.2.0-alpha.36's
**Let’s check** loopback on a 96 kHz private graph. The original AUX0 input
and playback output stayed selected across all four voices and Off. Dilla's
375 Hz test tone shifted to 250.28 Hz for Giant and 561.87 Hz for Chipmunk.
Robot produced 305 and 445 Hz sidebands. Radio reduced the 12 kHz tone to
2.1% of the carrier amplitude, and Off restored its 15.5% ratio. The recording
and playback streams, device list and defaults stayed the same throughout.
The Dilla run held the graph at 96 kHz. It used generated audio and no
physical headset or live call.

The installed Arch package checks exercise these paths with the packaged
executable, audio helper, DSP module and WirePlumber script.

The mixed-version test loaded the published 0.36.0 DSP module and WirePlumber
policy with the development service. A change from 48 to 96 kHz initially
left the recorder dry while PipeWire still exposed the old effects controls.
The clock check replaced that stale processing state with **Activity
unknown**, then **Failed** when the old module could not attach at 96 kHz.
After replacing the DSP file in the private session with the development
module, another Start restored Robot at 96 kHz on the original recorder.

## 32 kHz graphs

The packaged 0.37.0 preview could not attach the direct microphone effects
at a forced 32 kHz PipeWire rate. The development module converts each
pair of graph frames to three frames at the 48 kHz microphone rate, then
converts back. The audio service checks the same supported rates as the
module. The 48 kHz chain and its stereo channel handling are shared with the
other direct rates.

The private PipeWire checks exercise a retained recording through forced
48, 96, 32, and 24 kHz graphs. They verify Robot sidebands after recovery at
supported rates and dry samples with a reported failure at 24 kHz. A second
fixture changes the actual graph rate through newly opened recorders while
the configured rate stays at 48 kHz. The ALSA PipeWire PCM and PulseAudio
clients each kept the same input and recording stream at a forced 32 kHz
graph rate through all four character voices and Off. Their Giant and
Chipmunk tones measured 250.28 Hz and 561.87 Hz from a 375 Hz input. Live
limiter boost, band cleanup, bypass, and dry audio after Stop also passed.
These checks use generated signals. Physical speech remains open.

## Transient clock recovery

A private recorder reproduced the worker stopping after a brief forced
24 kHz graph, even when PipeWire returned to 48 kHz on the same input. The
worker now checks the original input and retries opening the effects within
its four-second recovery window. Playback defaults and input identity stay
the same. Stop cancels recovery, and a graph that stays incompatible reports
an actionable failure once the window expires. The private fixture checks
Robot PCM after the rate returns, dry PCM after Stop and the retained stream
and endpoint identities. A second check passed when PipeWire switched clocks
with the configured default held at 48 kHz. Both checks use generated audio.

If the helper stops answering activity queries, the service gives a late
reply time to arrive before retiring the old helper. A verified replacement
uses the same input and settings. The worker regression also checks the case
where the first recovery probe times out and a later probe succeeds.

An active Dilla loopback exposed a second problem. PipeWire reports samples
from multiple drivers. The helper used SPA's property search to read a list
of followers. That search wraps, so a sample containing only unrelated
followers could stall clock verification. The helper now stops when the
search returns to its first follower. A native regression verifies the
selected driver, a matching follower, and a sample with no matching follower.
[PipeWire 1.6.12 property iterator](https://github.com/PipeWire/pipewire/blob/1.6.12/spa/include/spa/pod/iter.h).

The corrected helper passed an independent ALSA duplex test and Dilla's
private mic test through a forced 32→24→32 kHz change. In Dilla's test the
Robot sidebands returned after recovery, and the original microphone input,
headphone output, both streams, and system defaults stayed the same. The
private tests used generated audio. Physical speech remains open.

## Recover after a WirePlumber restart

With two mpv players running 7.1 surround, the development PipeWire graph
switched through 176.4 and 192 kHz and back to 48 kHz. A retained AUX0
recorder on the regular microphone input measured Robot sidebands throughout
those clock changes. Restarting WirePlumber left both playback streams
processed. The original microphone helper exited when its policy marker
disappeared, and the same recorder returned to a dry signal. The focused
regression reproduced the failure independently with the 0.56.0 package
candidate executables.

The development helper reports a lost microphone policy as a missing graph
through the existing activity query. The worker verifies retirement and
opens a new lease on the original input using the last applied configuration.
The combined test then measured Robot on the same recorder after restarting
WirePlumber and after stopping playback EQ. Stopping microphone processing
restored the dry signal. The tests used generated audio and no physical devices.

The focused private regression passed with a saved edit pending. It verified
the last applied boost on both the meter and recorded samples after restart,
a fresh lease on the same source, and unchanged recorder and audio defaults.
The existing forced and unforced graph-rate checks also passed.

The helper-level package fixture verifies the missing-graph activity reply
after the restart. Closing the helper's input then confirms detachment and
the recorder returns to its dry signal. The separate duplicate-policy
fixture still rejects overlapping policy owners.

## Resume when the replacement policy appears

The helper tracks the metadata objects on its connected PipeWire core. If
the policy disappears and its required markers return, the next microphone
activity check reports that the policy was replaced. The service retires
the old graph and verifies the replacement on the same input. Missing
markers and other uncertain activity still use the existing grace period.
The old graph must pass retirement verification, and the replacement
still requires the running graph rate and matching effects readback.

A network-isolated Ubuntu 26.04 session ran Chrome for Testing
156.0.8078.4 with PipeWire 1.6.2. The same 48 kHz loopback call received
Giant and Chipmunk before switching to Robot and restarting WirePlumber.
A second recorder measured the same PipeWire source directly. Both
recorders used 50 ms windows. The interval below half of the pre-restart
Robot sideband level measured 700–750 ms at the receiving browser in
three runs with a local 0.61.0 baseline. Three runs with the development
fix measured 50–150 ms at the browser and 50–100 ms at the source. The raw
source measured 700 ms in all three baseline runs. The browser reported
zero concealed Opus samples in the measured interval. The tests retained
the source, recording stream, received track and audio defaults.
[Web Audio sample-frame timing](https://developer.mozilla.org/en-US/docs/Web/API/AudioWorkletGlobalScope/currentFrame).

Separate dry controls kept the generated 375 Hz carrier through the
policy restart with both file-backed and oscillator sources. The full
microphone graph suite also passed on stock Ubuntu 26.04 and CachyOS,
including forced and unforced rates, pending settings and Stop after
recovery. The browser timing comparison measures one character effect
on generated audio at 48 kHz. Physical speech and other conferencing
services remain open.

## Keep capture-link proxies until server removal

Under contention on Ubuntu 26.04, two of 48 instrumented startup runs saw
PipeWire 1.6.2 reject a vanished global. A queued destroy for the same proxy
then produced a core error during startup. The direct lease disappeared
before readback in those runs. Other runs selected the virtual input after the
same error. The server sends a resource-removal acknowledgement when a bind fails. [PipeWire
registry binding and removal](https://github.com/PipeWire/pipewire/blob/1.6.2/src/pipewire/impl-core.c#L53-L73).

The helper now holds each capture-link proxy until the server reports its
removal. Graph activity uses the current link serial and ignores activity
from a removed proxy. This keeps errors from outstanding observation requests
attributed to their own proxy. The original source and graph checks remain
part of direct processing. A deterministic test replaces a link at the same
PipeWire global ID with a new serial while the old binding is still active.
Only the replacement binding contributes to activity.

The candidate passed the complete stock Ubuntu 26.04 graph suite with the
retirement receipt fix, including WirePlumber restart and recovery on the
same input. In 128 focused starts, the earlier startup error did not recur.
Of those runs, 125 completed, one private server failed during setup and two
failed at Stop with missed retirement receipts using the startup helper by
itself. A further 40 runs repeatedly opened and closed a second recorder
while retaining the original. With both fixes, 35 completed and none had the
earlier startup error. The remaining runs missed a signal threshold, an
activity check or a Stop acknowledgement under load. These generated-signal
checks leave physical microphone acceptance and the remaining load failures
open.

## Wait for a supported running rate

The 0.57.0 Arch package job timed out once while restoring direct microphone
effects after a temporary 12 kHz recording. It passed on retry. With the
released executables, a controlled private recording reproduced a related
failure. After the old lease cleared, a new one appeared even though the
selected running graph stayed at 12 kHz. The configured clock still reported
48 kHz. In the delayed switch trial, the replacement timed out before the
service confirmed effects at 48 kHz.
[First release workflow attempt](https://github.com/jonasthim/logilux/actions/runs/49670220946/attempts/1).

The development helper checks the observed clock of a running source before
publishing the lease. A confirmed unsupported rate can be retried inside the
existing recovery window without requesting another graph. An idle source can
still use the existing warm-up. Every successful start verifies the running
clock and controls after attachment.

The focused regression held 12 kHz through several retry probes. It failed
on the released build after observing a new lease. The patched build left the
lease closed until the 48 kHz recorder returned. It also recovered in a private
trial that held 12 kHz for another 2.3 seconds after the old lease cleared.
That trial resumed processing about 0.41 seconds after opening the new
recorder. The complete fixture covered forced and unforced rate transitions,
policy restart, meter readback, Stop and unchanged audio defaults.
