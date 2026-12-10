# Live camera controls design

User requirement: changing Image values should change the actual camera picture,
without Save/Apply as a prerequisite. This is separate from preview frame recovery.
Existing Rust controls query and validate native V4L2 values; current desktop edits
only a profile draft. The user now reports that repeated StreamCam preview starts
and explicit saved Apply work after the 0.12.1 update. This is a user report on one
camera; no agent-operated camera measurement or access was authorized.

Approach: explicit typed per-control request/reply, service fresh inventory and
verified retained camera FD; driver work in an owned deadline-bounded child using
the pinned matching app, never reopen a resolved node. Reuse existing helper
ownership/death guard and nonblocking transport where suitable, with bounded JSON
control payloads rather than modifying the video frame protocol. One command in
flight, latest desired value coalesced per control. Old selection/profile/device
connection replies cannot update current UI proof or overwrite newer edits.
No automatic resends after disconnect or stale identity; a timeout after S_CTRL
means outcome unknown, invalidate readback, query before further writes.

Single child request should validate device identity, requested control and value
against fresh metadata on the retained FD; S_CTRL then G_CTRL exact readback;
return fresh control metadata so automatic/manual enable states update. Child
parent-death guard and explicit stop/reap/kill bounds remain required. Ordinary
service thread may wait only a strict bounded command interval; preview owner
runs independently. No unbounded pipe readers or unreaped subprocesses.

Desktop: slider/toggle/menu changes edit the draft and enqueue live control intents.
Readback proves hardware only for the exact target/control/value/epoch; it never
marks the full profile revision applied. The user's explicit follow-up requires
**Discard to restore the camera**, superseding the earlier draft-only-discard
builder choice. Save persists the profile and commits the previewed changes only
after the exact save acknowledgement; a rejected save retains restoration history.
Keep the existing profile requirement for editing; preview remains independent.

Each live command includes the last observed current value. Native validation
must reject a detected mismatch before attempting a write, and requires a readable
baseline. Verified replies report the actual previous value. Keep successful
changes in reverse-restoration order. Consecutive history compression is deferred
after review; long editing sessions may require more restoration operations. This preserves manual/automatic mode
ordering when undoing a series of edits. An uncertain command retains a potential
restoration step from its checked expected baseline, then stops queued edits.
Discard checks that the current value still matches the last previewed value
before restoring its predecessor; a value already at the predecessor is a verified
no-op. Detected external changes are preserved and reported. These query/set checks
are not an atomic system-wide camera lock.

Discard is asynchronous and clears profile edits only after restoration finishes.
Do not silently close/switch profiles while a restoration is pending. A disconnected
or changed connection cannot receive old restoration commands; report unrestorable
changes explicitly rather than claiming success. Never replay a failed uncertain
write automatically. Show “Previewing changes” and the existing Discard/Save actions,
with clear restoring/failure state. Saving or an explicit successful Apply commits
only the matching preview history; newer edits arriving during Save stay pending.

Use current values only updates the draft, without sending writes. Use defaults
updates the draft and deliberately enqueues values only for controls writable in
the current snapshot; manual defaults precede auto-mode defaults, so enabling an
auto mode does not first disable a queued manual control. Every write revalidates
fresh metadata. A control made unavailable before its turn is visibly rejected;
never force its flags or silently claim the batch applied. Ordinary Apply still
works for explicitly saved profiles and retains saved-revision proof semantics.

Coalescing debounce75ms; one live command in flight per GUI and at most one owned
control helper per service. Use existing readings connection epochs plus a local
editor/selection generation and unique intent ID. Clear unsent commands on profile
switch, device disconnect, navigation away from Image or worker failure. An in-flight
write may already have reached the camera; fence its UI result and never claim
navigation rolled it back. A newer gesture stays pending until the old command
finishes, then only its latest value is sent. No repeated submission per render.

Reject direct UI ioctls (freeze risk), autosaving whole dirty profiles on slider
movement (unexpected persistence), or software image filters (not real controls).

Verification: scripted FD/IO control validation and stale-node tests; owned child
success/failure/stall/oversize/parent-exit/reap; service wrong type/missing/replaced
device and typed response tests; UI coalescing/new edit/late reply/navigation/
profile/disconnect/unknown-result cases; generated preview pixels change with fake
hardware control replies in private X11+Wayland. Never access host camera during QA.
Docs/synthetic screenshots in same change, new IPC/build versions as appropriate;
physical control and StreamCam acceptance remains explicit, not inferred from mocks.

Helper command policy: absolute2s execution/response deadline plus up to1s cleanup
confirmation; one bounded response up to existing IPC MAX_MESSAGE. Launch retained
app FD (including AppImage after parent client exit), PDEATHSIG with pre-fork parent
identity check, no shell. Successful protocol response requires normal child exit
and matching device/control/value/intent. Verified outcome includes exact readback
and refreshed controls; rejected outcome before S_CTRL proves no attempted write.
Missing/malformed/late response, child crash, mismatched readback or failure after
S_CTRL is an uncertain outcome. Stop queued edits, invalidate camera proof and
require a fresh successful read before any subsequent live command. No automatic
retry of uncertain writes. If SIGKILL cannot immediately reap a driver-blocked
child, retain an explicit cleanup owner, reject new control commands, count it as
active work for upgrade/shutdown policy and return a visible pending-cleanup error;
never leave an unowned child or block the ordinary service thread waiting forever.

Preserve constructors/embedded factory injection by adding an injectable control
helper factory alongside preview factory. Driver IO trait permits scripted exact
retained-FD ordering tests without host nodes. The native helper independently
re-resolves the requested physical camera and opens/validates one FD; controls
listing and setting use that same FD. Do not change the existing saved-profile
Apply path solely to make this new API work.

Design checkpoint: no product code built from this yet. Detailed module names,
factory trait layout and synthetic test organization are left to the builder.
One builder check identified no consequential omissions. The independent camera
recovery release remains frozen at105e420f00f6ab97ea0359e60d8c51d0a603e149.

Builder check camera_live_builder_check: “nothing important left”. No scope
questions outstanding; user delegated how-it-is-built through ongoing loop.

## Final review refinements

IPC13 adds an observed connection token to commands and read replies. Native
checks bind that token to the retained node and USB enumeration/lifetime before
and after IO; queued topology is drained before forwarding mutations. Camera
reads use the same bounded owned helper as writes, including cleanup activity.
Verified replies carry the fresh pre-write metadata so mode-only changes retain
dependent manual baselines. Unknown dependent values after uncertain mode writes
remain explicit restoration failures. History is scoped to its source profile
across copy/delete/switch; exact Save clears only submitted display overrides.
The original interface sketches below/above are historical; the shipped Rust
interfaces and acceptance note describe the completed implementation.
