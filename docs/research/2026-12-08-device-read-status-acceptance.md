# Device read-status acceptance

The initial regression reproduced an empty successful camera reply retaining old
controls and verified proof. The observation model now replaces that vector and
records the new read time without granting image-control proof for an empty list.

Focused model checks also cover targeted read failure, receiver versus child
invalidation, empty receiver replacement, observed disappearance/reconnect and
changed HID endpoint identity. Cached hardware values and proof retire; timestamps
remain at the last successful explicit observation. A new successful read restores
only its scope. Snapshot polling cannot grant proof or renew read times. Ordinary
battery/status-description changes do not count as a replaced connection.

Four actual App-event regressions reproduced failed-read cache retention,
wrong-target/variant acceptance, unrelated/duplicate receiver entries and an
Apply report for another device clearing pending settings. They pass after
request validation and scoped observation. Expanded save-switch/copy regressions
also caught the new guard bypassing existing save-retry cleanup; putting those
operation guards first fixed both failures. Dirty drafts and unrelated readings
remain intact throughout failure and successful retry.

The41-command native sequence passes on X11 and private Weston Wayland, with
six camera reads, zero Save/Apply/macro/microphone operations and both supported
window sizes. It covers nonempty→empty→retry, failure→retry and dirty-draft
retention through disconnect/reconnect. The full221-command/80-image native
matrix passes. All292 Rust tests and213 headless tests pass; strict Clippy,
formatting, two packaging contracts, OCR selectors, Python compilation and
actionlint pass. Current screenshots live under `docs/images/v0.8.2/`.

Final review found four additional failures and their regressions pass after one
fix pass. Registry-to-readings coverage distinguishes missing optional receiver
identity enrichment from a conflicting known identity. Endpoint replies must have
canonical parent/slot/unit IDs, unique slots and the known transport; child reads
cannot authorize another child. Known snapshot adapters distinguish Centurion and
HID++ response families. An unexpected Start response releases pending state and
allows retry, just as Restart does. All298 Rust tests and strict Clippy pass. The automatic review also reproduced
identity loss on a partial HID++ read; the added regression passes after keeping
prior known identity until a conflicting snapshot retires its values.

Two smaller review items are deferred: the new recovery sequence checks small-window
visibility but performs retries at 1280x800, and unused `live_camera`/`live_headset`
fields still duplicate successful observations. Neither field has a current reader.
Hosted CI and 0.8.2 release acceptance remain in progress. This is
synthetic verification; physical hardware writes, camera/audio capture, vendor
equivalence and the separate serial I/O/microphone Stop-latency audit are not
established here. Apply revision confirmation and unsupported-field coverage are
also separate audit items. No IPC/schema change or migration was introduced.

Delivery: PR10 merged0e19c4a; final full pushCI48102033310 and package/install-remove
CI48102051458 passed. The redundant PR Rust run was cancelled after verifying its
merge tree exactly matched the tested source tree; no failed test was bypassed.
Release48104997249 published0.8.2. All9 downloaded assets passed manifest and GitHub
digests/sizes, tag/source/archive/AUR/notes verification. Downloaded AppImage
help and native41 read-recovery flows passed on X11 and private Weston Wayland,
with six reads and zero writes/capture. Local and remote feature branches deleted.
