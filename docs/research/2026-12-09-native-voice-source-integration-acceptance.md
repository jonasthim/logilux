# Native virtual microphone application integration

**Date:** 2026-12-09. **Scope:** Development application and private generated
audio. This supersedes the older export failures in the
[capture integration checkpoint](2026-12-09-native-voice-integration-acceptance.md).
Installed release artifacts, physical audio and complete vendor DSP equivalence
remain separate gates.

Later [local delivery acceptance](2026-12-09-headphones-delivery-acceptance.md)
verifies installed candidate packages and native desktop flows. Final CI and
published bytes remain unverified at that checkpoint.

## Resulting application behavior

Microphone Start now launches two instances of the paired Rust helper: one for
the pinned raw source and one publishing the processed virtual microphone. Both
must acknowledge the matching package/protocol before startup succeeds. Rust
VoiceStream processing connects capture stdout to source stdin. The source
admits producer audio independently of recorders. Idle admission retains20ms;
live admission fits two recent process quanta, capped at64KiB. Stale callbacks
return it to the idle window. See the corrective boundary check below and the
historical [source helper checkpoint](2026-12-09-native-source-helper-acceptance.md).
New jobs create no persistent Pulse source module or microphone FIFO.

Each helper retains its managed creator thread until group termination and
wait. Request-thread exit therefore does not kill a working microphone. Restart
warms and acknowledges a replacement raw capture while the current processor
continues; it keeps the same source helper, native node ID/serial and connected
recorder. Rejected replacements leave the old processing available.

The worker checks source-helper liveness during each bounded input/output poll,
including when capture has no fresh data. Source death fails the job and retires
both helpers. Stop cancels blocked reads/writes, kills and waits both groups and
removes the source through native client lifetime. Stop does not query Pulse to
remove a new export. Startup retains the four-second forward deadline and final
rollback reserve. No default input/output or unrelated stream is changed.

## Recovery of legacy exports

Actual older module inventories preserve the complete original arguments despite
omitting optional source metadata. Recovery now matches the complete
module-pipe-source fingerprint: private FIFO path, generated source name,
float32le/48 kHz/mono format and the original source properties. Both the Logilux
and earlier G HUB Linux name/description pairs are supported from their actual
historical source. Remembered IDs and device.string alone never authorize an
unload.

Recovery queries modules and sources again after an unload. A still-advertised
source, timeout, malformed inventory or changed argument set retains the marker
for retry. Modified/reordered exports and another module referencing the FIFO
are preserved. Current servers also list native PipeWire modules with multiline
configuration arguments; the parser recognizes those unrelated records without
relaxing the pipe-source fingerprint. The initial strict single-line assumption
failed against that actual output and has a retained regression.

The older metadata-only cleanup tests were replaced with nine cases exercising
full module inventories, failed unload/confirmation, still-pending sources,
pending modules without sources, current/prototype fingerprints, foreign FIFO
references, malformed data and quoted paths. The original source-left-advertised
failure is retained as a real legacy-module integration test, separately from
new native-source Stop.

## Application acceptance

Both tested stacks pass playback 6/service 3/voice 8, seventeen application cases:

- PipeWire 1.6.12, WirePlumber 0.5.19, linked libpulse 17.0.0.
- Actual Ubuntu 22.04 PipeWire 0.3.48, WirePlumber 0.4.8, linked libpulse 15.99.0,
  compiled against that distribution's own headers/libraries in the isolated
  container. No host audio devices are exposed.

Checks include continuous microphone frame progress without a recorder during
playback work; measured Flat/edited/Flat playback; stable-source Restart across
voice/input changes; rejected replacement rollback; profile deletion; actual
daemon SIGKILL and both helper deaths; original Off/Giant PCM delivery; and
legacy recovery that leaves another state directory's export available.

Blocked private Pulse Stop reaps both native helpers and removes the advertised
source, with measured worker Stop around 5–6 ms on current and older stacks. A
separate stopped-source test exercises actual pipe backpressure before Stop and
checks both children are reaped. These are worker bounds, not service/GUI
end-to-end latency claims. Source PID ownership and native node serials are
checked independently in the fixtures before fault signals or Restart checks.

Disabling exact argument matching or post-unload source confirmation fails its
unit regression. Omitting the liveness poll fails the idle-capture/source-death
case at approximately 1.08 s. Production files were restored byte-for-byte before
the final positive checks. The foreign-FIFO regression also failed before its
guard was implemented.

Full Rust tests pass at 500; headless tests at 376. Strict all-target/all-feature
Clippy, formatting, four staging packaging and three user-installer checks pass.
Receipt locations and final restored application results are recorded below.

Final restored receipts are at target/voice-source-modern-restored and
target/headphones-audio-matrix/ubuntu22/voice-source-app-restored. Each records
exit 0, unchanged defaults and zero hardware devices; owned server/runtime
resources are removed by the harness. All seventeen cases pass again after the
negative controls, including source death while raw capture is stopped. Worker
Stop measures 5.53 ms/4.94 ms with Pulse paused and 13.88 ms/14.10 ms with the source
backpressuring on current/older servers respectively. These retain the original
one-second assertions. Failed evidence remains at voice-source-integration-red,
voice-source-legacy-red, voice-source-multiline-red and the negative-control
logs, alongside the earlier older application failures.

## Corrective live-buffer boundary check before merge

After review, forcing the private server to1024 frames exposed a real live-data
loss: the fixed20ms/960-frame window produced750Hz amplitude0.11232 instead of
0.12000. The same tone and original0.005 tolerance failed. A node's requested
latency does not override a server-forced quantum.

The queue now retains a complete live quantum plus one quantum of scheduling
headroom, capped at64KiB. A live window requires a consumer and recent process
demand; absent consumers or callbacks older than two quanta (at least20ms) return
to the960-frame idle window. Shrinking the window trims old queued audio even
without another input read. Reads, PCM validation, partial words and rendering
retain their existing bounds and ownership proof.

Three new pure regressions cover complete1024-frame live buffering, returning to
idle, the maximum bound, permanent failure and stale/absent consumer timing.
The real source helper now records the unchanged0.12000 tone across1024,2048 and
4096-frame settings on current and actual older PipeWire. The metadata changes
are confined to the guarded private server and restored after the fixture.
Full503/headless379 and strict Clippy/fmt pass. The package workflow now compiles
then runs the six guarded integration targets in an isolated Ubuntu22.04 server,
including this forced-quantum case, with no network or device mounts.

This finding was not part of the earlier no-blocker review verdict. It is an
executor-discovered corrective change with a retained failing measurement; it
passes the final integration run but still requires rebuilt package artifacts.
The prior32cc2ca local candidate is not the final corrected audio binary.

The complete guarded run now passes27 cases on both stacks: capture4,
playback-helper3, source3 and application17. Receipts are at
 target/source-quantum-ci-27-modern and
 target/headphones-audio-matrix/ubuntu22/source-quantum-ci-27. Defaults remain
unchanged and no hardware devices are exposed. A deliberate removal of the new
live-window wiring reproduces amplitude0.11232 and fails the new runtime case;
exact source bytes were restored and1024/2048/4096 all pass again at0.12000.

## Delivery limits

The native helper was previously verified independently in nine joint
capture/playback/source cases on both stacks. Those transport checks and the
application checks use generated signals; they do not prove physical speech,
acoustics, compositor integration or vendor-equivalent DSP. Actual non-48 kHz
server operation also remains distinct from scheduler unit coverage.

All-feature local deb/rpm/AUR/AppImage and native UI checks now pass, followed by
the planned single whole-branch review; see [delivery acceptance](2026-12-09-headphones-delivery-acceptance.md).
Final CI, publication and downloaded-artifact verification remain required before
declaring delivery complete. Full 1.0 requirements remain unchanged.
