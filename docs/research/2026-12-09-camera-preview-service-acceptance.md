# Camera preview service acceptance

This records the service checkpoint. The later [desktop preview acceptance](2026-12-10-camera-preview-ui-acceptance.md)
supersedes its unfinished-desktop status; physical and release acceptance remain separate.

Development source 0.10.0/IPC10 adds StartCameraPreview and a correlated device,
session and abstract-socket descriptor. Frames stay outside ordinary JSON RPC.
Profile schema5 and published 0.9.0 artifacts remain unchanged. The desktop
controller and live preview are still unfinished; no physical camera was opened.

## Ownership and authentication

The service resolves each Start against fresh camera inventory. A lease reserves
one camera, accepts one subscriber and expires after three seconds without one.
At most four leases exist; duplicate/nil sessions, non-cameras and conflicting
camera ownership fail. A random abstract socket avoids filesystem path limits.
The worker checks Linux SO_PEERCRED and a matching Hello before spawning any
producer. Abstract sockets have no useful filesystem permissions, so the
[credential check is required](https://man7.org/linux/man-pages/man7/unix.7.html).
An invalid handshake can be rejected without spending the remaining valid lease.

The retained session thread spawns the helper and owns it through reaping. This
preserves the creator-thread lifetime required by the helper's parent-death
signal. The native factory pins the selected executable file, using the running
app via `/proc/self/exe` by default, then executes its inherited FD. A package
upgrade cannot redirect an existing service to a replacement app at the old
pathname. Its independent control reader observes Stop/EOF while ordinary service
requests are blocked. Only complete validated helper frames are forwarded;
startup and live reads have absolute five/three-second deadlines. Each output
packet has a 200ms deadline. A packet already being forwarded may finish within
that bound after Stop, preserving alignment for the final acknowledgment.

Stop requests graceful child cleanup, then kills an unresponsive child and checks
reaping within a one-second target. Stopped follows confirmed exit. An interrupted
outgoing frame cannot receive an embedded terminal packet; that connection closes
after cleanup. A cleanup timeout reports pending when possible, retains the owner
thread and camera reservation, and keeps checking actual exit. Manager shutdown
signals all owners first. Service teardown retains its instance lock until every
preview owner has been joined. Preview reservations and pending owners count as
active work for bootstrap inspection, automatic idle replacement and shutdown.

Only bootstrap inspection defaults the new activity field for known older
services that never supported capture. Ordinary old IPC9 requests are rejected;
bootstrap1 shutdown remains supported. No schema migration was added.

## Executed boundaries and remaining acceptance

The manager tests first failed at the missing module. An additional cancellation
during producer creation reproduced Error instead of Stopped, then passed after
the startup handoff handled cancellation. Twelve parent tests use actual abstract
sockets, generated producer children and an owned subreaper. They cover lease
expiry/zero opens, incomplete/wrong handshakes, session limits, two cameras,
pixel preservation, delayed exit before Stop acknowledgment, startup cancellation,
peer loss, nonreading consumers, malformed/wrong-session/crashed/stalled producers,
forced kill/reap, manager drop and actual Service-owner crash. The crash fixture
uses the real service socket/RPC and Rust backend injection to deliver generated
pixels before killing the service process and collecting its helper's SIGKILL
status in a dedicated subreaper. It checks the helper's parent and suspends only
that owned helper before the crash, isolating parent-death signaling from a
valid graceful exit on EOF. A zero-budget stop-all
case reports pending and rejects reuse until the real child is reaped.

The executable replacement test first ran the replacement and lost the selected
app's response. After pinning, it still executes the selected ELF after its old
pathname is replaced. Its deliberately impossible camera ID returns the original
app's missing-camera error; it never opens a physical video interface.

An initial full run passed while a headless crash-proof status assertion failed
without child diagnostics. After adding diagnostics, 320 targeted runs and three
whole session-suite runs did not reproduce its precise cause. The controlled
crash fixture now checks a specific signal path and retains diagnostic output;
this is not a claim that the original failure's exact cause was observed.

The SO_PEERCRED unit test queries actual socket-pair credentials and compares both
the real and an incorrect expected UID. It is not a separate-user login test.
Likewise, retained ownership on a genuinely uninterruptible kernel driver remains
a physical acceptance boundary; the pending case uses an owned live process.

Real private service RPC tests return a lease, reject stale inventory on the next
Start, prevent idle shutdown while reserved, and confirm lease Stop while a
separate ordinary request is demonstrably inside a blocked inventory backend.
That fixture uses an owned sleeping process, not a video driver. Explicit service
shutdown also removes an unused reservation before returning success. These
checks do not prove physical camera Start/Stop latency or vendor equivalence.

Commands are in [CONTRIBUTING](../../CONTRIBUTING.md). Local evidence is in
target/webcam-preview-{sessions,service}-*.log and
target/webcam-preview-executable-replacement-{red,green}.log. Final controlled
full 561/headless 437 tests, strict all-target/all-feature Clippy and formatting
pass. Four packaging contracts and three installer checks pass. The 33 ignored
entries include child dispatchers and separate private audio integration cases;
they do not establish physical acceptance. Native desktop preview, physical
camera acceptance and final release/package acceptance remain the next tasks.
