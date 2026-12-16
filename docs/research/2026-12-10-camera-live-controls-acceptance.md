# Live camera control development acceptance

This note retains the development and review checkpoints for 0.13.0/IPC13,
separate from preview recovery in 0.12.1. The completed publication, actual
asset checks and downloaded native acceptance are recorded in the
[published 0.13.0 receipt](2026-12-10-0.13.0-release-acceptance.md). Statements
about pending delivery below describe their historical checkpoints. None is a
physical camera or complete vendor-equivalence claim.

## Review correction pass

One whole-branch review identified five Important issues. The correction pass
binds queued writes to the connection generation returned by a hardware read,
drains pending topology before mutation, and verifies the retained node/USB
identity before and after native IO. Equal model, port and control value do not
substitute for the observed connection. The USB identity includes enumeration
and filesystem lifetime data; it is not a guarantee against undetectable kernel
or external changes between individual queries.

Read and write operations now share the owned helper manager, its two-second
absolute command/reply/exit deadline, one-second cleanup allowance and busy
ownership until reaping. CameraControls cannot block the ordinary service thread
on driver IO. Exit first observed after the deadline is uncertain, even if the
child exited successfully. Read replies carry validated metadata and connection
identity; old-generation replies cannot authorize new writes.

Verified mode changes return the native pre-write metadata snapshot. Undo retains
readable dependent manual baselines from that snapshot, not an earlier GUI cache,
and restores mode before those values. An uncertain mode write whose dependent
baseline is unknown remains an explicit incomplete restoration; it cannot report
success by restoring only the selected mode. This conservative case offers Keep
editing or an explicit leave-camera-changes decision.

History is scoped to the source profile. Save-and-switch, edited-copy creation,
delete, duplicate acknowledgement and external profile removal preserve or resolve
owned preview history before changing the editor. Delete follows a successful
restore acknowledgement. Exact Save retires submitted display overrides even for
verified no-ops; newer gestures remain intact.

Every behavioral correction has an observed failing regression followed by a
passing check. These include native versus cached baseline, mode-only Discard,
Save grouping, unresolved dependent values, profile isolation, late exit, queued
topology, reconnect binding, bounded reads and deferred deletion. Consecutive
verified history compression is deferred: very long sessions may require more
restore operations. No second review or claim of physical/vendor parity follows
from these tests. The release must still pass exact-head hosted packaging and
actual downloaded AppImage checks.

## Reversible desktop controller

Slider/toggle/menu gestures coalesce over 75 ms, one live command in flight.
The last observed value becomes the command's checked baseline; fresh metadata
updates automatic/manual flags. Reverse-order undo preserves mode dependencies.
Uncertain writes retain potential undo history, stop queued edits and require a
successful nonempty fresh read. Detected external changes and new connection
epochs preserve the draft rather than force an old value.

Exact Save acknowledgements commit only their matching history boundary. Discard
waits for in-flight work and restoration before clearing the draft, switching the
editor or closing. Keep editing cancels remaining restoration; a failed restoration
has an explicit leave-camera-changes option. Unedited rows show hardware, while a
newer gesture survives old readback. This is not an atomic system-wide camera lock;
a crash or power loss cannot guarantee restoration.

Observed targeted checks cover coalescing, one-flight, reverse order, already-restored
no-ops, automatic/manual re-enablement, navigation, profile/connection changes,
uncertain reads, save boundaries and App save/discard/switch/close behavior. A
reconnect/close regression first failed an assertion, then passed after fencing
restoration completion by connection epoch. Native QA exposed a nonempty integer
menu decode failure in tagged control replies; the full generated camera menu
roundtrip reproduced it before the decoder correction. No host camera was opened.

## Verification after review corrections

Full all-feature checks pass **690 passed, 0 failed, 35 ignored**; headless checks
pass **517 passed, 0 failed, 35 ignored**. Strict all-target/all-feature Clippy,
formatting and the all-feature app/helper build pass. Installer staging passes
three checks and release packaging passes four. All 12 final live-control flows pass on both private X11 and Wayland displays:
24 flows / 374 commands, including mode-only restoration of exposure 10 after
automatic mode changes it to 25, and missed-notification reconnect with zero
writes by the old connection intent. Both compact BRIO read flows pass 14 commands
each, retaining the two-read/zero-Apply assertions and visible controls/preview.
All reports have no fixture errors, no physical writes, removed private state and
zero retained preview sessions. Updated screenshots use this matching IPC13 build.
All nine existing preview flows also pass on each backend (18 flows / 338
commands). Combined final source acceptance is **42 flows / 712 commands**, plus
the two BRIO read flows / 28 commands. The first combined Wayland shell session
reported termination after its last case had already produced a completed clean
report; a standalone final visibility rerun exits successfully with all 18 commands.
The X11 combined chain exits successfully. No report is accepted without its
complete command count and cleanup assertions. Exact-head hosted/package and
actual-download checks remain delivery gates.

## Hosted menu OCR correction

Exact-head package run 48547002951 passes, including clean-distro installation
and pinned AppImage read/write helper lifetime. Rust run 48547002982 passes every
prior step and all 12 X11 live flows, then fails to locate Manual Mode in the
Wayland mode flow. Its generated screenshot shows the menu open and the target
visible. Full-page OCR misses the text; sparse-text segmentation finds the exact
item in that same image. This is a harness failure, not evidence of a camera
write failure. A preserved [generated fixture](../../tests/fixtures/ui-camera-mode-menu.README.md)
first fails its exact-target assertion, then passes with the sparse-text fallback.
The fallback keeps exact matching and menu coordinates; hardware and cleanup
assertions remain intact. Both affected flows pass on both private backends (four flows / 66 commands),
with no errors, physical writes or retained private state/preview. New exact-head
hosted CI must pass before delivery. The earlier failed run is not reported as green.

## Desktop checkpoint verification (before review corrections)

At the pre-review checkpoint, all-feature tests pass: **667 passed, 0 failed, 35 ignored**. Headless:
**508 passed, 0 failed, 35 ignored**. Strict all-target/all-feature Clippy and
formatting pass. The 26 focused desktop camera cases include existing preview
routing plus the new live controller, rendering-value/default-order and App
persistence/restore tests. The nonempty menu transport roundtrip passes.

The actual native GUI passes the generated-video core flow on private X11 and
Wayland: 17 commands per backend, no errors, no physical writes, private state
removed and preview active count zero. The same flow against published 0.12.1
fails because the slider leaves the generated camera at brightness 128. The new
flow changes actual fixture camera state and displayed frame pixels before Save,
then restores the original value and pixels with Discard. Screenshots are in
[desktop design](../desktop-design.md). Ten live-control flows per backend now pass (152 commands each): immediate
slider-to-frame change and reverse Discard, rejected/uncertain write recovery,
Save boundaries, navigation, disconnect/reconnect, minimum-size controls,
automatic/manual modes, held old replies versus newer saved gestures, and
restoration before clean close. All 20 flows/304 commands have no fixture errors,
zero physical writes, removed private state and no retained preview. The close
fixture explicitly permits only state assertions after its expected clean exit.

Older preview regression flows exposed a truncated compact dock status; the label
is shortened to “Unsaved camera preview”. All nine existing preview flows also
pass on each backend (18 flows/338 commands), including no-profile/unread controls,
startup cancellation, recovery, navigation, close and visibility. Combined source
acceptance is 38 flows/642 commands, with no physical writes or retained private
state/preview owners. Fresh review and published package checks remain release gates.

A previous intermediate run exhausted the project's build-cache space, producing
linker bus errors and a headless CLI startup timeout in
`shipping_cli_creates_and_reloads_profile_without_database_seeding`. Only this
project's disposable incremental cache was cleared. The final full/headless runs
above pass, including that CLI case. QA now uses a separate copy of the complete
app/helper pair so a later headless build cannot overwrite the GUI test executable.

## Single adjustment core (historical checkpoint)

A new Rust control operation queries fresh metadata before attempting a write.
Unavailable controls or invalid values are rejected before a set call. Once set
is attempted, failures are classified as uncertain rather than a proven rejection.
Success requires exact current-value readback, followed by refreshed metadata
that still contains the requested value. This refresh also carries automatic-mode
flags for the later UI controller.

The native adapter owns the file returned by existing physical-node verification.
Query, set and readback use that same retained file; none reopens the earlier path.
Path-based control reads retain their existing API, and saved-profile Apply is
unchanged at this checkpoint. The final adapter runs only in the bounded
control helper, never the desktop or ordinary service thread.

Eleven new tests first fail with assertion failures against a no-op interface
scaffold. After implementation those eleven and all five existing control tests
pass. They exercise ordering, rejected writes, initial-query failures, attempted
write/readback failures, mismatched readback, lost/contradictory later metadata and
fresh automatic-mode flags. The scripted IO replaces the external driver; it does
not establish physical camera acceptance. Strict all-target/all-feature Clippy and formatting pass. Full all-feature tests
pass: 623 tests, with 33 external cases ignored. Headless checks pass: 490 tests,
with the same 33 external cases ignored. These checks cover the unwired core, not
the unfinished desktop live-control flow.

## Initial core checkpoint (historical)

At this checkpoint helper/IPC/UI delivery remained open. Those interfaces are now
connected on the development branch; generated desktop acceptance, review and
published-asset checks remain the release gates. Release 0.12.1 remains frozen.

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

## Reversible-preview backend (historical IPC12 checkpoint)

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

## Stage the executable replacement fixture in a separate process

The native camera helper suite intermittently returned `ETXTBSY` in the
executable replacement test. A controlled replay with a generated
executable showed that a writer inherited by another process can block
execution through the retained descriptor after the old path is replaced.
Once the writer exited, the retained descriptor ran the original
executable and the pathname resolved to the replacement.

The fixture now stages both executables in separate copy processes that
close before the test pins the original descriptor. It replaces the path
atomically and still verifies the original helper's reply. This exercise
uses generated replies and opens no camera.
The corrected helper suite passed 12 repeated runs with 16 test threads.

## Confirm Discard after an unconfirmed mode write

A desktop-state regression reproduced an incomplete Discard after the camera
reported the original mode and all stable writable settings. The helper had
returned an uncertain outcome with a native pre-write snapshot. The development
build validates that snapshot and uses it to check the verified readback after
restoring the mode. It completes Discard only if the stable writable settings
match exactly. A second case left one manual setting different and confirmed
that Logilux kept the draft without writing that setting. Losing the entire
pre-write snapshot still leaves restoration incomplete.

Generated X11 and Weston Wayland fixtures each changed wide dynamic range,
lost the first readback, refreshed controls, and restored the mode with
Discard while the preview stayed open. Separate runs covered ordinary uncertain
slider writes, driver-advertised processing controls and stabilization with
zoom restoration. A generated StreamCam in disposable CachyOS 7.3.8 and
6.18.67 LTS guests failed one read after an extension-unit write through the
real UVC driver. The service returned its pre-write values with the uncertain
outcome, accepted a fresh read and verified restoring the mode while the
original preview session kept delivering frames. The guests used no physical
camera. Physical behavior during control-read failures remains open.
