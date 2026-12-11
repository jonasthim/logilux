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
devices. The 5.1 and 7.1 modes still need a user-selectable multichannel
output because the associated headset exposes stereo. The existing virtual
playback service cases and the direct stereo EQ service case also passed on
the host's PipeWire 1.6.12.

## Processing on the existing output

Two LADSPA descriptors feed the same Rust renderer as the monitor route.
The callback test matched the original stereo PCM byte for byte with
irregular blocks and aliased input and output buffers. The PipeWire graph
accounts for the converter's channel sorting, which places side
channels before rear channels for 7.1.
[PipeWire converter](https://github.com/PipeWire/pipewire/blob/1.6.12/spa/plugins/audioconvert/audioconvert.c)

In private PipeWire 1.6.12 and WirePlumber 0.5.21 sessions, a synthetic
application sent explicit 5.1 and 7.1 streams to a stereo ALSA file sink
with the filter attached. The captured stereo levels matched the
frequency responses of the bundled taps and the LFE filter to within
0.0005 at each ear for each input channel. The sink kept its ID, serial
and advertised layout through activation and restoration of its original
stereo input ports. The server kept its default devices and exposed no
hardware. The file sink uses an ALSA null PCM.
[ALSA PCM plugins](https://www.alsa-project.org/alsa-doc/alsa-lib/pcm_plugins.html)

```sh
cargo build --locked --release -p logilux-pipewire-dsp --example surround_graph
cargo build --locked --release -p logilux-pipewire-dsp
python3 tests/in_place_surround.py --graph target/release/examples/surround_graph --module-dir target/release
```

Changing the input port layout allowed an application with an explicit
channel map to send multichannel audio. PulseAudio still reported the
device's original stereo map. The adapter forwards native formats from its
underlying ALSA node, and the PulseAudio compatibility server uses those
formats for device discovery. Production surround still uses the
multichannel export until automatic format negotiation and reversible
handoff on supported devices are verified.
[PipeWire adapter](https://github.com/PipeWire/pipewire/blob/1.6.12/spa/plugins/audioconvert/audioadapter.c)
[PulseAudio compatibility server](https://github.com/PipeWire/pipewire/blob/1.6.12/src/modules/module-protocol-pulse/collect.c)

## Discovering surround under the existing headset name

A second private experiment used WirePlumber 0.5.21 and PipeWire 1.6.12.
The stock separate-node policy hid the synthetic stereo sink and exposed
a filter-chain sink with 5.1 or 7.1. PulseAudio reported one output for
the headset, plus the unrelated baseline sink. A client chose its channel
count and order from the advertised map, and the captured stereo levels
matched the independent reference within 0.0005 at each ear. The private
session exposed no hardware and kept both defaults.
[WirePlumber software DSP policy](https://pipewire.pages.freedesktop.org/wireplumber/policies/software_dsp.html)
[PipeWire filter chain](https://docs.pipewire.org/page_module_filter_chain.html)

Giving both nodes the original headset name preserved application discovery,
but a PulseAudio playback request using that name initially linked to the
hidden stereo node. The same-name prototype fixed this by binding the
filter chain to the stereo sink's exact serial and using WirePlumber's
smart filter rule to route an application's selection through the
multichannel frontend. Both layouts then passed the level check through the
original name. The frontend and stereo follower still had different object
serials. [WirePlumber smart filters](https://pipewire.pages.freedesktop.org/wireplumber/policies/smart_filters.html)

With the same policy left installed, enumerating existing PipeWire nodes
when the policy loads reconstructs the filter around the surviving stereo
sink. The restart fixture kills the private WirePlumber process while a
PulseAudio client is streaming. It requires the same sink-input index to
link to the new frontend under the original name, then measures at least
another half-second of written stereo PCM. Both layouts passed the
per-channel level checks before and after the restart. This verifies
recovery after interruption. [WirePlumber object manager](https://pipewire.pages.freedesktop.org/wireplumber/scripting/lua_api/lua_object_manager_api.html)

```sh
python3 tests/in_place_surround.py --graph target/release/examples/surround_graph --module-dir target/release --restart-policy
```

Killing the policy owner and restarting WirePlumber without the filter
brought the original stereo device back for new clients. In both layouts
the selected playback stream stayed connected to the PulseAudio server but
had no sink after five seconds. The replacement session manager picked the
stereo device and failed to activate its links. Allowing links to the hidden
node without exposing it produced the same result. This prototype remains
outside the shipped route.

The restart fixture also tests clean Stop. It restores the private player's
known access before unloading the filter and checks that the original
stereo device takes the same live stream. The captured stereo mix settles to
the default PipeWire downmix. Per-channel levels for both layouts matched a
fresh stream played directly to the same stereo PCM within 0.0005. An
aligned comparison also required the two stereo waveforms to match within
0.0005 RMS of full scale, using a single frame shift for both ears. Sampling
in the first half-second had measured the remaining surround output in the
buffer. The clean-stop comparison waits for 1.5 seconds of captured audio
after the request. Production Stop still needs to preserve client-specific
device access. Physical game and headset verification remain open.

### Keeping the same surround endpoint across policy restart

The private runner also loads the filter chain in a separate PipeWire
client. WirePlumber handles routing and leaves the filter client access to
the exact stereo follower. When surround starts, a live stereo stream
follows the same default headset name to the new endpoint and continues
delivering PCM. A new PulseAudio client discovers the 5.1 or 7.1 channel map
from its default output.

The test kills and restarts WirePlumber while multichannel audio is playing.
It checks the same surround endpoint index and serial and the same playback
stream index. After the default resolves and audio resumes, the per-channel
levels must match the independent binaural reference. Killing the separate
filter client restores the original stereo endpoint and confirms that the
live stream's waveform matches a fresh direct downmix. These are isolated
tests on PipeWire 1.6.12 and WirePlumber 0.5.21.

In the restart trace, stock policy briefly moved the default-following
stream to the unrelated stereo output before restoring the configured
default. Some runs stayed silent after the stream returned to the
surround endpoint. The fixture uses the saved headset choice during that
startup gap if the exact surround endpoint is still present. Explicit
targets and the restored default take precedence when available.

The fixture restores access for its known unrestricted playback client.
Product integration still needs reversible device visibility for real
client policies, including restricted apps, followed by physical listening
and game checks.

```sh
python3 tests/in_place_surround.py --graph target/release/examples/surround_graph --module-dir target/release --external-owner
```

### Preserving device visibility for different clients

The private visibility fixture reads native PipeWire permission rows by
client serial. The raw rows distinguish an explicit object mask from
inheritance, which the formatted `pw-cli get-permissions` output cannot
always show. A simulated client with read and execute access recovered
that exact mask after temporary hiding. A previously denied client and
a client using inherited permissions stayed unchanged. When the fixture
set a different object mask while visibility was held, cleanup preserved
the new mask. A separate unrouted test sink initially inherited visibility
for the client denied access to the original sink. Applying the existing
per-client restrictions to that new sink produced matching effective
permissions without widening its grants. The private server kept its
defaults and exposed no hardware.
[PipeWire client permissions](https://docs.pipewire.org/group__pw__client.html)

The permission rows alone cannot identify a second writer that stores the
same mask. Desktop integration still needs restoration of inherited entries
and a way to apply the policy before a new endpoint becomes usable. The
fixture leaves the test sink unrouted while it checks those restrictions.

The private `logilux-audio` helper stages the actual 5.1 and 7.1 graphs in
its own PipeWire context. It verifies the original sink's name and serial
before loading the graph. The staged sink advertises the requested layout
and its playback node has no links while the fixture checks client
access. The fixture requests activation from a Rust owner after those
checks. The owner waits for the matching helper's versioned readiness
reply, sends the activation byte and waits for a separate, bounded
activation acknowledgement. The helper verifies the renderer's owning
process, the original sink serial
and exact FL and FR port identities before creating its own stereo links.
It acknowledges activation after both links become active. Generated
audio captured on the original monitor matches the binaural reference
for both layouts.

The helper rejects a renderer with a pre-existing link and shuts down
if an active link disappears. Releasing the Rust owner before or after
activation removes the staged graph. Forcibly terminating the owner also
removes the links and graph. Requests outside the fixture,
with an unknown sink serial or with a stereo layout fail before staging.
Desktop authorization and rollback for client visibility changes remain
separate from this routing proof.
[PipeWire link ownership](https://docs.pipewire.org/page_module_link_factory.html)

```sh
cargo build --locked --release -p logilux-pipewire-dsp
cargo build --locked --no-default-features --bin logilux-audio --example pipewire_permission_snapshot --example pipewire_policy_client --example staged_surround_owner
LADSPA_PATH="$PWD/target/release" python3 tests/private_audio.py --out target/surround-visibility -- python3 tests/surround_visibility.py target/debug/examples/pipewire_permission_snapshot target/debug/examples/pipewire_policy_client target/debug/logilux-audio target/debug/examples/staged_surround_owner
```

## Smart filter with the original output left visible

A private PipeWire 1.6.12 and WirePlumber 0.5.21 session kept the stereo
sink visible throughout. Its smart filter uses the `Audio/Sink/Filter`
media class and targets the exact stereo sink serial. The fixture leaves
client permissions intact. A native PipeWire player selected the original
name for explicit 5.1 playback and followed the configured default for
explicit 7.1 PCM. In both tests the same stream reattached after a
WirePlumber restart. The level at each ear for each input channel matched
the reference within 0.0005 before and after the restart. Stop returned
the stream to the original sink. Its stereo waveform matched a fresh
direct stream within 0.0005 RMS after phase alignment. The server kept
the sink IDs, serials, stereo advertisement and selected defaults.
The fixture captured only generated tones.

The PulseAudio test client established active links to this filter but
produced silent PCM. The compatibility server reported the linked stream
without an associated PulseAudio sink. That result leaves automatic
channel discovery and PulseAudio compatibility open for this design.
The shipped surround export continues to serve both client types.
[WirePlumber smart filters](https://pipewire.pages.freedesktop.org/wireplumber/policies/smart_filters.html)
· [PipeWire Pulse playback reply](https://github.com/PipeWire/pipewire/blob/1.6.12/src/modules/module-protocol-pulse/pulse-server.c)

```sh
python3 tests/in_place_surround.py --graph target/release/examples/surround_graph --module-dir target/release --transparent-policy
```

## Processing inside the application stream

A second prototype attaches the Logilux graph to an application's existing
PipeWire playback adapter. The fixture checks the live output link against
the selected stereo sink's serial. It also checks the stream's negotiated
48 kHz PCM channel positions before applying the 5.1 or 7.1 graph.
The application still sees and connects to the same stereo sink through
PulseAudio, with no intermediary sink and no permission changes.

The private PipeWire 1.6.12 and WirePlumber 0.5.21 sessions started the
effect on an already-playing PulseAudio stream. Both layouts matched the
binaural reference within 0.0005 for each channel at each ear. Moving the
same stream to a second stereo sink restored its direct mix. Moving it
back restored the effect. Stop restored the direct mix on the original
sink. A stereo stream stayed dry when the surround policy was enabled.
Both device selections, the device list and defaults stayed stable except
for the explicit stream moves. The test read only its generated PCM.

The Rust graph applies the playback EQ after the binaural mix, with
independent history for each ear. Both layouts loaded the same +6 dB,
1 kHz band. The measured output matched the combined binaural and
equalizer response at every fixture tone. The owning native helper then
requested a flat curve and verified the controls on both ears. The same
stream stayed connected and its output matched the flat-EQ binaural
response. An out-of-range update left that response intact.

The helper sends each curve revision on its own PipeWire connection.
WirePlumber verifies the values on matching streams before acknowledging
the update. When playback moves to another output, the helper can store
the desired curve for the next attachment. The unrelated output keeps
its direct mix. Tests measured the new curve when the same stream
returned to the selected sink and after a WirePlumber restart. Stop or
owner exit releases both the graph and the desired revision.

PulseAudio still advertises the sink as stereo. Applications must send
the multichannel format explicitly. Automatic game format discovery and
desktop service integration remain open for this route.

The installed WirePlumber component provides the same lease to the native
`logilux-audio` helper. It matches the sink name and serial, accepts a
single owner and acknowledges that helper's unique request on the policy
metadata. The policy records the stream serial and graph instance with
the PipeWire session cookie before attaching. On restart it checks whether
the connected owner's graph survived. If the stream was reconfigured,
the policy restores the saved graph when the stream has a compatible
format on the selected output. The helper confirms policy cleanup on
normal Stop. Killing the helper closes the controlling connection and
also releases the effect.

The internal status command distinguishes a ready lease from an attached
surround graph. Policy reports attachment only after reading back the
graph on a compatible stream connected to the selected sink. The helper
checks the request, graph, channel layout and sink identities in that
report. Each owning connection also supplies a fresh challenge so repeating a
request cannot satisfy a second helper's startup. A stereo stream
leaves the lease ready. Moving the surround stream off the selected sink
returns it to ready, and returning the stream restores attachment.
Stop and owner loss clear the status. The independent PCM measurements
verify that the reported attachments actually process generated audio.

The private runner exercises the packaged policy and helper with generated
PCM and two synthetic outputs. The playback worker now checks direct
attachment when starting a saved 5.1 or 7.1 profile. It uses the same
stereo headset route when the policy verifies a compatible playing stream.
Without that proof it releases the trial lease before starting the existing
virtual output. That output retains its multichannel advertisement for apps
that select a format from device capabilities. The worker reserves time for
fallback within the service's existing Start deadline.

```sh
cargo build --locked --no-default-features --bin logilux-audio
python3 tests/in_place_surround.py --graph target/release/examples/surround_graph --module-dir target/release --surround-helper target/debug/logilux-audio --stream-policy
```

The service test starts the matching stream before Start, then verifies
the existing output, a saved-revision EQ change and Stop through the private
socket. It checks generated audio, the same stream identity and unchanged
sink inventory for both layouts. The companion test starts with no compatible
stream and measures both virtual-route layouts at a 2,048-frame quantum.

```sh
LADSPA_PATH="$PWD/target/release" python3 tests/private_audio.py --out target/service-direct-surround --wireplumber-eq-leases -- cargo --config profile.test.package.logilux.opt-level=3 test --locked --no-default-features --test playback_service saved_surround_formats -- --ignored --test-threads=1
```
