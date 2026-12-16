## Make Catalogue types and product names searchable

Catalogue results, details and filters use readable names such as Racing
wheel and Charging pad. The BRIO 4K Stream Edition's documented product name
finds its existing `046d:086b` entry. Search and keyboard navigation passed
on private X11 and Weston Wayland displays. Both shared USB identity fixtures
selected the Camera filter and followed the ambiguous controller's Catalogue
link without sending any hardware writes. The Openbox fixture also verified
the type filter and independent detail scrolling at 940 × 640.
[Catalogue screenshots](images/catalogue-viewport/catalogue-tall.png).

## Publish and verify 0.56.0

All five package targets passed. The nine public downloads matched their
published digests and the AppImage passed normal FUSE launch and cleanup.
The stable executables retained an active recording through a 0.55.0
service upgrade and recovered 720p preview after incomplete MJPEG frames on
two disposable CachyOS guests.
[0.56.0 release acceptance](research/2026-12-15-0.56.0-release-acceptance.md).

## Publish and verify 0.57.0

All five package jobs passed against the original build after retrying Arch
and AppImage administrator setup. All nine public downloads matched their
published digests and the tested artifact. The AppImage passed normal FUSE
launch and cleanup, plus seven pointer-driven resize checks on each desktop.
The GitHub Pages product site through Pangolin resolved its four download
buttons to the public 0.57.0 assets.
[0.57.0 release acceptance](research/2026-12-16-0.57.0-release-acceptance.md).

## Verify microphone meter samples and onboard profile refreshes

The private microphone fixture now generates its next sample in response to a
meter poll and carries it into subsequent full snapshots. The desktop reply
test checks the displayed meter data and verifies that a meter reply leaves
unrelated requests pending. The G-SHIFT draft fixture confirms that each read
reaches the service before checking the draft reset. The tests still compare
the entire edited backup and require zero hardware writes. The session-cleanup
test also accepts a reaped child when it disappears during the status read.

The combined 0.56.0 development build passed 53 microphone commands and 32
G-SHIFT commands on each of X11 and Wayland with the updated fixtures.
[Microphone CI failure](https://github.com/jonasthim/logilux/actions/runs/49635726068/job/152875178175) ·
[G-SHIFT CI failure](https://github.com/jonasthim/logilux/actions/runs/49630763495/job/152856930050).

## Recover direct microphone effects after an unsupported graph rate

The development helper checks the running rate before starting or restoring
direct microphone effects. The 0.57.0 binary reopened a lease while a private
capture was still at 12 kHz. The patched build kept the lease closed and
restored effects when the recorder switched to 48 kHz. Forced and unforced
rate changes, WirePlumber restart and dry capture on Stop passed.
[Automatic rate verification](research/2026-12-13-microphone-graph-recovery.md#wait-for-a-supported-running-rate).

## Explain camera contention across preview startup

The preview gives the same retry instruction if the selected camera refuses
to open, rejects a format change, refuses to allocate buffers or refuses to
start streaming. Scripted driver checks verify that a denied allocation
leaves no buffers for Logilux to release, while a denied stream start
releases its own buffers before restoring the original format and interval.
The preview button also keeps keyboard focus through startup, failure and
retry, so Enter can retry or stop without another pointer click.
[Busy preview verification](research/2026-12-13-busy-camera-preview.md#busy-before-the-first-frame).

## Keep microphone effects usable on older PipeWire servers

Ubuntu 26.04's PipeWire 1.6.2 applied Robot to the original microphone but
omitted the controls Logilux needed to verify Start. The development build
uses the virtual microphone below PipeWire 1.6.9. An Ubuntu package rehearsal
verified the processed signal, unchanged defaults and removal on Stop. The
private PipeWire 1.6.12 test verified direct processing and recovery through
a WirePlumber restart while retaining the original recorder.
[Microphone readback verification](research/2026-12-16-pipewire-microphone-readback.md).

## Restore automatic discovery after the device-event socket stops

The desktop retries the udev subscription and keeps periodic discovery
available between attempts. A kernel event queue overflow invalidates the
cached readings and requires a fresh inventory. The worker fixture exercises
both startup failure and runtime recovery. It also checks that a second USB
event invalidates an in-flight recovery snapshot and that Stop still works.
[Device-event recovery evidence](research/2026-12-13-device-action-hotplug.md#restore-the-device-event-subscription).

## Measure character voices in an open Firefox recording

Firefox 162.0 kept the original default microphone and the same recording
open while Logilux restarted its processing with all four character voices
and Off. The measured PCM confirmed each effect. The isolated test used
generated audio and the checksum-verified AppImage from the exact 0.54.0
package preview. The DEB, RPM, portable archive and AppImage also carried the
same app, helper and DSP binaries. Physical speech remains open.
[Firefox microphone verification](research/2026-12-15-firefox-microphone-recording.md).

## Keep more of the microphone's upper passband on fast graphs

The converter now retains roughly 92–100% of a 20 kHz test tone on 88.2,
96, 176.4 and 192 kHz graphs. A first design changed the timing of the
input to the cleanup stages and increased waveform error in both 176.4 kHz
full-preset comparisons. The revised design keeps the input filter delay
at 176.4 and 192 kHz. The isolated 30 kHz tone produced less than 0.09%
alias at 18 kHz on each of the four graphs.
[Conversion and full-preset measurements](research/2026-12-15-microphone-source-rates.md#upper-passband-on-fast-graphs).

## Keep direct surround on the regular output at 176.4 and 192 kHz

The development module accepts 176.4 and 192 kHz and converts the same
binaural filters during setup. In private PipeWire, a generated 7.1 stream
kept its original output and last applied EQ curve while switching through
both rates. Generated 5.1 and 7.1 streams also measured directional playback
and EQ changes at each fixed rate. The four earlier rates produced
byte-identical PCM in the module replay.
[High-rate surround measurements](research/2026-12-11-spatial-playback-integration.md#direct-surround-at-1764-and-192-khz).

## Keep 5.1 side-channel playback on the regular output

A 5.1 WASAPI stream through Wine remained downmixed on its original output
while Logilux started a separate export. Direct surround now accepts both
standard 5.1 pairs and maps the side-labelled pair to the 5.1 renderer.
A second run kept the explicitly opened Wine stream on the original stereo
output and measured directional audio there. A client using the endpoint's
advertised mix format still discovers six or eight channels through
**Logilux Headphones**.
[WASAPI and generated playback checks](research/2026-12-11-spatial-playback-integration.md#windows-audio-client-under-wine).

## Start direct surround before opening a player

The desktop now holds a verified direct surround lease on an idle headset.
Headphones shows **Waiting for a matching surround stream** until a player
arrives. Private 5.1 and 7.1 sessions confirmed directional PCM through the
same headset, an applied EQ change and cleanup with the player still running.
A stereo player kept its link while Logilux waited, attached the surround
player and stopped surround. A headset disconnect now verifies release
before returning to Start, both while waiting and during playback.
**Use Logilux Headphones** explicitly starts the existing multichannel
export for an application that needs to discover a surround endpoint.
[Idle-start and export checks](research/2026-12-11-spatial-playback-integration.md#start-before-opening-a-player).

## Apply StreamCam image stabilization during preview

The development Image page shows stabilization on a StreamCam with the
matching Video Pipe extension. Two CachyOS kernels verified live changes,
readback, restoration and stale-write rejection with an emulated camera.
Discard restores an observed zoom change after restoring the switch.
[StreamCam stabilization verification](research/2026-12-12-camera-image-processing.md#streamcam-stabilization-extension).

## Verify exact DSP activation on stock PipeWire 1.6.2

In private 1.6.2 and 1.6.12 sessions, the same recorder heard Robot, the
verified gain update and dry audio after removal. The prototype DSP reported
all 67 settings exactly after each activation and withdrew its report on
removal. PipeWire `PropInfo` kept the names after removal on both versions.
The current product still uses its older-server fallback while service
lifecycle verification is open.
[Microphone activation verification](research/2026-12-16-pipewire-microphone-readback.md#dsp-activation-and-removal-on-stock-pipewire-162).
