# Native microphone integration and remaining export gate

**Historical capture-only checkpoint.** The later
[native source application integration](2026-12-09-native-voice-source-integration-acceptance.md)
resolves the older idle/export cleanup failures retained below. This document
preserves the evidence that led to that replacement.

**Date:** 2026-12-09. **Scope:** Development application. Native capture is now
used by Start/Restart; older-stack virtual-source behavior and installed release
artifacts remain delivery gates. No physical audio or host service was used.

## Application integration

VoiceJob and the service now launch the paired Rust helper with a fresh source
name/serial/channel selection. The parent consumes exactly the matching package/
protocol READY prefix before passing PCM to the Rust processor; it preserves the
first sample. Missing/wrong readiness is bounded and reaped, and startup errors
include bounded helper diagnostics. Library callers can provide the matching
helper through VoiceJob::start_with_helper; desktop/service builds resolve the
installed sibling without a PATH or test-environment override.

Each capture has a managed creator thread. It spawns the process, hands sole
Child ownership to the stream and remains parked until that child is stopped and
waited. Linux parent-death handling therefore survives the request thread ending.
During Restart the old PCM worker keeps draining while the replacement warms;
the existing rendezvous still controls replacement commit/rollback. The exported
virtual input and recording client remain the same through successful Restart.

Capture liveness checks leave an exited leader unreaped until its process group
has been killed. An actual regression demonstrated that the previous check
reaped a shell leader first and left its inherited pipe writer alive. Keeping
the leader reserved fixes that regression and avoids a blocked diagnostic join.
Repeated Stop does not signal a previously reaped/reused group ID.

Setup shares a four-second forward deadline, reserving the final second of its
five-second operation budget for rollback. Source inventory, orphan recovery and
module loading use the existing bounded command runner. Replacement warming and
acknowledgement share their operation deadline. Export cleanup has a 900 ms
control budget so worker Stop can retain its one-second boundary on the tested
stack. This is not a service/UI end-to-end Stop latency claim.

The legacy virtual export still uses module-pipe-source and a private FIFO. That
export is the remaining older-stack problem described below; native capture
alone does not fix it.

## Verified current-stack behavior

PipeWire 1.6.12 / WirePlumber 0.5.19 / linked libpulse 17.0.0 pass all fifteen
private application cases: six playback, three service and six microphone cases.
Service checks now require microphone frame progress before and after playback
operations, rather than accepting a stable output name as proof of processing.

- The existing playback Flat/edited/Flat measurements remain correct while the
  microphone processes continuously.
- One recording client and virtual input survive voice/input changes. Recorded
  peaks move from 1000 Hz to approximately 667.42 Hz, then approximately
  533.94 Hz for the changed 800 Hz input; old frequencies are rejected.
- The original Off/Giant virtual-route measurements pass. Start occurs on a
  request thread that exits before recording, exercising actual helper lifetime
  beyond that caller.
- An existing source whose replacement helper stalls fails Restart while the
  old capture keeps advancing. The failure fixture is a private copied daemon
  with a paired helper wrapper; production has no helper-path environment hook.
- Profile deletion and actual daemon SIGKILL stop capture; restart recovers its
  scoped export. PID discovery covers all daemon threads and verifies the native
  executable and capture mode before fault signals.
- With only the verified private Pulse server paused, worker Stop returns in
  approximately 905 ms, reaps capture and retains a pending FIFO for explicit
  recovery. Resuming the server and recovering removes that export. A deliberate
  two-second cleanup variant fails the original one-second assertion at
  approximately 2.006 s; the production source was restored byte-for-byte.

Four new parent/ownership regressions pass alongside the existing seven voice
unit cases. Full Rust tests: 487 passed; headless: 363 passed. Strict all-target/
all-feature Clippy, formatting, four packaging and three installer checks pass.
The current-stack receipt records unchanged defaults, no hardware devices and
owned server/runtime teardown. Evidence: target/voice-native-modern-app-final.

## Actual older-stack failures retained

Compiled against Ubuntu22.04's own PipeWire 0.3.48 headers/libraries with
WirePlumber 0.4.8 and linked libpulse 15.99.0, all six playback cases now pass,
including the formerly failing combined microphone/playback PCM case. Native
microphone capture has replaced the unsupported pw-cat path.

The stronger service test then fails: the virtual export stops draining without
an attached recording client. Microphone status reaches Failed after 15,616
frames, reporting a timeout and capture output backpressure. Other service tests
in that executable hit its poisoned serialization mutex after this failure;
they are not independent product failures or passing cases. A separate bounded
Stop/recovery case also fails because the old virtual source remains advertised
after its FIFO marker was removed. These failures remain release blockers.

The older [pipe-source implementation](https://github.com/PipeWire/pipewire/blob/0.3.48/src/modules/module-protocol-pulse/modules/module-pipe-source.c)
does not forward source_properties into playback_props. Consequently the requested
node.always-process, description and priority are absent, as is device.string
used by the existing cleanup path. Actual retained source inventories show
node.name, pulse.module.id, node.group=pipewire.dummy and media.class=Audio/Source,
without those requested properties. Its processing callback reads the FIFO only
when its output stream is processed. Static source and runtime failures agree;
the module is not interchangeable with the newer implementation.

The cached upstream blob matches Git SHA
2c11fa115558d2145425e2ea0580e06bf0ef6992. Failed evidence is retained at
target/headphones-audio-matrix/ubuntu22/{voice-native-app-final,voice-native-legacy-export-recovery}.
Both receipts record unchanged defaults and zero hardware devices. The first
short combined pass is at voice-native-combined-first; it does not establish
idle export or cleanup behavior.

## Next required work

The [standalone native source helper](2026-12-09-native-source-helper-acceptance.md)
now passes generated mono delivery, absent/reattached consumers and terminal
cleanup on both stacks. VoiceJob has not switched exports yet, so the application
failures above remain open; helper success does not supersede them.

Replace the version-dependent Pulse virtual-source export with an owned native
source. Preserve its friendly name, stable identity through Restart, explicit
Start/Stop, no default changes and bounded processing when no app is recording.
Test source ownership, real mono delivery, client attach/detach, no-consumer
operation and crash/Stop removal on both stacks. Legacy FIFO recovery must
confirm exact module type/arguments before unloading or removing a marker;
absent optional metadata is not proof that no export remains.

Do not add a silent physical-source fallback, increase queues indefinitely,
remove the progress/cleanup assertions or count a short PCM pass as complete
compatibility. Installed package/AppImage acceptance, the planned fresh whole-
branch review, physical/acoustic validation and complete vendor DSP equivalence
remain open. The 1.0 objective is unchanged.
