# Live camera controls implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans for native execution; one fresh whole-branch review after implementation and verification.

**Goal:** Camera Image controls affect the physical camera immediately, with exact readback and bounded driver isolation.
**Architecture:** Typed per-control IPC backed by a retained-app control child. A desktop controller debounces/coalesces changes and fences intent, editor and connection generations. Saved profile Apply stays distinct.
**Tech Stack:** Rust, existing V4L2 ABI, Unix pipes/poll, egui, generated private desktop fixtures.
**Spec:** [Live controls design](../specs/2026-12-10-camera-live-controls-design.md).

## Global constraints

- Debounce75ms, one GUI live command in flight, one owned control child per service.
- Absolute2s command deadline plus up to1s cleanup confirmation. Retain ownership if reaping remains pending; reject new writes and prevent idle upgrade.
- Fresh physical identity; one verified retained FD for query/set/readback. No camera format/stream changes in the control child.
- Uncertain writes are never automatically retried; invalidate proof and require a fresh read.
- Save persists profile and commits matching preview history. Discard restores prior camera values before clearing profile edits; preserve detected external changes and report partial/failed restoration. Existing profile requirement remains.
- No host camera/audio/service/profile/VM access during QA. Synthetic screenshots only. Preserve runtime branch/stash and published0.12.1 artifacts.

## Review focus

- An older readback arriving after a newer gesture cannot overwrite the newer draft or claim its value applied.
- A stale device path/connection cannot receive queued writes after reconnect or navigation.
- A driver stall or child continuing to emit data cannot renew the absolute deadline.
- An uncertain write cannot trigger queued retries or whole-profile applied proof.
- AppImage helper remains executable after GUI client exit/package replacement; blocked cleanup remains owned and prevents another helper.

### Task 1: FD-bound control operation

Files: modify src/camera.rs; create src/camera/control.rs and tests/camera_control.rs.
Interfaces: ControlIo::controls(&mut self)->Result<Vec<CameraControl>>,
ControlIo::set(&mut self,id:u32,value:i32)->Result<()>,
ControlIo::current(&mut self,id:u32)->Result<i32>.
Adjustment enum Verified{previous:i32,controls:Vec<CameraControl>}, Rejected{message:String},
Uncertain{message:String}; serde on outcomes.
`adjust(io:&mut impl ControlIo,id:u32,value:i32)->Adjustment` implements fresh
validation, attempted write, exact readback and refreshed metadata. Native IO owns
one file returned by existing open_capture; factor controls_on_file without
changing the existing path-based public API or saved-profile Apply behavior.

- [x] Write `adjustment_validates_before_write`, `readback_failure_is_uncertain`, `metadata_refresh_failure_is_uncertain`, `one_file_owns_query_set_readback`, `flags_and_range_are_revalidated`; observe failing tests with the missing API/old behavior.
- [x] Implement the interfaces and retained-FD native adapter, preserving existing node identity checks; verify unavailable controls perform zero writes.
- [x] Run `cargo test --locked --all-features --test camera_control --test camera`; capture actual results and commit the focused implementation/tests with parity/progress notes.

### Task 2: Bounded owned helper and typed service IPC

Files: create src/camera/control_helper.rs and tests/camera_control_helper.rs;
modify src/main.rs, src/service.rs, src/protocol.rs and service upgrade activity accounting.
Interfaces: `ControlCommand{device_id:String,intent:Uuid,id:u32,value:i32,expected_current:i32}` and
`ControlReply{command:ControlCommand,outcome:Adjustment}`. Internal
`camera-control-helper` reads one bounded command on stdin and returns one reply.
`ControlHelpers::execute(command:ControlCommand)->Result<ControlReply>` owns pinned
app executable, child, absolute deadline, capped response and cleanup. An injectable
factory enables generated children. `Request::SetCameraControl(ControlCommand)` and
`Response::CameraControl(ControlReply)` are versioned IPC; select next release/IPC
numbers from the actual merged main, not from stale plans. Bump Cargo+lock and
write new release notes. Do not ship a partially wired public operation.

- [x] Write helper regressions `stall_cannot_renew_deadline`, `oversize_or_mismatched_response_is_uncertain`, `owner_exit_kills_child`, `cleanup_pending_rejects_another_write`, `retained_app_survives_replacement`; observe the missing/incorrect behavior.
- [x] Implement command parsing/normal exit acknowledgement, pre-exec parent-death guard, exact response matching and bounded kill/reap. Retain pending cleanup in explicit owned state; include it in active-work upgrade/shutdown policy.
- [x] Add service tests `wrong_device_type_never_spawns`, `fresh_disconnected_inventory_rejects_write`, `control_reply_binds_exact_command`; expose injectable control factory without changing existing preview-only constructor semantics.
- [ ] Run helper/service/protocol/upgrade affected tests plus headless/full suites and strict Clippy/fmt; record actual results and commit docs with implementation.


### Task 3: Desktop live intents, readback and honest persistence

Files: create src/desktop/camera_live.rs; modify src/desktop/{camera.rs,mod.rs,readings.rs,device_results.rs,shell.rs,worker.rs} and affected model/fixture tests.
Interface: CameraLive state owns editor/connection generation, desired controls,
last gesture time and one ControlCommand. Methods enqueue(target,epoch,editor,id,value,now),
next(now)->Option<ControlCommand>, complete(command,outcome), invalidate(target).
Choose concrete target/context struct names in implementation, keeping exact intent
matching in device_results before readings/proof mutation.

- [ ] Write controller cases for75ms debounce,100gestures coalescing, one-flight, reverse restoration order, already-restored no-op, automatic/manual dependencies, save-boundary history, failed restoration preserving drafts, close/profile-switch waiting, late reply versus newer edit, profile switch, navigation, disconnect/reconnect, uncertain outcome requiring fresh read and empty/failed fresh reads.
- [ ] Implement live enqueue from slider/toggle/menu and deliberate defaults, while Use current remains draft-only. Manual defaults precede auto-mode defaults; validate every queued write fresh.
- [ ] Show applying/readback/rejected/uncertain state without claiming whole-profile Applied. Refresh automatic/manual flags from successful current replies. Preserve newer drafts on old replies, and retire queued writes on context changes.
- [ ] Camera Discard restores tracked values in reverse order using expected-current checks, then discards profile edits. Keep checked restoration history across Save until its exact acknowledgement, preserving newer edits. Display preview/restoring/partial-failure state. Guard close/profile switch while restoring. Update README/parity/desktop/progress with exact behavior and synthetic screenshots in the same commit.
- [ ] Run controller/readings/device-results/save/apply/reconnect tests; full/headless/Clippy/fmt; commit after actual passing output.

### Task 4: Native acceptance, delivery and full-goal continuation

Files: generated camera live control fixtures/acceptance under tests; focused acceptance note, docs/releases notes and release documentation.

- [ ] Add generated source/control fixture whose frame pixels follow verified fake hardware state. Verify slider without Save changes frame, explicit rejection does not fake success, automatic mode unlocks manual controls, late readback preserves new gesture and preview Stop remains reachable at minimum size.
- [ ] Run native X11/Wayland flows using private displays and matching fixture IPC/build, including no-profile preview, navigation, close, disconnect and uncertain-write recovery. No host devices opened. Record command counts, zero physical writes, stopped preview and private-state cleanup.
- [ ] Obtain one fresh whole-branch review, address Critical/Important findings with affected checks, and explicitly rule on scoped-aside behaviors/minors.
- [ ] Final hosted CI/package checks, merge expected head, delete both feature branches preserving runtime work. Stable Actions release, actual nine downloads/source/notes/layout and downloaded native checks; update published README and focused receipt.
- [ ] Resume preserved AppImage runtime integration and remaining existing-scope1.0 work. Never claim physical StreamCam acceptance or full vendor equivalence from synthetic tests.

Self-review: all five review-focus cases map to named Task 1/2/3 tests and Task 4 native/lifetime checks. No extra feature scope or migration requirement. Implementation is on a separate named branch; release0.12.1 remains frozen at105e420.
