# Microphone restart continuity acceptance — 2026-12-08

## Reproduced boundary

The published 0.8.0 UI performs Stop followed by Start. A private-daemon audit
showed a new virtual-source identity; an explicitly no-fallback/no-reconnect
synthetic consumer exited on removal and could not follow the new source name.
The 0.8.0 notes preserve this limitation. No physical input was captured and the
default source stayed unchanged. Published notes are not rewritten by this fix.

## Worker replacement

The Rust worker now retains its exported source and FIFO while accepting a
prevalidated replacement capture/VoiceStream through a bounded channel. A wake
interrupts idle reads or blocked writes. The caller waits for an acknowledgement;
only after it is received does the old owned capture retire. A dropped or timed-out
caller rolls back the capture, processor and status. Permanent Stop still closes
capture and removes the export/FIFO. Child parent-death/process-group cleanup and
no-fallback/no-reconnect input properties remain in place.

A deterministic process-lifecycle test checks accepted acknowledgement versus
closed receiver: the correct child remains, the other is reaped, output identity
stays fixed, and rejected replacement restores the prior processor/status. Both
owned children are removed at the end. No audio devices participate in that test.

The actual synthetic PipeWire test holds one recording client open through Off,
Giant and a change to another synthetic input. The output name and audio-server
source index stay unchanged. One-second measured bins were approximately:

| Stage | Expected frequency | Magnitude | Rejected original bin |
|---|---:|---:|---:|
| Off, first synthetic input | 1000 Hz | 0.30000 | 0.00026 at 667.42 Hz |
| Giant, same input | 667.42 Hz | 0.22501 | 0.00024 at 1000 Hz |
| Giant, second synthetic input | 533.94 Hz | 0.21737 | 0.00006 at 800 Hz |

A missing source and invalid configuration reject while the same consumer/output
remain alive. PCM stays finite/bounded. Explicit Stop removes the export and FIFO;
the default source stays unchanged. All capture clients in this check explicitly
forbid fallback/reconnection, so removal cannot redirect QA to a physical input.

277 full-feature and 210 headless tests pass, plus strict Clippy/fmt. All four
optimized opt-in synthetic lifecycle tests pass serially, including daemon crash,
profile-deletion stop and the original Off/Giant virtual output check.

The service and UI still need to invoke this restart API before the user workflow
can claim continuity. Those boundaries, final review and package delivery follow
in the same quality cycle. This is not physical speech or vendor-equivalence proof.

## Service, startup readiness and native controls

RestartMicrophone is now one explicit service request using the saved profile and
selected input. IPC7 uses the existing version guard; profile/database schema5
stays unchanged. Old-wire6 writes reject without dropping saved character/cleanup
settings. The obsolete UI Stop→Start queue is removed. Rejected/wrong response
variants retain live state and the retry indication; confirmed retry replaces an
earlier error notice with the actual restart result. Global Stop remains available
while the request is pending and does not enqueue another capture.

The private real-service opt-in verifies output identity, old-child reaping,
missing input/profile/device rejection and ownership transfer to the restarted
profile. Deleting the original profile retains capture; deleting its replacement
owner stops capture. No-job restarts reject. A private daemon-only capture wrapper
then simulates a process that launches but produces no PCM. This reproduced an
incorrect successful commit before the readiness check. Restart now waits up to
one second for a full frame using FIONREAD without consuming bytes; unready/ended
captures reject while the old stream continues. The stub and PATH adjustment
exist only inside the private test daemon; no host environment or physical input
is changed.

The49-command character native flow now uses5Save/1Start/2Restart/1Stop. A separate
26-command error/retry/pending-Stop flow verifies3Save/1Start/3Restart (one rejected)
and1Stop, with no hardware Apply or macro playback. Held replies are released before
slow OCR so real client deadlines are retained. Profile69/recovery40/macro56 flows
pass on IPC7. The full221-command matrix and80 fresh synthetic images also pass,
including the updated single-Restart sequence and both window sizes.

Optimized DSP28 and optimized headless character10 tests pass. The desktop QA
binary is copied to a dedicated path after the desktop build: headless integration
tests otherwise replace Cargo's shared release executable. This is build ordering,
not an application failure. Final whole-branch review and0.8.1 package verification
remain before delivery;0.8.0 published notes retain their historical limitation.

## Integrated0.8.1 candidate

The0.8.1 binary passes277 full-feature/210 headless tests,28 optimized DSP and10
optimized headless character checks, strict Clippy/fmt and all5 serial optimized
synthetic route/service lifecycle checks. Two packaging contracts and all399
resolved dependency notices remain valid. No dependency changes were needed.
The current0.8.1 native build again passes49 character,26 retry/pending-Stop and
221 full-matrix commands with80 fresh images and empty fixture errors. Earlier
69/40/56 profile/recovery/macro flows passed the same IPC7 implementation.

Readme and design images now use fresh0.8.1 fixtures. The
[confirmed restart](../images/v0.8.1/microphone-restarted.png) and
[Stop during pending restart](../images/v0.8.1/restart-stopped.png) are synthetic;
actual consumer continuity is established separately by measured PCM above.
Authored0.8.1 release notes retain physical/compositor/vendor limits. Independent
whole-branch review, final CI and downloaded release assets remain next.
