# Direct microphone input handoff

The Rust direct-microphone worker starts and verifies the requested input
before it releases the previous lease. A stalled release exhausts the existing
deadline, kills the old helper and reaps it. Previously that timeout also
dropped the ready replacement, ending microphone processing on both inputs.

The restart preserves the existing readiness and graceful release windows
and reserves up to 1.5 seconds to verify the transfer. It checks the old
graph's controls on a running adapter. It warms an idle input if necessary
and repeats the read if the adapter suspends or resumes during it. It checks the new
adapter's clock and effect values and then uses real capture links to report
waiting or processing. A temporary setup stream keeps the replacement adapter
running through the handoff even if no user recorder is connected. Closing the
helper before verification destroys that stream before the PipeWire core. A
late handoff cannot publish after its acknowledgement times out. Each new input
starts with its own activity status and recovery timer. IPC 25 returns a
microphone status reply while audio inventory refreshes separately.

The focused Rust test uses two owned processes. The previous helper stalls
after EOF. The regression reproduces the timeout on the previous code and
checks that the new worker reports processing on the requested input with
the saved Robot effect. It also checks that the previous helper is reaped
before restart returns and that Stop reaps the replacement. The first helper
reports missing activity before Restart, and the fixture checks that the
replacement opens once. A second regression exits the replacement after its
ready reply. Two other regressions report that the old graph is still attached
or the new graph is missing. A failed restart keeps the previous input and saved
configuration in its status. When the old lease has closed, the worker keeps
the reason the handoff failed in the terminal status. A separate acknowledgement
test finishes preparation after the waiter times out and verifies that the
prepared state is never published.
If the handoff is abandoned, the provisional input gets a bounded release.
The worker verifies detachment when the helper needs to be stopped forcibly.
The cleanup regression reports a failed detachment together with the original
restart error and confirms that both helper processes are reaped.
These are worker and process checks with generated helper replies.

```sh
cargo test --locked --lib switching_microphones_keeps_the_ready_input_if_the_previous_helper_stalls
```

## Private PipeWire session

The 0.40.0 package-preview daemon returned `Operation timed out` when its
helper stopped forwarding EOF on the first input. The fixture kept the
native helper's PipeWire connection open until the release deadline. The
candidate daemon and helper used the same packaged WirePlumber policy. The
fixture confirmed the new helper's cleanup check succeeded for the first input.
The daemon switched to the second source and reported active capture there.
The fixture used two AUX0 sources at 48 kHz and two already-connected recorders.
An injected sink-inventory stall did not run during the Restart request.
A second run began with both inputs idle and no recorder connected. Restart
reported waiting on the new input. Recorders opened afterward measured dry
audio on the previous input and Robot on the new input. Stop also returned
the second input to dry audio.
A forced failure during Restart kept the provisional replacement helper
open past its release deadline. The daemon stopped that helper and verified
its detachment. Both recorders measured dry audio afterward and stayed
connected to their original inputs.
Once the previous input begins closing, the service no longer reports it as
processing. Restart returns the primary failure before cleanup of the
unpublished replacement. The final status includes any separate cleanup
failure. A helper fixture covers the case where the previous graph consumes
the full verification budget and replacement cleanup is also unconfirmed.
An independent detach check can also finish a switch after the previous
helper exits with an error. Readback on the replacement must come from the
same running adapter state. A cleanup warning survives subsequent settings
changes, and only a fresh detach check can make another switch eligible.
The worker returns unresolved graph identities to the service on exit.
The service refuses a new Start and automatic idle replacement until Stop
verifies those graphs. A service test clears two graph identities one at a
time and checks that the warning remains until both are confirmed. Explicit
Stop checks records it just collected, giving each graph its own deadline.
An explicit service shutdown also checks those records before acknowledging
the shutdown request. Automatic graph recovery uses the same detach check
before it opens a replacement lease.

Each direct helper reports the identity of the PipeWire core that owns the
lease before announcing readiness. A later cleanup check compares that
cookie before binding the old node serial. A different core cannot hold
the old graph, even if it recycled the serial. The private test deliberately
uses the serial of an existing node with a different name. The same core
rejects the identity mismatch and a different cookie confirms the old graph
is gone. The journal stores the connected socket even when PipeWire selects it
from an ordered list of fallback sockets. Cleanup can also confirm retirement
using the original PipeWire daemon's boot and process identity when that daemon
has exited. WirePlumber cancels a deferred attachment before acknowledging
retirement. Virtual microphone processing errors and legacy export cleanup
errors are tracked separately.
[PipeWire core identity](https://docs.pipewire.org/structpw__core__info.html).
The private fixture uses one deadline for the cookie and readiness reply. A
helper that stalls after reporting its cookie still reaches fixture cleanup.
A native helper lease test closed the prepared input before sending the
verification query. The helper exited successfully and the audio endpoints
stayed the same. A separate socket test rejected an earlier protocol before
writing profile data even though the app and service reported the same build.

| Observation | 375 Hz input tone | 305 Hz sideband | 445 Hz sideband |
| --- | ---: | ---: | ---: |
| First input with Robot | 1,799.86 | 2,699.80 | 2,699.78 |
| First input after handoff | 7,199.43 | 0.00 | 0.00 |
| Second input after handoff | 1,799.86 | 2,699.80 | 2,699.78 |
| Second input after Stop | 7,199.43 | 0.00 | 0.00 |

Amplitudes are in signed 16-bit PCM units. The source and recorder serials,
available audio endpoints and defaults stayed the same through handoff and
Stop. The private server used generated audio without physical devices.

## Cleanup when the helper fails before readiness

A direct microphone helper can attach a graph before it reports readiness.
Failed initial startup and automatic recovery now release the helper and
verify detachment. When the result is uncertain, the service keeps the
source, graph ID and available server identity for **Stop microphone** to
retry. Startup or recovery cannot open another graph while that cleanup is
unresolved. Recovery keeps the failed state visible even if Stop interrupted
the attempt.

Generated helpers cover a startup timeout after reporting the server ID,
a startup exit whose graph is confirmed detached, and a recovery exit whose
new graph is still attached. The recovery test checks that no third lease is
opened and only the unreleased graph is carried to the service.

The microphone helper identifies its PipeWire server and records the graph
in the service’s private state before it publishes the lease on that same
connection. The record contains the graph identity, source and configuration.
WirePlumber confirms retirement of the exact graph after PipeWire acknowledges
its removal and the microphone lease journal clears. Then the helper checks
that the running adapter exposes no controls for that graph. Recovery connects
to the recorded Unix socket even if the replacement service has a different
PipeWire remote. A new service can verify readable records while it reports a
separate warning for unreadable files. Legacy virtual microphone cleanup keeps
its own result. **Stop microphone** retries both pending checks.

## Original socket retirement checks

The candidate used the second entry in an ordered PipeWire socket list when
the first socket was unavailable. The service recorded the connected socket,
attached Robot to the existing input and recovered the original sound after
Stop. A separate private session kept a graph record while its original
server was still running, even though Logilux had switched to another server.
After the original process exited and its socket disappeared, Stop cleared
the record while the other server stayed up. Nine private audio checks and
968 Rust tests passed. These checks used generated audio.
