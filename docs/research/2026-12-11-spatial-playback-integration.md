# Spatial playback integration

Headphones can open a private 5.1 or 7.1 playback export from a saved
profile. The service verifies the virtual PCM format and physical output
identity before starting. The renderer uses the selected 48 kHz
multichannel frames, measured left/right ear responses, and a centered
low-pass path for the LFE channel. The resulting stereo PCM runs through
the same EQ, native PipeWire helper and selected headset output used by
stereo playback. The original stereo path remains the profile default.

The service refuses a layout change on the running route. Stop and Start
replace it with the requested layout. A same-layout saved EQ update is
still live. The recovery marker retains the format for exact module
cleanup after interruption.

The focused service test saved each layout through the real private
IPC, played independent rear and side test tones in their proper
channels, and captured the resulting stereo mix from the existing
headset route. It verified that the expected ear had at least 1.6 times
the amplitude for all the tested tones, that changing format stopped
short of modifying the running route, and that teardown removed the
virtual output. It passed on private PipeWire 0.3.48, 1.6.2 and 1.6.12.
The servers had no actual hardware.

The renderer is independent. The filter selection, data conversion and
license are recorded beside the [bundled measurements](../../assets/audio/README.md).
The [Windows reference](2026-12-11-pro-x2-spatial-reference.md) records
measurements used to scope the work. Physical headset listening, game
routing compatibility and complete vendor behavior equivalence remain open.


The 25-command desktop fixture passed on each of X11 and Weston
Wayland. It saved and started 5.1, saved 7.1 while 5.1 was running,
verified that Update issued no request, then stopped and started in
7.1. Both fixtures cleaned up their state and reported no physical
writes.

The existing stereo playback graph flow also passed 82 commands on
each desktop, including updates from saved revisions and stopping
while a start was pending.


The combined 0.15.0 candidate passed 721 full and 541 headless Rust
tests, formatting and strict Clippy. The same six functional test
executables and app/helper pair passed all 35 private audio cases on
Ubuntu 22.04, Ubuntu 26.04, and Arch. The installed sound defaults stayed
in place and the private servers reported zero hardware devices.

A later hosted preview missed the 7.1 signal in the embedded service test.
The test compiled its renderer without optimization. Local timing of two
seconds of 7.1 PCM took 2.24 to 2.45 seconds in that build mode and 32 to 34
milliseconds with optimization. The package workflow now optimizes the
Logilux test package so the embedded renderer runs under conditions closer to
the shipped app. The PCM check retains its level, direction and timing
requirements and reports measured levels if a future run fails.

## Large PipeWire buffers and small Linux pipes

A private PipeWire 1.6.12 test reproduced missing directional audio even in
an optimized build. The host limited the export FIFO to 8,192 bytes. At a
1,024-frame quantum a 5.1 float32 period needs 24,576 bytes, and the FIFO
probe received 851,968 bytes at that quantum versus 2,543,616 at 128 frames
for equivalent playback. The monitor stream still carried the generated
channels at 1,024 frames. The PipeWire pipe tunnel stops writing the current
buffer when its nonblocking write cannot proceed.
[PipeWire pipe tunnel implementation](https://github.com/PipeWire/pipewire/blob/1.6.12/src/modules/module-pipe-tunnel.c)

The candidate creates the surround export with the PipeWire Pulse server's
null sink and verifies the module, layout, node identity and ordered monitor
links. The existing Rust capture helper passes interleaved surround PCM to
the renderer through a local socket. A second local socket carries the
stereo mix to the playback helper. The candidate recovers both old FIFO
markers and new monitor markers using the matching module arguments.

The optimized service test passed 5.1 and 7.1 at a forced 2,048-frame
quantum on PipeWire 0.3.48, 1.6.2 and 1.6.12. Ubuntu 22.04, Ubuntu 26.04
and Arch used the same Ubuntu 22.04 binaries. Independent tones met the same
absolute level and near-ear-to-far-ear thresholds. The test also verified
that a format change requires Stop and Start and that Stop removes the
export. The private server kept its defaults and exposed zero physical
devices. In 0.22.0, the 5.1 and 7.1 modes use a selectable multichannel
output because the associated headset exposes stereo. The existing virtual
playback service cases and the direct stereo EQ service case also passed on
the host's PipeWire 1.6.12.

## Surround on the existing headset output

The 0.23.0 playback service asks the updated WirePlumber component for
an attachment receipt when starting a saved 5.1 or 7.1 layout. The
policy matches the headset by name and serial and checks the incoming
48 kHz stream's channel positions. The receipt confirms that the
requested graph is attached to a compatible stream. Without that proof,
the worker releases the tentative policy connection before starting
the normal multichannel export.

Updates travel through the active audio helper. The policy reads back the
curve on both ears before returning an acknowledgement for a matching
stream. Without an attachment, Update leaves the previously confirmed
revision active and asks the user to play a matching stream. The service
confirms the saved profile revision only when the policy reports both an
attachment and exact gain revision. A change
of playback format still uses Stop and Start.

The private service fixture starts an explicit multichannel stream
before Start EQ and waits for it to be linked to the selected sink. It
observes directional audio and verifies a live
+6 dB band change on the same stream and sink through the actual
service socket. Moving the stream to a second sink rejects a saved +9 dB
update and preserves the verified +6 dB curve when the original stream
returns. Stop preserves the stream and sink inventory. The
companion fixture starts with no compatible stream and verifies both
export layouts at a 2,048-frame quantum. Synthetic X11 and Wayland
fixtures verify the desktop's selected-output guidance. These checks
use generated audio and no physical devices.

The headset still advertises stereo. Automatic game format discovery
uses the existing **Logilux Headphones** output.
[Native policy and restart evidence](https://github.com/jonasthim/logilux/blob/9e7106b/docs/research/2026-12-11-spatial-playback-integration.md#processing-inside-the-application-stream)

```sh
cargo build --locked --release -p logilux-pipewire-dsp
LADSPA_PATH="$PWD/target/release" python3 tests/private_audio.py --out target/service-direct-surround --wireplumber-eq-leases -- cargo --config profile.test.package.logilux.opt-level=3 test --locked --no-default-features --test playback_service saved_surround_formats -- --ignored --test-threads=1
```

### Surround activity after a stream moves

The worker checks the attachment receipt for the selected sink, layout and
lease. A ready lease without an attached stream reports **Waiting for a
matching surround stream**. A temporarily missing or unconfirmed receipt
reports **Checking the surround connection…**. The user can save a profile
or stop playback in either state. When a matching stream returns, the page
shows the verified attachment and offers updates again.

The private 5.1 and 7.1 service fixture moves the original player to a
second output and verifies the waiting state through the Logilux service
socket. An update made while the stream is away preserves the last verified
revision. The same player returns and resumes the verified curve. A scripted status
helper also returns a missing receipt and times out on separate observations.
Both cases enter **Checking** and return to **Attached** with the same
player, verified gains and saved revision. Stop clears the activity report
and preserves the output inventory. A separate
export test verifies that the waiting status belongs to direct playback.
The X11 and Weston Wayland desktop fixture checks the waiting and checking
messages, Stop availability, and Update after the stream returns. During
repeated tests, the Pulse move sometimes returned success while the original
stream stayed linked to the headset. The fixture now checks the actual route
on the same stream before checking the policy receipt. If the route is
unchanged, it retries the move within two seconds. Physical listening and
broader player compatibility remain open.

### Recover after a WirePlumber restart

Separate private 5.1 and 7.1 cases start the actual Logilux service with
generated 48 kHz audio and the optimized release module. Each applies
6 dB to the 1 kHz band, then saves 9 dB without applying it. The fixture
replaces only WirePlumber, waits for new policy metadata and verifies
directional PCM with the original 6 dB gain. The same player, selected
output, confirmed profile revision and route inventory are retained.
The new curve can still be applied explicitly. Stop removes the processing
while the player stays on the selected output.

The Arch package workflow runs these cases in separate private sessions.
Physical playback after a policy restart remains open. With the published
0.54.0 DSP and the same generated 5.1 player, forcing the graph to
44.1 kHz or 96 kHz selected the virtual output. Direct surround at those
graph rates remains open.

### Moving during an EQ update

The fixture forwards the live EQ command to the native helper only after
the original 5.1 player has moved to the second output. Previously the helper
exited because WirePlumber could no longer verify the new gains, and the
service released the direct session.

When no compatible stream is attached and graph removal has finished,
WirePlumber now acknowledges the latest requested revision as ready. An
attached receipt still requires gain readback from the playing graph. If an
update receives a ready receipt for its own revision, the helper restores the
last verified gains and waits for the restoration receipt before deferring
the update. The helper uses its own attachment receipt and reserves 150 ms
for restoration within the service’s 600 ms update budget. An unconfirmed
restoration still reports a route failure.

The private test verified that the direct session kept the earlier saved
revision, then measured that curve after the same player returned. It
retried the saved update and verified the new gains on the existing session.
The test used generated audio and no physical devices.

### Recovering from a late surround helper

The service gives the direct surround helper a bounded trial before it starts
the multichannel export. If the helper has started but misses the readiness
deadline, the service closes the helper's input and waits for verified lease
release within the same overall startup deadline. A release failure stays
visible as an error. Cancellation and invalid replies keep their existing
error paths.

The helper verifies its lease before acknowledging startup. A second
PipeWire connection can briefly report that the same receipt is missing.
The service now continues checking within the existing attachment
deadline. It requires an attached receipt to use the regular output.
If the receipt stays missing, it verifies lease release before opening
the virtual output. The regression covers both a late attachment and a
missing receipt through the full trial.

`cargo test --locked --lib a_late_surround_helper_only_allows_fallback_after_clean_release`
uses an owned helper that waits for the service to close input without
acknowledging readiness. The original implementation failed to close it
gracefully. The regression checks successful release and a nonzero release
exit. It checks the helper and service boundary with synthetic data.

Both `saved_surround_formats` service tests also passed with generated audio
in a private PipeWire and WirePlumber session. The tests covered the direct
and exported 5.1 and 7.1 paths with the published 0.23.0 LADSPA module.

The private service suite also simulates a direct helper that starts and
withholds its readiness acknowledgement. The replacement helper records the
order of startup, clean exit on input closure and export startup. The
export then runs the real audio helper. Both 5.1 and 7.1 cases measure
directional PCM at the selected synthetic headset sink, reject a live
format change and verify that Stop restores the original output inventory.
The release workflow runs this case in the generated-audio suite.

### Verify with the packaged DSP

A local 7.1 comparison held the private servers, service test and generated
sources constant and changed only the LADSPA module. With the optimized
0.38.0 AppImage preview module, the 0.38 baseline passed three runs.
With a debug-built module the same baseline missed its directional PCM
threshold in one of three runs. Changing the
PulseAudio monitor request from 10 to 90 ms produced one pass in four runs at
each setting. Use the optimized module for the release's real-time playback
check. The comparison used generated PCM and zero hardware devices.

[Hosted 0.38 package preview](https://github.com/jonasthim/logilux/actions/runs/49115456052).


### Surround on other graph rates

At 44.1 and 96 kHz, the 0.54.0 LADSPA module refused instantiation even
when a supported surround stream already played through the selected
headset. PipeWire reported the rejected graph rate and Logilux created
its virtual surround output. The development module builds the binaural
filters at 44.1, 88.2 or 96 kHz during setup. The windowed-sinc conversion
preserves the filters' relative timing and gain. The 48 kHz path retains
the original filter coefficients and LFE response.

The filter-bank test measures peak magnitude error below 0.0001 at
400 Hz, 1.6 kHz, 6 kHz and 12 kHz across all 18 position and ear responses
after conversion. The energy center stays within 0.75 of a 48 kHz frame
after accounting for the same causal offset on every filter. LADSPA tests
also exercise both layouts and aliased audio buffers on each rate.

A generated 48 kHz replay through both optimized LADSPA modules matched
the published 0.54.0 PCM byte for byte in both layouts. On the test host,
the 96 kHz 7.1 renderer's 256-frame callback took 309 µs at the 95th
percentile. The replay measured the renderer on one CPU core.

Private PipeWire checks generated directional 5.1 and 7.1 audio on the
existing stereo output at 44.1, 48, 88.2 and 96 kHz. They verify the
applied 6 dB EQ change, the last confirmed curve after the player moves
away and back, and Stop with the channel route and defaults retained.
The generated 7.1 player requests a 44.1 kHz source independently of the
graph clock. The flat measurement starts after the service accepts the
direct graph so earlier unprocessed PCM cannot serve as the EQ reference.
Changing the graph clock while the direct 7.1 player and stereo recorder
were open exposed a verification problem. PipeWire resumed directional
audio at the new rate, and the 1 kHz band kept its applied 6 dB gain.
The converter stopped exposing the graph's controls through Props, so
Logilux continued showing **Waiting for a matching surround stream**.
Listening for the running state and polling the same parameters did not
restore the control readback in the test session.
[WirePlumber parameter API](https://pipewire.pages.freedesktop.org/wireplumber/scripting/lua_api/lua_proxies_api.html#pipewire-object).

The policy now reprograms the owned graph when the selected sink
negotiates a different rate. It confirms both ears' controls before
reporting the route attached. The generated test moves the same 7.1
stream through 48, 96, 44.1, 88.2 and back to 48 kHz. It measures the
previous 6 dB gain at each rate while a saved 9 dB draft stays pending,
then applies the saved curve through the same service. The player and
recorder keep their selected routes. A separate generated 5.1 check
passes through an unsupported 32 kHz clock, keeps the original routing,
and recovers the applied gains at 96, 44.1, 88.2 and 48 kHz.

Physical playback and higher graph rates remain open.

### Windows audio client under Wine

A generated WASAPI client queried the selected endpoint and played float32
PCM using Wine 11.23 on a private PipeWire 1.6.12 session. The regular
synthetic headset output reported two channels at 48 kHz. A strict shared-mode
request for 7.1 failed with `AUDCLNT_E_UNSUPPORTED_FORMAT`. With
`AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM`, Wine presented the explicitly requested
5.1 or 7.1 channels to PipeWire on that same endpoint. The 5.1 request used
the side pair (`0x60f`). Logilux's direct policy previously required the
rear pair, opened a virtual output and left the already playing side-channel
stream downmixed on the regular output.
[WASAPI format negotiation](https://learn.microsoft.com/en-us/windows/win32/api/audioclient/nf-audioclient-iaudioclient-isformatsupported).

The development policy accepts either full 5.1 mask and connects the observed
surround pair to the existing 5.1 binaural inputs. The same Wine probe then
confirmed the direct attachment and measured both test tones on both ears
of the regular headset output, with the nearer ear about 2.7 and 3.6 times
as strong for the two tones. The existing direct 7.1 layout also produced
directional PCM for all four surround channels. The native regression uses
an explicit side-channel stream, applies a gain change, and verifies that the
route, stream and last applied curve survive a move away and back.

In separate runs, the same WASAPI client discovered six or eight channels
on the intended **Logilux Headphones** export. Opening the advertised mix
format produced directional audio on the selected stereo sink in both cases.
These checks use synthetic endpoints and an isolated Wine prefix. Windows
games that choose their format from the advertised endpoint still need a
multichannel endpoint. Physical listening and individual game compatibility
remain open.

### Start before opening a player

The desktop can now start a direct surround lease on the regular output
before a player exists. When WirePlumber verifies the lease and reports
that it is ready, Headphones shows **Waiting for a matching surround stream**.
The policy verifies the new graph before Headphones reports attachment and
allows **Update EQ**. **Stop EQ** is available while waiting. The short
automatic attachment trial remains available to callers that omit a route
preference. **Use Logilux Headphones** starts the owned multichannel export
for clients that rely on the sink's advertised channels.

Private PipeWire tests use the same staged DSP module for both routes. The
direct test starts EQ on a synthetic headset, verifies the waiting state and
output inventory, then opens a stereo player on the same headset. The service
stays in the waiting state through another policy observation. A matching 5.1
or 7.1 player then delivers directional audio through the regular output.
The stereo player keeps its original stream and sink through surround
attachment, Stop and a switch to the export. The tests verify a
6 dB EQ change, return to the last verified curve after the player moves to
another output and back, and Stop with the original playback link intact.
The separate export case chooses **Logilux Headphones** while the policy is
loaded and verifies directional playback in both formats. The direct case also
switches to the export while its original player is still running and checks
that the player's link stays intact. The X11 and Weston Wayland desktop
fixtures verify both starts and the transition from waiting to attached.
No physical headset, application recording or user settings were used.

### Reconnect the headset during direct surround

With the original output waiting for 5.1 input, replacing it with a new
PipeWire node of the same name put playback into **Failed**. The helper
reported a disconnect and the service also treated its exit as unverified
cleanup. The helper now verifies that its scoped policy receipt clears
after the target disappears. The service reports the disconnect and returns
to **Stopped** when this verification succeeds.

The release fixture replaces the output once while waiting and once while
a 5.1 stream is attached. Both disconnects return to Stopped, reject a Start
using the removed node's serial and permit an explicit Start on the new
serial. It uses owned synthetic PipeWire outputs.

### Direct surround at 176.4 and 192 kHz

Both surround descriptors from the 0.56.0 package candidate refused
176.4 and 192 kHz. The development module accepts these rates and uses
the existing filter conversion and centered LFE path. The filter-bank
tests confirm magnitude and arrival time at both rates, and the module
tests include both layouts with aliased stereo buffers.

A private PipeWire session retained the same 7.1 player and output while
switching from 48 to 176.4, 192, 96, 44.1, 88.2 and back to 48 kHz. Each
negotiated rate measured directional audio and the previously applied
6 dB EQ band while a saved 9 dB draft stayed pending. The same service
then applied the new curve. Fixed-clock checks at both new rates also
verified direct 5.1 and 7.1 PCM, EQ and cleanup. The private sessions
preserved the audio defaults and used generated signals.

On the test host, the optimized 7.1 module at 192 kHz took 256 µs of
thread CPU time at the 99th percentile for 128-frame callbacks, within
the 667 µs block period. For 256 frames it took 516 µs within a 1,333 µs
period. These timings cover the renderer callback on one host. The
samples matched across 128- and 256-frame callbacks for both layouts
at both new rates. At 44.1, 48, 88.2 and 96 kHz, the replay produced
byte-identical PCM to the 0.56.0 package module. Physical listening
and individual game compatibility remain open.

### Two 7.1 players on the same output

Two mpv 0.42 players sent independent generated 7.1 signals to the same
synthetic headset in PipeWire 1.6.12 and WirePlumber 0.5.21. The 0.56.0
package candidate's DSP passed at 48 kHz. A [follow-up build](https://github.com/jonasthim/logilux/pull/317)
passed at 192 kHz and during a switch from 48 to 176.4, 192 and back to
48 kHz. The live test checked the negotiated sink clocks.

Both players preserved their stream identities, original output and
applied 6 dB EQ while a saved 9 dB draft stayed pending across the clock
changes. Restarting the private WirePlumber process created a new policy
object, and both players recovered the 6 dB response on the same streams.
Comparing 6 dB with flat yielded amplitude ratios of 1.995 and 1.970
at the two players' distinct test frequencies. One player
moved to a second output while the other kept its directional signal
on the headset. Returning the first restored both signals. Stop left
both streams on the original output and the audio defaults stayed
the same. The tests used explicit multichannel playback with generated
signals and no physical devices.
