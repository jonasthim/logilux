# Logilux processing on existing PipeWire devices

The developer LADSPA module uses the same Rust `VoiceStream` and
`Equalizer` as the current service. The microphone descriptor processes
mono float PCM at 48 kHz. A versioned port layout carries the saved voice
configuration, including all Blue VO!CE and character parameters. The EQ
descriptor handles one channel per instance, so the PipeWire graph can
apply the same curve to each playback channel.
[PipeWire filter-chain interface](https://docs.pipewire.org/page_module_filter_chain.html)
· [LADSPA ABI](https://github.com/swh/ladspa/blob/master/ladspa.h)

Voice and EQ tests compared the module output against the existing
processors, including split buffers, aliased ports, a Blue VO!CE preset
and pitch processing. Separate tests verified the control layout against
all bundled presets and tested invalid inputs.

On a private PipeWire 1.6.12 and WirePlumber 0.5.19 session, the optimized module
applied a 6 dB Blue VO!CE limiter boost to a generated microphone signal
and a 6 dB band at 1 kHz to an existing playback stream. RMS amplitude
increased by 1.99× on playback and 1.99× on capture. Removing the graphs restored the
baseline. The original source, playback route, endpoint IDs, device list
and defaults remained intact. The proof used zero physical devices.

The lifecycle follow-up let WirePlumber assign and track its graph slots
through conditional rules. The two test rules for each target were triggered
by Rust clients whose connections carried a rule name and created no audio
nodes. An independent half-gain effect was active before the Logilux effect
started. Logilux doubled the measured level relative to that effect alone.
Disconnecting the Logilux client restored the half-gain level, and disconnecting
the other client restored the original level. The same recording and playback
streams remained active throughout. The original targets, PulseAudio device list
and session defaults stayed stable. The fixture used WirePlumber 0.5.19's
`node.filter-graph.rules` and matched a client property in its rule condition.
[WirePlumber 0.5.19 rule implementation](https://github.com/PipeWire/wireplumber/blob/0.5.19/lib/wp/dynamic-rules.c)

Current releases still offer **Logilux Microphone** and **Logilux Headphones**.
The first lifecycle fixture used static rules for synthetic targets and fixed
DSP settings when attaching a graph.

For playback, a follow-up measured PCM leaving a synthetic PipeWire sink
while a second sink played the same tone. The policy attached the EQ to
that sink. With the stream still running, a gain edit changed the measured
level from Flat to the 6 dB boost. An out-of-range gain left the last valid
curve active. The second sink retained its original level and both default
devices stayed the same. PipeWire exposes the namespaced EQ control through
the node's Props. The plugin and the existing playback route crossfade
between curves over 20 ms using the same Rust processor. This fixture uses
a fixed policy for synthetic nodes.
[PipeWire filter graph control implementation](https://github.com/PipeWire/pipewire/blob/1.6.12/spa/plugins/filter-graph/filter-graph.c)

The Rust audio helper can now update an existing Logilux EQ graph through
its native PipeWire node proxy. It matches the sink's name, class and object
serial and checks the graph's unique identifier before writing. Success requires
readback of all ten gains. The private test exercised a wrong live sink,
a different graph identifier, and a recreated sink with the previous name
and a new serial. It also checked the selected and independent outputs
through the full edit and restore cycle.
The optimized helper passed on WirePlumber 0.5.19. The Ubuntu 22.04 build of
the helper also passed the same test under WirePlumber 0.5.21 on Arch.

The playback helper can now request an EQ graph for one current sink. It
holds a PipeWire client connection for the life of that graph. A WirePlumber
extension gives these requests to the existing filter-graph rule allocator.
That allocator also tracks the user's independent effects. The request names
only the sink and Logilux graph instance. The extension selects the installed
LADSPA module, and the helper reads back the initial curve before confirming
Start. Closing the owner pipe or killing the helper removes its rule.

The private fixture exercised duplicate Start, clean Stop, restart, helper
termination and loss of the selected sink. Playback continued through
Start, Stop and termination. The other sink kept its level and the independent
effect retained its gain. The optimized helper passed on WirePlumber 0.5.19
and the Ubuntu 22.04 build passed on WirePlumber 0.5.21 under Arch. The fixture
loads the extension alongside the
distribution's policy inside a temporary WirePlumber data directory. Desktop
installation of the policy, recovery across a WirePlumber restart, and
physical headset acceptance remain open.
[WirePlumber rule allocator](https://github.com/PipeWire/wireplumber/blob/0.5.19/src/scripts/node/filter-graph.lua)

The service selects the in-place helper for stereo when WirePlumber
advertises the compatible policy. In the private service test it started EQ
with no playing client, applied a newer saved gain after the sink suspended,
stopped and restarted on the same sink, and stopped when the owner profile
was deleted. The list of sinks stayed unchanged. A temporary silent stream
negotiates the adapter when necessary so the helper can verify the controls.
The usual virtual route remains available on systems without the policy and
for surround playback. A second private service run verified the virtual
route with an independent running microphone and profile-owner cleanup.
The native X11 and Wayland fixtures both exercised Start and Stop and
checked the selected-output status on the Headphones page.

The native packages now stage a separate Logilux WirePlumber component.
It uses the usual configuration and script search paths and does not
replace a distribution script. On PipeWire 1.6 it uses a negative graph
order derived from the lease identifier. WirePlumber's existing filter
allocator uses nonnegative orders. The component records the PipeWire
cookie and exact sink identity before attaching. A policy restart in the
same PipeWire session clears those recorded graphs before accepting
new leases. That test used a retained playback stream and verified that an
independent graph on the same sink, the defaults and the device list survived.
[WirePlumber configuration locations](https://pipewire.pages.freedesktop.org/wireplumber/daemon/locations.html)

The service also stopped and restarted EQ after the sink suspended. The
package fixture checked both DEB and RPM payloads and staged the generated
AUR recipe. In the Arch test container, the component loaded from its
normal installation paths and the restart check passed with the default
LADSPA search path.

The candidate packaging puts the Rust module in the default LADSPA search
path with Debian, RPM and AUR. AppImage and the portable archive carry it in
their payloads. An already-running PipeWire server needs a module installation
in its configured LADSPA search path, so simply opening a portable build
still uses the current virtual audio routes.
[PipeWire module loader](https://github.com/PipeWire/pipewire/blob/1.6.12/spa/plugins/filter-graph/plugin_ladspa.c)

An Ubuntu 22.04 build supplied one module to all five payloads. Ubuntu
unpacked and removed the DEB and Fedora installed and removed the RPM. In
both cases an ordinary user loaded the packaged LADSPA entry point and the
library matched the AppDir checksum. Selective extraction from the built
AppImage and extraction from the portable archive matched the same checksum.
The AUR recipe built, installed and removed a native package on Arch. In that
container, PipeWire 1.6.12 loaded the installed module from `/usr/lib/ladspa`
without a `LADSPA_PATH` override. The retained microphone and playback streams
passed the conditional-rule test with WirePlumber 0.5.21, with the original
device list and defaults restored and zero physical devices involved.

The current proof covers microphone processing and playback EQ. Binaural
surround, desktop version matrix testing and physical PRO X 2 acceptance are
open.

The service attaches saved microphone effects to the exact PipeWire source
when a compatible 48 kHz input and Logilux policy are present. The helper
uses the original source's channel layout and waits for capture negotiation
when the input is idle. It discards the temporary negotiation stream's PCM.
The active graph holds the full versioned Rust DSP configuration. Restart
replaces that graph at its existing order and checks all control values so
the app can keep its capture connection.

The private generated-signal test retained one recorder and the same source
list. Blue VO!CE's limiter boost nearly doubled the captured RMS from
baseline. Restart with the boost removed returned it to baseline. Invalid
graph identity was rejected. Stop, helper termination and a replacement
WirePlumber process released the effect without changing session defaults.
The service test verified Start, saved profile Restart, rejection of a
missing input and cleanup when deleting the controlling profile. The
virtual-source path still passes its saved-profile Restart and rejection
test. Native applications see the current input and its existing channel
count. In-place metering and physical headset acceptance remain open.

Read-only inspection identified the physical PRO X 2 receiver's running
PipeWire source as a 48 kHz one-channel AUX0 adapter. The same generated
capture test passed on an AUX0 fixture, including gain changes and cleanup.
The physical check used the reported format and adapter properties.

## Playback EQ on a lower-rate graph

The published 0.36.0 AppImage helper and DSP lost the 1 kHz boost when the
private playback graph went from 44.1 kHz to 32 kHz. A curve update timed out
at 32 kHz. Returning to 48 kHz kept the output dry while the effects helper
was still running. The stream, selected sink and defaults stayed the same.

The updated stereo equalizer supports sample rates from 8 to 192 kHz.
It applies bands with centres below half the sample rate and keeps the
settings for higher bands available when the rate rises. Unit tests cover
8, 16 and 32 kHz. A private PipeWire test verified a 1.995× RMS gain through
48, 96, 44.1 and 32 kHz, and when returning to 48 kHz. Curve updates were
verified at every rate. Stop restored the dry signal.

The package audio fixture also verified 48→32→48 kHz on a pipe sink with a
separate effect still attached. It kept the playback stream, sink identity,
device list and defaults, and produced the original curve after the rate
returned. The tests used generated PCM and private endpoints. Physical
playback across graph rate changes remains open.

## Recover after a WirePlumber restart

The earlier stereo service marked playback as Failed when the WirePlumber
policy disappeared. An isolated restart reproduced the failure with the
original PipeWire output still present.

The worker now reaps the ended helper, checks the exact output identity and
tries a fresh stereo EQ lease for up to four seconds. The helper verifies the
last applied curve before playback status returns to Running. Saved edits
that had not been applied stay pending. Stop cancels recovery. A replacement
output needs an explicit start.

The private service test keeps a player connected, applies +6 dB at 1 kHz
and saves a separate +9 dB edit. The Update request races a restart and fails
before the original helper reports the interruption. The service gives that
helper up to 250 ms to report the loss, then restores the last confirmed
+6 dB curve. The test verifies a fresh lease, the original output and
player identities, and the endpoint list and defaults. Stop releases the
EQ lease. During recovery, a foreground profile change cancels obsolete
linked EQ updates. The fixture uses generated audio and no physical hardware.

## Portable archive installation

The archive installer stages the bundled module and the same WirePlumber
component as the native packages under the user's prefix. A single
`environment.d` link adds the payload to the next systemd user session's
existing search paths. An upgrade publishes a complete replacement
directory, and removal only clears the environment link when it still
points to that installation.
[User service environment](https://www.freedesktop.org/software/systemd/man/latest/environment.d.html)
· [WirePlumber lookup order](https://pipewire.pages.freedesktop.org/wireplumber/daemon/locations.html)

An initial private test declared a second provider for the native
component's feature and WirePlumber rejected the resulting configuration.
The installer now appends a directory containing the same fragment and
script names. The private test used the real systemd environment generator
with a space in the installation path and with an existing LADSPA path.
With only the portable payload, the portable policy loaded. With a native
policy already present, the native policy loaded. Stereo EQ and microphone
effects passed the measured service tests in both sessions. Each kept the
original devices and defaults, with zero physical devices available.

## AppImage setup

The AppImage exposes the same installer in Settings and through the
`audio-setup` command. The action resolves the DSP module, WirePlumber
script and configuration beside the running AppImage executable. It
copies those files into the account's portable setup so audio sessions
can load them after the AppImage closes.

The built AppImage passed install and removal on X11 and Weston Wayland,
plus a CLI check that compared the installed DSP and policy to the
packaged files. A subsequent private PipeWire session applied stereo EQ
and microphone effects through the installed component, preserving the
original devices and defaults. The tested helper and service bytes
matched the AppImage. The fixtures exposed zero physical audio devices.
