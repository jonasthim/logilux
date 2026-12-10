# Camera capture helper acceptance

The preview branch contains an internal Rust capture child, dispatched before
HOME, profile storage or service initialization. It uses owned stdin/stdout
descriptors for the bounded preview packet contract. Its production factory
freshly resolves the exact selected camera and opens the identity-validated V4L2
adapter. No physical camera was opened for this acceptance. The subsequent
[service checkpoint](2026-12-09-camera-preview-service-acceptance.md) implements
leases and process ownership; desktop preview remains unfinished.

## Process and transport boundaries

Before opening a device or decoding pixels, the dedicated child lowers its soft
and hard address-space limits to at most 512 MiB, preserves tighter limits, sets
the core limit to zero and disables dumpability. The latter matters because
[piped core collection ignores RLIMIT_CORE](https://man7.org/linux/man-pages/man5/core.5.html).
The limits are observed inside generated children and an oversized PROT_NONE
mapping is rejected by the kernel with ENOMEM. No limits are changed in the GUI,
service or test parent.

The child installs a SIGKILL parent-death signal with a parent-process race
check. Linux ties this to the
[thread that created the child](https://man7.org/linux/man-pages/man2/PR_SET_PDEATHSIG.2const.html),
so the service integration must keep that owning thread alive until reaping.
Owned-process tests verify both parent-process death and creator-thread exit
after a generated frame, and collect the resulting SIGKILL status.

A valid session Hello is required before invoking the device factory. Stop or
clean EOF before Hello opens nothing. Wrong-session, wrong-direction, partial
and missing handshakes fail without opening. Hello and first-frame work share a
five-second deadline; subsequent frames have three seconds. Nonblocking control
reads and output writes check cancellation in at most 25ms polling slices;
each packet write has one absolute 200ms deadline. The independent control
reader can cancel stalled capture/output and is joined before returning.

Successful cleanup and closing the capture owner precede Stopped. Stop during
partial initialization is typed cancellation; cleanup failure stays an error.
An interrupted RGB payload receives no appended terminal packet: the parent must
buffer complete packets, confirm child reaping, then send its own Stopped reply.
Error messages are bounded UTF-8. Preview pixels are not written to files.

Blocking native driver ioctls or closes can still defeat cooperative deadlines.
The service checkpoint owns forced termination/reaping, retains pending
ownership, and counts previews as active work during upgrades and shutdown.
These generated checks do not prove physical Start/Stop latency, camera access,
frame quality, device compatibility or vendor behavior equivalence.

## Executed evidence

The missing-helper build first failed after fixing an unrelated fixture FD
conversion. The initial nine owned-child cases then passed. A new partial-init
Stop case reproduced an Error instead of Stopped before typed cancellation was
implemented. Fourteen parent tests now cover real child processes with generated
pixels, process limits, memory mapping refusal, Hello/Stop/EOF, malformed control,
initialization and cleanup failure, backpressure, interrupted payloads,
startup/live stalls, parent/thread death and the actual binary dispatch through
stdin/stdout pipes without HOME. The ignored child entry is driven by those tests.

Run the documented component and library commands in [CONTRIBUTING](../../CONTRIBUTING.md).
Full 545/headless 421 tests, strict all-target/all-feature Clippy and formatting
pass. The 32 ignored entries include the child dispatch and separate private
audio integration cases; their ignored status is not hardware acceptance.
Logs: target/webcam-preview-helper-{red,first,init-cancel-red,green,components,full,headless,clippy}.log.
The subsequent [service checkpoint](2026-12-09-camera-preview-service-acceptance.md)
changes the app/IPC together to 0.10.0/10 and owns forced termination/reaping.
