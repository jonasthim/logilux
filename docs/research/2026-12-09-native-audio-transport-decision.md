# Native audio transport investigation

**Status:** Native playback, capture and virtual-source publication are integrated.
Current/older application audio and local installed-package/UI checks pass. See
[application acceptance](2026-12-09-native-voice-source-integration-acceptance.md)
and [local delivery acceptance](2026-12-09-headphones-delivery-acceptance.md).
Final CI and published-byte acceptance remain open.
**Date:** 2026-12-09
**Scope:** Existing playback/microphone processing, within the authorized Rust build loop.

The investigation below preserves historical decisions and measurements. The
current implementation and verification status are established by the links above.

The intermediate [capture helper acceptance](2026-12-09-native-capture-helper-acceptance.md)
records mono/stereo/monitor and bounded output tests on both stacks. VoiceJob
integration and older combined application acceptance were still open then.

The [application voice integration](2026-12-09-native-voice-integration-acceptance.md)
replaced capture too. At that checkpoint, the older failure had moved to
virtual-source idle processing and cleanup. The later native-source application
integration resolves those failures; they remain recorded as historical evidence.

## Context

The current playback path requires pw-cat raw input and stream-property options
that Ubuntu 22.04's PipeWire 0.3.48 client does not implement. Removing those
options would not preserve the PCM or routing contract. The failing application
gate remains recorded in [the stack checks](2026-12-09-audio-stack-acceptance.md).
These are Linux transport differences; decompiling G HUB cannot establish their
behavior. Linux implementation sources and actual private servers are the reference.

The transport must preserve 48 kHz F32LE stereo, channel order, the selected
output's identity, server-authenticated child ownership, bounded buffering and
Stop, and scoped cleanup. Application PCM must remain withheld until the exact
route is verified. No system defaults or unrelated streams may be changed.

## Initial options and evidence

| Candidate | Observed result | Remaining cost or objection |
|---|---|---|
| Existing pw-cat | Current host application checks pass; stock 0.3.48 lacks --raw and --properties | Cannot solve the older baseline by deleting flags; its file path uses libsndfile |
| pacat raw streaming | Older client supports raw input and custom properties and reaches an owned sink | Native client credentials identify pipewire-pulse, not the child; accepting application.process.id would weaken the existing ownership proof |
| Native Rust PipeWire helper | Baseline-linked prototype produces stereo PCM and retains the actual child's authenticated PID | New binding/build/package surface; channel/port identity and full raw-stream lifecycle still need implementation and regressions |

The [pacat implementation](https://github.com/pulseaudio/pulseaudio/blob/v15.99.1/src/utils/pacat.c)
uses libpulse raw I/O. In the actual older-stack probe its child PID was 30 while
the matching native client's pipewire.sec.pid was 11, the Pulse bridge. The
stream/client object-ID join was valid, so matching a stream name alone would
not restore child ownership.

The high-level pipewire/libspa 0.9.2 prototype did not compile against the actual
0.3.48 headers: its video wrapper unconditionally refers to missing flags and
uses the newer modifier type. This is a dependency compatibility failure, not
an application test pass. A separate prototype using only pipewire-sys and
libspa-sys 0.9.2 compiled inside Ubuntu 22.04 with its own headers and libraries.
The development application now pins those low-level bindings; see the
[helper implementation and acceptance](2026-12-09-native-playback-helper-acceptance.md).

## Routing probes

WirePlumber 0.4.8's [defined-target lookup](https://github.com/PipeWire/wireplumber/blob/0.4.8/src/scripts/policy-node.lua#L259)
uses node.target or target.node metadata. Supplying only target.object left the
prototype linked to the private baseline instead of its selected synthetic
target. Supplying the native node ID reached the correct target. Its initial
fallback path also means that advertising modern properties is insufficient
proof of strict routing on that version.

An explicit-link prototype therefore disables automatic connection and provides
DSP ports using the inspected [adapter auto-port configuration](https://github.com/PipeWire/pipewire/blob/0.3.48/src/modules/module-adapter/adapter.c#L234).
The probe, rather than application code, creates FL/FR links with pw-link. On
the older stack it verifies:

- An initially unlinked stream, then the intended sink and authenticated child.
- 500 Hz left / 2 kHz right amplitudes of 0.07977 / 0.07978 for generated 0.080 tones.
- A rejected move request, 36 observations without fallback over approximately
  0.8 seconds after target removal, and 23 observations without reconnection
  after a same-name replacement over approximately 0.5 seconds.
- Child kill/reap in approximately 1.06 ms, unchanged private defaults, no
  hardware monitors and removal of the owned servers/runtime.

That child kill measurement is not a complete service/UI Stop measurement.
Generated tones are not a raw-stdin, processor or physical acoustic acceptance.

The same older-built executable was tested on PipeWire 1.6.12 / WirePlumber
0.5.19. Two runs failed channel-order acceptance. In the diagnostic run the
enumerated output mapping was FL=58 / FR=59; the measured graph instead had
FL=59 / FR=58, while links still used the earlier IDs. The 500 Hz and 2 kHz tones
arrived on opposite channels. Numeric IDs alone were insufficient between
enumeration and link creation.

A further run added an initial port-identity capture. It passed with unchanged
port serials and amplitudes 0.07657 / 0.07616, and no fallback or same-name
reconnection. No transport correction occurred between these runs. This result
does not fix or dismiss the observed race; the earlier failures remain evidence.
No cause for the port reconfiguration is asserted without an event trace.

## Proposed direction and required checks

Implementation update: [serial-aware route proof and PCM admission components](2026-12-09-playback-route-proof.md)
now pass thirteen regressions and retained graph replay. They are now used by a standalone helper whose raw-stream tests pass on both
stacks. The application now uses the native helper for playback. Combined older-stack
acceptance still fails on its unchanged microphone capture; final gates stay open.

Continue the native Rust process approach with explicit links. Pin node and port
object serials, direction and channel, and validate both ends of each actual link
before releasing application PCM. A stale/reconfigured port must invalidate the
setup attempt; changes while running must stop processing. Do not repair this
by swapping channels, sleeping for a guessed interval, relaxing measured PCM
assertions or accepting client-controlled PID metadata.

The helper should own its native links, be unprivileged, retain the existing
parent-death/process-group discipline, and use bounded nonblocking raw I/O.
The exploratory pw-link commands are not the proposed production ownership model.
The subsequent helper implements bounded raw input, frame demand, owned links
and EOF/partial-frame handling. Application playback integration now passes the
modern lifecycle suite. Older microphone capture and installed-artifact checks
remain open; consult the integration acceptance for current evidence.

Before changing the shipped transport:

- [ ] Reproduce stale port IDs with a meaningful regression and verify channel,
  serial, endpoint and child ownership before admitting PCM.
- [ ] Implement and test the bounded raw-input helper and owned links, including
  initial target disappearance, server loss and same-name replacements.
- [ ] Pass actual older/current application playback and affected microphone
  cases; generated-tone feasibility is insufficient.
- [ ] Update build/runtime dependencies, AppImage library handling, native
  packaging, notices and documentation; verify real installed artifacts.
- [ ] Complete the planned whole-branch review and remaining release gates.

## Retained evidence

The exploratory sources, lockfile, captures and receipts remain under
target/headphones-audio-matrix/ubuntu22, with modern failures/passing diagnostic
under target/headphones-audio-matrix/modern-native-explicit*. They are local
investigation artifacts, not commands supplied by a fresh checkout. The
transport-prototype-sha256.json manifest identifies retained files. No vendor
implementation, user audio or host audio state is committed.

The development image adds only libpipewire-0.3-dev and libclang-dev to the
existing isolated Ubuntu 22.04 image; ID
1b86d2bf9c1ced5d1e147ec67669455bff44463b0ba5407c3131c3ade51cee46.
Tests run without network or device mounts. Five additional cached upstream
blobs match their Git hashes: pacat e656dee1bd86a727f77c5e85cfd52915498cd301,
WP policy cb17ee0f2da22862fa412c57ce818c414074a90f, adapter
88519feebad1373ad271097f0dd7abe4e692123d, WP item creation
f2c75623822c6e422eab2ad5711421c20d6312a3, and WP audio adapter
f1f62185d4986bbb326301ac2ad717b4f2b84656.
