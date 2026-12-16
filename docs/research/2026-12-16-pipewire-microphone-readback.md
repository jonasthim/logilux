# Microphone control readback on older PipeWire releases

In a disposable Ubuntu 26.04 container, the 0.56.0 public Debian package
and the 0.57.0 preview package both timed out while starting direct
microphone effects on PipeWire 1.6.2 and WirePlumber 0.5.13.

The private fixture measured the 305 and 445 Hz Robot sidebands on the
original input while Start was still pending. WirePlumber had registered
the effects and set the graph on the running source. The source returned
its ordinary mixer parameters without the effect controls Logilux requires
to confirm a direct start.

PipeWire 1.6.9 includes the upstream change that replaces the fixed
enumeration buffer. Its predecessor can omit the entire parameter record
when the graph controls exceed the available space.
[PipeWire Props buffer change](https://github.com/PipeWire/pipewire/commit/6e1394b6419b4e7e37c311cc6d0471ff4b5c492e).

Replacing only the audio converter with its PipeWire 1.6.12 counterpart
inside the disposable guest restored control readback. The same guest
could then install the public 0.56.0 Debian package and upgrade to the
0.57.0 preview through the real package manager. Eight simultaneous
clients reconnected after idle replacement. During an active upgrade the
old service retained the same recorder and effects until explicit Stop.
The replacement restored processing on that recorder.

Logilux now checks the connected server's version before it attempts a
direct microphone lease. Older PipeWire builds use the existing virtual
capture path, while newer builds retain control readback on the original
source. The check applies to the microphone graph. Stereo equalizer and
surround probing use their existing checks.

With the patched helper in the installed 0.57.0 preview package, the stock
PipeWire 1.6.2 guest preserved the original source and exposed **Logilux
Microphone**. A recording from that input measured both Robot sidebands.
The session kept the input and output defaults and removed its virtual
endpoint on Stop. A separate private PipeWire 1.6.12 check retained the
original recording stream, confirmed the meter against captured audio,
recovered processing through a WirePlumber restart and returned to dry
capture on Stop.

The compiled service test reads the private PipeWire server version when the
component is absent. A supported server prompts the user to load the
component. Older servers continue to display the virtual input instructions
without recommending a component reload. One test binary passed this check
on private Ubuntu 22.04, Ubuntu 26.04 and Arch audio stacks.

## DSP activation and removal on stock PipeWire 1.6.2

The regular microphone graph can process audio on the stock Ubuntu 26.04
server before Logilux can verify the route. An isolated fixture applied Robot,
raised its output by 6 dB, then removed the effect while one recorder stayed
on the same generated input. The 305 Hz sideband measured 1350 before the gain
update and 2693 after it. Removing the effect restored the dry 375 Hz tone.
The recorder, selected input, device list and defaults stayed the same.

The 1.6.2 server returned none of the 67 configured voice controls in `Props`.
The 1.6.12 comparison returned them all. Both continued to list all 67 names
in `PropInfo` after removal, even when the recorder was dry again. Filter graph
metadata therefore gives insufficient evidence for either the applied values
or the end of processing on the older stack.
[PipeWire filter graph control metadata](https://github.com/PipeWire/pipewire/blob/1.6.2/spa/plugins/filter-graph/filter-graph.c) ·
[PipeWire adapter enumeration](https://github.com/PipeWire/pipewire/blob/1.6.2/spa/plugins/audioconvert/audioconvert.c).

The prototype DSP reports the exact floating-point values it accepted at
activation through a versioned, graph-scoped meter mapping. The prototype
clears that record when the latest plugin instance is released. An older
instance cannot clear the newer instance's report. The generated AUX0 fixture
verified all 67 values after Start and after the gain change and observed the
record cleared after graph removal on both 1.6.2 and 1.6.12. This used
explicit writes in a private graph without system devices.

## Service verification and package handoff

The development helper on supported servers compares the DSP activation with
PipeWire's confirmed values when the DSP supplies a report. A contradictory
report keeps the action unconfirmed. Stop checks the lease retirement and
reference to the active graph before releasing it. The DSP keeps that reference
in PipeWire's process, where it stays visible after the app's meter server
closes. The private stock 1.6.2 graph continued processing in that case and
withdrew the reference when the graph was removed.

The original level mapping stays available separately from the activation
report. In a private running PipeWire session with the public 0.56.0 DSP,
eight clients reconnected after idle replacement. During an active upgrade the
old service kept the recorder and Robot until explicit Stop. The new service
reused the same recorder and original microphone with the older module. The
same handoff passed with the new DSP already present during both service
lifetimes. The separate 1.6.12 checks exercised changes in the running graph
clock, WirePlumber restart and recovery after an unsupported rate. A separate
recovery fixture kept an old graph's record while its PipeWire core remained
alive and cleared it after that core exited.

The strict control format requires an activation report before applying
effects. When the fixture requested reactivation after the meter server had
closed, the output returned to dry audio and the previous activation was
released. The fixture uses explicit graph writes.

To reproduce, build the DSP workspace member and run its `verification_graphs`
example with the module path and `--with-control-order` to generate the
fixture input. Run `tests/microphone_activation_receipt.py` through
`tests/private_audio.py` with the built DSP directory in `LADSPA_PATH` and
`--observe-activation` on the fixture. Use `--no-expect-props` on the stock
1.6.2 server and `--expect-props` on 1.6.12.

## Selecting the regular input on older servers

The development helper can use DSP readback on PipeWire 1.6.0–1.6.8 when the
loaded WirePlumber component advertises the activation-report format. Start
and live updates require a complete report from the active DSP. Stop requires
the policy to retire the lease and the DSP to release the graph. The cleanup
record preserves the verification mode for service restarts.
On those servers the app offers component setup if the activation marker
is missing. This also covers a previous component left running after a
package update. Pre-1.6 servers keep the virtual route instructions.
The stock 1.6.2 service reported setup when the component was absent. The
same helper reported setup with the 0.58.0 policy loaded and preserved the
selected source. The 1.6.12 late-load fixture preserved the existing recorder
and rejected duplicate owners with the new activation marker present.

On stock Ubuntu 26.04 with PipeWire 1.6.2, the native helper retained the
same recording stream. Robot produced 305 and 445 Hz sidebands at about 1350
units of 16-bit PCM amplitude. The verified 6 dB update raised both to about
2693. Stop restored the dry 375 Hz carrier and removed the activation.
The same helper rejected Start without an activation-report server.

The full service used the same original input and recording stream through
live profile updates, forced graph-rate changes and a WirePlumber restart.
The meter agreed with the recorded peak, and Stop returned that recording
to dry audio. A run with the public 0.57.0 DSP instead verified that the trial
lease and its cleanup record cleared before the virtual route was reported.
The original recorder stayed dry, the virtual recorder heard Robot, and
Stop removed the virtual endpoint. Both runs preserved the system defaults.
These checks use generated PCM and staged package components in a private
session. Physical microphone acceptance is still open.

To retest the helper, run the activation fixture with `--lease-helper` and
`--no-expect-props` through `tests/private_audio.py` with the new
WirePlumber component. For service acceptance, run
`tests/microphone_graph_recovery.py` with the staged Logilux executable and
`--expect-wireplumber-restart` on the private runner. Pass
`--expect-dsp-readback` to the graph fixture to verify that the service used
the DSP report. The Ubuntu 26.04 package job uses this check. With the older
DSP installed, run the graph fixture with `--expect-virtual`.

A local run of the package job started from a clean Ubuntu 26.04 container
and installed a staged Debian package with the candidate executables, DSP
and policy. The lease recorded DSP readback, both graph-rate scenarios passed,
and package removal removed the helper, DSP and policy. A separate 1.6.12
run verified that the same check rejects a lease using PipeWire properties.

## Recover a missed retirement notification

Under contention on stock Ubuntu 26.04, WirePlumber 0.5.13 removed a direct
microphone lease and stored the right retirement receipt. The PipeWire 1.6.2
helper and an independent metadata subscriber missed the notification. A
subsequent Stop could time out even after WirePlumber confirmed the lease had
ended. PipeWire 1.6.2 can suppress delivery while a metadata subscription is
pending, including when a disconnected subscriber leaves pending state.
[PipeWire 1.6.2 metadata implementation](https://github.com/PipeWire/pipewire/blob/1.6.2/src/modules/module-metadata/metadata.c#L38-L54)
· [PipeWire 1.6.12 disconnect cleanup](https://github.com/PipeWire/pipewire/blob/1.6.12/src/modules/module-metadata/metadata.c#L97-L115).

The helper refreshes its subscription within the existing deadline. A new
subscription reads the stored receipt on the original PipeWire core. The
receipt must still match the request token and graph, and DSP activation must
still end before cleanup succeeds. The native package check now inspects the
Stop response before trying to start again and prints private audio logs on
failure.

A deterministic test on the private PipeWire server disables the first
listener, stores a receipt and invokes the real retirement verifier. The
verifier rereads the matching receipt before its deadline. Absent and
mismatched receipts hit the same deadline without confirming retirement.
The original helper timed out with the matching receipt stored in the test.
The candidate passed on Ubuntu 26.04 and CachyOS. The compiled in-place
audio gate runs this case with WirePlumber.

The candidate helper passed the full forced and unforced graph-rate checks,
including WirePlumber restart. Under contention, 91 of 96 focused runs
reached Stop and all 91 reported retirement. Three complete runs restored dry
recording after the independent subscriber saw no receipt update. Five runs
failed during startup, and one dry-signal check missed its threshold after
Stop succeeded. Those results leave startup and signal timing under load open.

## Chrome call on the regular microphone

Chrome for Testing 156.0.8078.4 opened the default microphone before
Logilux started processing. The container used stock Ubuntu 26.04 with
PipeWire 1.6.2 and a staged package carrying the development binaries
and component. The service recorded DSP readback on every verified lease.

Both ends of the local WebRTC loopback stayed connected. The call retained
its input device, PulseAudio recording stream, received track and Opus
stream while Logilux applied Giant, Chipmunk, Robot and Radio, returned to
Off, and stopped. The receiving peer measured the expected pitch changes
and Radio attenuation. With Robot active, a WirePlumber restart retired
the initial effects lease. The replacement recovered the 305 and 445 Hz
sidebands on the same call. Their normalized amplitudes were about 0.041
before the restart and 0.040 after it. Stop restored the dry 375 Hz carrier
to within 0.1% of its initial amplitude.

The test kept the endpoint list and defaults unchanged and used generated
audio in a network-isolated container without hardware monitors. The
measurements confirm recovery after the restart. Physical speech,
the length of the restart gap and conferencing service acceptance remain
open.

The checksum-verified Debian preview repeated this test through the normal
installed binaries and WirePlumber component. The first run stopped when
`pw-dump` timed out during the policy restart. The repeat checked the
service lease record and measured the received audio. It verified a
replacement DSP lease, both Robot sidebands and the original Opus stream.
[Hosted package preview](https://github.com/jonasthim/logilux/actions/runs/49692547703).
