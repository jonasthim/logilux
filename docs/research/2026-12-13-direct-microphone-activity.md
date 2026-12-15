# Direct microphone activity

The direct microphone lease is ready before an app starts recording. The
previous status showed **Processing** throughout that lease. A generated
PipeWire source also stayed in `RUNNING` state without any recorder. The
helper now requires both a running source and an active outgoing link from
the node it bound using the source's serial. Paused and negotiating links
and Logilux setup streams do not count as recording. Link removal returns
the service to **Waiting for audio**. The app shows **Mic ready**
while waiting and keeps its Stop action available.

The service asks its existing helper for activity. No additional stream or
virtual device is needed for the status check. The helper answers over its
existing control pipes. A pending query leaves the service worker available
for saved-setting changes and Stop. If a reply takes 750 ms, the page shows
**Activity unknown** until a fresh reply arrives. The service discards the
late reply before asking again. The matching helper probe rejects older
helpers before Start because they would close the lease on an activity query.
Switching input clears the activity from
the outgoing source. The direct lease can still follow linked profiles while
waiting for a recorder.

The private PipeWire test opens and closes one recorder while keeping the
original source and lease. A separate service test verifies waiting,
processing and waiting again with the same lease process throughout.
PulseAudio and ALSA PipeWire PCM each observe the idle, connected and idle
states and exclude a setup stream while its link is active. Both then check the original source through
all four character voices and Off, the plosive and sibilance filters, and
limiter updates. The previous public helper ended its lease on the new query,
which verifies that the activity test exercises the change.

The native synthetic fixture covers waiting, processing and an unknown
status in the page and title bar, plus Stop and restart while idle.
In a separate private Dilla 0.2.0-alpha.36 mic test, the actual service
reported waiting before Dilla connected, processing through the Giant and
Chipmunk changes and Off, and waiting after Dilla closed its recorder. Dilla
kept its original PulseAudio source and output. All 37 desktop shell tests
and strict workspace Clippy passed. Physical speech remains unverified.
In the 0.36.0 candidate, removing the source during a generated AUX0 recording
stopped the graph and reported that the microphone input disconnected. A
replacement with the same name had a different PipeWire object serial. It
carried dry audio until explicit Start restored the saved Robot voice. Stop
restored the dry input and kept the replacement recorder connected. The
session ended with its original endpoints and defaults.

[Desktop workflow](../desktop-design.md).

## Setup buffers during a slow control check

The temporary microphone setup stream returns discarded buffers on PipeWire's
audio thread. Its callback only dequeues and returns the available buffer.
Routing verification and control replies still run on the helper's control
loop. PipeWire owns the stream and stops its callbacks during destruction.
[PipeWire capture stream lifecycle](https://docs.pipewire.org/audio-capture_8c-example.html).

In an isolated PipeWire 1.6.12 session with WirePlumber 0.5.21, the test
delayed the helper's control poll by 40 ms while holding an open microphone
handoff. The graph quantum was 1,024 frames. The table shows the last
observed cumulative setup-stream error counter in each run, sampled with
`pw-top`.

| Running graph | Previous helper | Development helper |
| --- | ---: | ---: |
| 176.4 kHz | 890 | 0 |
| 192 kHz | 983 | 0 |
| 192 kHz with the original recorder connected | 998 | 0 |

With the original recorder connected, its error counter stayed at zero
in both implementations. The helper identified that recorder during
handoff. The generated PCM measured about twice its baseline level with a
6 dB limiter boost. Stop returned the signal to its dry level while
keeping the recorder, device list and defaults. A separate diagnosis traced
an intermittent tone-check failure to the fixture's player.
[ALSA stimulus verification](2026-12-15-microphone-source-rates.md#alsa-measurement-stimulus).
