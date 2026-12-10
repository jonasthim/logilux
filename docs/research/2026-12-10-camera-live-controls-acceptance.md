# Live camera control development acceptance

This work is separate from preview frame recovery in 0.12.1. The desktop still
edits camera profile drafts and requires Save/Apply. The new control core is not
yet connected to service IPC or the UI, so it does not claim live slider behavior.

## Single adjustment core

A new Rust control operation queries fresh metadata before attempting a write.
Unavailable controls or invalid values are rejected before a set call. Once set
is attempted, failures are classified as uncertain rather than a proven rejection.
Success requires exact current-value readback, followed by refreshed metadata
that still contains the requested value. This refresh also carries automatic-mode
flags for the later UI controller.

The native adapter owns the file returned by existing physical-node verification.
Query, set and readback use that same retained file; none reopens the earlier path.
Path-based control reads retain their existing API, and saved-profile Apply is
unchanged. This blocking driver adapter is intended only for the next bounded
control helper, never the desktop thread.

Eleven new tests first fail with assertion failures against a no-op interface
scaffold. After implementation those eleven and all five existing control tests
pass. They exercise ordering, rejected writes, initial-query failures, attempted
write/readback failures, mismatched readback, lost/contradictory later metadata and
fresh automatic-mode flags. The scripted IO replaces the external driver; it does
not establish physical camera acceptance. Strict all-target/all-feature Clippy and formatting pass. Full all-feature tests
pass: 623 tests, with 33 external cases ignored. Headless checks pass: 490 tests,
with the same 33 external cases ignored. These checks cover the unwired core, not
the unfinished desktop live-control flow.

## Remaining delivery

The owned bounded helper, typed IPC, desktop intent coalescing, late-result and
connection fencing, persistence labels and generated native desktop acceptance
remain to implement. No physical camera was opened or modified. Release 0.12.1
contains only frame recovery; this core is on a separate development branch.

## Owned control-helper component checkpoint

The separate development helper manager now owns one child on a persistent worker,
uses one two-second deadline for command/reply/exit, caps replies at 1 MiB and
allows up to one second to confirm cleanup. Executable retention and pre-exec
parent-death guarding are tested with generated owned children. A continuously
trickling reply cannot renew the deadline. Oversized or wrong-command replies and
nonzero exits remain uncertain outcomes.

Three process regressions first fail against a no-op manager, then pass. A second
negative control using path reopening and no parent guard fails both retention
and owner-exit tests; after correcting those paths all five process cases pass.
The isolated subreaper fixture reaps only its owned children. Two ignored harness
entry points are called by the normal owning tests; they are not physical tests.
Full checks at this component checkpoint pass 628 all-feature and 495 headless
tests, with 35 ignored in each (the previous 33 plus those two entry points).
Strict all-target/all-feature Clippy and formatting pass.

Task 2 remains incomplete: pending-cleanup ownership needs its dedicated
deterministic lifecycle fixture; the native child entry point, process limits,
fresh service/child inventory validation, service activity/RPC wiring and version
bump remain to implement. Desktop coalescing and live sliders are still unwired.
No 0.12.1 asset or released behavior includes this development helper.

## Reversible-preview backend (development 0.13.0 / IPC12)

The user confirms repeated StreamCam preview and explicit saved Apply work after
the 0.12.1 update advice, then requests immediate preview with Discard restoring
the camera. That explicit choice supersedes the earlier draft-only-discard design.
No agent-operated camera access or broad physical acceptance is claimed.

Live commands now require an expected current value; the native operation rejects
a detected mismatch or unreadable baseline before a write. Verified replies report
the actual previous value. A value already at the restoration target is a verified
no-op, including inactive controls. These query/set checks are not a system-wide
atomic lock. Fifteen core cases pass after three new baseline regressions fail.

The native internal child parses one bounded command before fresh inventory and
retained-FD access, applies the existing child memory/dump/parent-death protections
and never initializes profiles or the desktop. Generated/native-no-device cases
cover deadlines, reply size, wrong operation/baseline metadata, exit status, owner
death, retained executable after replacement and command validation. A deliberate
missing-child-validation control accepts a nil intent and fails its parser test;
the checked implementation rejects it. Every native CLI test uses a fabricated
ID that cannot match a physical camera.

A deterministic process-lifecycle wrapper delays observing an actual owned child's
exit. Treating that unconfirmed cleanup as complete fails the busy-state test;
the correct manager retains ownership, refuses another write and becomes idle
only after reaping is observed. This is a scripted observation boundary, not a
physical uninterruptible-driver experiment.

Five private-service cases pass after two missing-wiring failures and one false
idle-status failure. They cover exact replies, wrong/duplicate/disconnected targets
and refusing idle shutdown while control cleanup remains active. Existing preview
backend injection keeps its semantics; control inventory/factory injection is
separate. Four desktop response-binding cases and the camera-set hotplug fence
pass after observed failures. Strict all-target/all-feature Clippy and formatting
pass. Full/headless suites are the remaining Task 2 completion check.

The GUI still uses its existing draft/Save/Apply interaction at this checkpoint.
Undo history, coalescing, asynchronous Discard and close/profile-switch handling
remain Task 3; generated desktop acceptance and publication remain Task 4. No
0.13.0 publication or complete live-preview behavior is claimed.
