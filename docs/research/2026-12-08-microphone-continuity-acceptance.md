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
The current0.8.1 native build again passes49 character, 26 retry/pending-Stop and
221 full-matrix commands with80 fresh images and empty fixture errors. Earlier
69/40/56 profile/recovery/macro flows passed the same IPC7 implementation.

Readme and design images now use fresh0.8.1 fixtures. The
[confirmed restart](../images/v0.8.1/microphone-restarted.png) and
[Stop during pending restart](../images/v0.8.1/restart-stopped.png) are synthetic;
actual consumer continuity is established separately by measured PCM above.
Authored0.8.1 release notes retain physical/compositor/vendor limits. Independent
whole-branch review, final CI and downloaded release assets remain next.

## Final review corrections

The single independent review found five Important cases, all reproduced before
correction and covered in the single fix pass:

- A barrier reproduces permanent Stop between the worker's cancellation check
  and restart wake clear. The old condition timed out on an idle pipe; read and
  write readiness now observe permanent cancellation independently.
- A buffered frame with a closed writer could pass readiness, and a warmed child
  could exit before installation. Deterministic local pipe/process checks now
  reject terminal flags/exited children at readiness and installation, preserving
  the old capture and returning a rejected acknowledgement. The fixture waits for
  the writer to close before asserting this boundary; future disconnects cannot
  be predicted by a readiness test.
- Input-only changes hid Restart. A controller regression and actual native flow
  now expose one explicit Restart without editing/saving a profile.
- Rendering silently replaced missing/active input identities with a preferred
  headset. Render regressions cover explicit missing selections and reopening on
  active or vanished inputs. The picker preserves intent and requires a new
  explicit selection when unavailable; Start/Restart require that selected input.
- Stop kept an earlier restart/error toast. Snapshot-result tests now report
  stopped or the actual cleanup failure; the held-Stop screenshot and fixture
  require the restarted notice to disappear.

The review's Minor acknowledgement wording was corrected under the standing
requirement that docs match shipped behavior: rollback applies to the service's
worker acknowledgement wait. Disconnecting a desktop socket does not cancel the
service request. No behavior change or separate documentation-mirroring test was
needed for this clarification.

All 283 full-feature and 213 headless tests pass, plus strict Clippy/fmt and all
five optimized synthetic route/service checks. Native acceptance passes the new
27-command source-only flow, strengthened 26-command retry/Stop flow, 49-command
character flow and 221-command/80-image full matrix. Input switches use two Restarts
with zero profile saves, zero Starts and zero Stops until the explicit final Stop;
saved/requested input identities are asserted. Both window sizes and an unavailable
selection are captured. Fixture errors are empty; no physical writes or capture.
Current screenshots were refreshed after the fix pass. Final CI and published
package/download acceptance remain before release. No second review was requested.

## Published 0.8.1 acceptance

[0.8.1](https://github.com/jonasthim/logilux/releases/tag/v0.8.1) is a public
prerelease at merge/tag `635c7f60a2b09b89642ee6d1749621ee04589fdf`. Final PR Rust
48073857453/48073837810, package 48073857343, main CI48074989552 and release
48074994724 passed. All nine downloaded manifest hashes and GitHub digests/sizes
match. Authored notes, frozen portable source and AUR archive hash match.

The downloaded AppImage's actual service held one synthetic recording consumer
and source index through Off at 1000 Hz (magnitude 0.30000) to Giant at 667.42 Hz
(magnitude 0.22501). A missing-input restart kept that stream alive; Stop removed
its source/FIFO and left the default microphone unchanged. The downloaded
AppImage also passes 27 source-only, 26 retry/held-Stop and 49 character native
commands, with empty fixture errors and no physical writes. Owned QA processes
were removed; the user's existing preview was preserved. Feature branches are
deleted. Overall 1.0 acceptance continues; this prerelease does not complete it.
