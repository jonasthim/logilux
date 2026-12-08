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
