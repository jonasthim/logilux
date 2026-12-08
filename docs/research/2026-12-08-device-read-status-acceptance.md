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

Final review, hosted CI and 0.8.2 release acceptance remain in progress. This is
synthetic verification; physical hardware writes, camera/audio capture, vendor
equivalence and the separate serial I/O/microphone Stop-latency audit are not
established here. Apply revision confirmation and unsupported-field coverage are
also separate audit items. No IPC/schema change or migration was introduced.
