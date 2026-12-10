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
