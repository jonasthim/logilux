# Device Read Status Implementation Plan

> Execute inline with superpowers:executing-plans; one fresh final reviewer.

**Goal:** Retire invalid device observations without losing saved preferences.
**Architecture:** Extend Readings with targeted invalidation and connection scope;
validate hardware reply targets before observation; render persistent read status
and the empty-camera state through the existing device page.
**Tech Stack:** Rust/egui, current IPC7; Python synthetic native fixtures.
**Spec:** ../specs/2026-12-08-device-read-status-design.md

## Global Constraints

No new product feature. IPC7/profile schema5 unchanged; no migrations.
Keep saved profiles/drafts, other devices and real preview988394/988400 intact.
No physical writes/capture/input injection or user clipboard/desktop access in QA.
Both1280x800/940x640; default X11 plus private Weston Wayland acceptance.
Publish0.8.2 only after final review, CI, authored notes and all9 assets verified.
Docs/current synthetic images accompany behavior; published releases stay frozen.

## Review Focus

- An empty successful read must replace old values and revoke old feature proof.
- Snapshot polling must not renew timestamps or restore proof after reconnect.
- A receiver failure or rescan must affect its children without invalidating siblings of a targeted child.
- Wrong-target or duplicate endpoint replies must be rejected before any observation changes.
- Failed reads and retries must preserve dirty drafts and keep recovery controls reachable at both sizes.

### Task 1: Targeted device observation invalidation

**Files:** src/desktop/presentation.rs; new src/desktop/readings.rs if separation
keeps the existing presentation file focused; model tests alongside that unit.
**Interfaces:** Readings::observe(&Response,SystemTime) retains existing call shape;
Readings::observe_for(Option<&Request>,&Response,SystemTime) adds request scope;
Readings::invalidate_read(&str) targets device/receiver children; Readings::status(&str)
returns an optional persistent status; connection identities track USB/HID address,
not battery/status text. Existing times stay frozen until an actual successful read.

- [x] Add failing real-model tests: nonempty camera→empty replaces vector/proof,
  targeted failure preserves siblings/time, receiver failure removes all children,
  empty rescan removes prior children, disconnect/reconnect and changed endpoint
  revoke proof, ordinary snapshot preserves values/time. Run focused tests; expect
  empty-list regression FAIL before implementation.
- [x] Implement the minimal observation model and Readings::observe_for for request-scoped receiver replacement. No snapshot grants hardware proof.
  Test fresh successful retry restores only its target, including camera0 controls.
- [x] Run focused model and full Rust suite; docs note exact boundaries. Commit
  only after GREEN and task-done records the verified command.

### Task 2: Desktop read-result integrity, native acceptance and delivery

**Files:** src/desktop/mod.rs, devices.rs, camera.rs, shell.rs tests; new
tests/device_read_ui.py; tests/native_ui.py; .github/workflows/ci.yml;
README.md, CONTRIBUTING.md, docs/parity.md, desktop-design.md,1.0-readiness.md,
progress.md, focused acceptance/images and docs/releases/0.8.2.md; Cargo version.
**Interfaces:** Consume Task1 invalidation/status APIs. device_results::validate_device_response(Option<&Request>,&Response,&Snapshot) -> Result<(),
&'static str> validates CameraControls/ProbeDevice/SetHostControl and ApplyDevice
reply identities in App.receive before
observing results; failed/unexpected read invalidates only request scope. Existing
native fixture can replace camera controls and return synthetic read errors.

- [x] Reproduce failed read, wrong-target/wrong-variant/duplicate HID++ reply and
  Apply report mismatch through real App events. Assert no proof/other-device
  pollution, no pending Apply clearance on mismatch, dirty drafts unchanged.
  Native sequence first fails against the old empty/stale-control UI.
- [x] Integrate validated/scoped observation and failed-read invalidation; render
  persistent status on device pages and “Camera returned no controls” with retry.
  Native sequence checks camera read→empty→retry, fail→retry, disconnect/reconnect,
  both sizes and zero Save/Apply/RunMacro/Start/Restart operations.
- [x] Run all affected Rust/full/headless/fmt/Clippy checks and existing native
  flows, plus new sequence on X11 and Wayland. Add explicit CI step/artifacts,
  update docs/images and authored0.8.2 notes/version. Commit after GREEN.
- [x] One fresh final review, single RED→GREEN fix pass, final CI and authorized
  merge/branch cleanup. Dispatch release, verify all9 published assets/source/notes,
  downloaded AppImage new native sequence and package provenance. Record delivery
  after implementation task completion, archive ledger/remove only owned scratch.
