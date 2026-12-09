# Playback route proof and PCM admission components

Status: implemented components; not integrated into the running transport.
The [native helper investigation](2026-12-09-native-audio-transport-decision.md)
and the older-stack application release gate remain open.

## Route verification

The native probe showed why a numeric port ID is insufficient: FL/FR meanings
changed between enumeration and link creation. RoutePlan now pins native source,
target, client and stereo-port IDs and object serials. It checks the source
client's server-authenticated PID, source/target classes and names, each port's
direction/parent/channel, and both actual link endpoints. Both links must be
active before readiness is returned. Duplicate/extra own links and ambiguous
identities reject. After readiness, link identity changes also invalidate it.
Missing links are pending before readiness and invalid after readiness.

Graph input is bounded to 1 MiB and 4,096 global objects. The parser accepts
observed integer/string numeric property forms and rejects contradictory IDs.
Source node lookup filters by object type: the private native client and node
can have the same name. The target's native serial is checked separately from
its Pulse index; those IDs are not interchangeable.

Six regressions cover the retained stale58/59 mapping, in-place channel changes,
reused node/port/client/link identities, forged application PID metadata,
cross-wired/moved/duplicate links, incomplete negotiation and bounded inventory.
Replaying the retained current-stack graphs accepts the correct route and
rejects the cross-wired graph specifically for changed endpoints. This replay
checks metadata interpretation; a supplied recorded PID is not independent
physical/process acceptance.

## PCM admission

PcmGate consumes no input while the route is pending. After a valid proof, one
nonblocking read per render copies complete F32LE stereo frames without changing
finite sample bits, including signed zero and values above unity. It retains at
most seven partial bytes in a fixed 64 KiB buffer and emits silence for missing
frames or transient WouldBlock/Interrupted results. The caller must configure
the descriptor nonblocking and observe graph mutations on the render thread.

Invalid route proofs and hard read failures latch closed; a later valid graph
does not reopen the gate. Nonfinite complete blocks reject before any prefix is
copied. EOF is terminal; EOF within a partial stereo frame rejects. Output is
cleared on failure, and invalid/oversized buffers cannot read application input.

Seven tests include a real O_NONBLOCK pipe, partial-frame completion, EOF,
nonfinite rejection, read failure, exact finite sample bytes and no reads before
readiness. No real audio device or server is opened by these component tests.

## Validation and limits

The following standard tests exercise the new components:

```sh
cargo test --locked --no-default-features --test playback_links --test playback_pcm_gate
```

Thirteen component tests pass. A separate recorded-graph replay test is ignored
by default and requires an explicitly supplied private generated-tone capture:
LOGILUX_QA_NATIVE_GRAPH is the JSON path, LOGILUX_QA_NATIVE_CHILD_PID the recorded
child PID, and LOGILUX_QA_NATIVE_GRAPH_EXPECT is ready or crosswired. Run it with:

```sh
cargo test --locked --no-default-features --test playback_links replay_native_graph_checks_endpoint_metadata -- --ignored --nocapture
```

Negative controls temporarily removed the pinned-identity comparison and the
pending-read gate in turn. The stale-channel and no-read-before-ready tests
failed as intended; original source was restored and both suites passed again.
Logs remain in target/playback-proof-mutation. This verifies that those checks
can detect the behavior they protect.

The full suite passes 456 tests and the headless suite 332. No application audio
path, IPC, package dependency or UI was changed in this increment. Native helper
link ownership, registry callbacks, deadlines, raw input integration, frame
demand on old/new APIs and packaged artifact acceptance remain work. These
components alone do not repair the running application's transport or establish
vendor DSP equivalence.
