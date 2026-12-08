# Device read status stays tied to the latest observation

Continue the existing 1.0 quality goal. A successful empty camera reply currently
leaves the old control vector and verified badge visible because Readings ignores
empty vectors. Failed reads and observed disconnections also leave cached controls
available without a persistent explanation. Fix this existing read-status behavior;
saved preferences and unrelated devices must remain intact.

This is a small change to the existing UI observation model. The user has delegated
routine design/execution and authorized merge/release; no new product feature or
approval questionnaire is needed. Use the existing Rust/egui desktop, current
checkout on a named branch, and inline execution with one final reviewer.

## Approach

Keep timestamps and a short invalidation reason, but retire cached hardware values
and verified proof after a failed explicit read, observed disappearance, or changed
USB/HID endpoint identity. Successful reads replace the relevant observation,
including an empty camera list, and clear the prior failure for that target.
Periodic snapshots may invalidate old observations but must never refresh read
timestamps or grant read proof. A successful empty list records its new read time
and displays “Camera returned no controls” with a working Read controls retry.

Keeping old controls editable behind a warning would still offer ranges and
current-value actions from an invalid observation. Clearing all observations on
every poll would discard valid information and make timestamps meaningless.
Targeted invalidation preserves other devices and saved drafts while avoiding both.

Receiver reads need scope: failure of a receiver invalidates its observed children;
failure of one child leaves siblings intact. An empty successful receiver rescan
retires its old children. Successful replies must match the requested device or
receiver scope; unexpected variants, unrelated or duplicate endpoint IDs must not
grant proof or populate another device's controls. Existing Apply report identity
must also match its request before clearing its pending indication.

## UI and verification

Show a persistent short status on an affected device page, with its last successful
read time if known. Camera controls from a failed read disappear; saved profile
values stay saved, dirty drafts stay dirty, and retry remains available. No modal,
new navigation or background capture is introduced. Existing badges, controls and
layout remain otherwise unchanged and fit 1280x800 and 940x640.

Regression coverage uses real Readings/App receive logic and synthetic native IPC,
including read→empty→retry, failed read, disconnect/reconnect, endpoint replacement,
receiver/child isolation and wrong-target responses. No physical writes, audio or
camera capture, input injection on the user's desktop, personal-state changes or
preview restarts. Preserve original preview PIDs988394/988400.

This does not establish physical acceptance, vendor equivalence or global device
I/O cancellation. The serial service/client deadline and microphone Stop latency
audit remains a separate required quality investigation. Device Apply revision
confirmation and unsupported-setting coverage also remain separate audit items.

Publish a new 0.8.2 patch after review, final CI and release asset acceptance.
IPC7/profile schema5 remain unchanged; no migration is needed. Update docs/current
synthetic screenshots in the same change; published notes/assets remain immutable.
