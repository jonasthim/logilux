# Upgrade and device-read reliability implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans.

**Goal:** Recover idle old daemons on upgrade, read supported device values automatically, and make the frameless window resize through normal user drags.

**Architecture:** Versioned read-only inspection plus owned upgrade transaction, desktop scheduler over existing getter adapters, native resize hit regions. No new hardware setters or automatic capture.

**Tech Stack:** Rust/std/libc/egui; existing Python/Xvfb/Weston QA plus a private window manager for real resize acceptance.

**Spec:** docs/superpowers/specs/2026-12-08-upgrade-autoread-resize-design.md.

## Global constraints

- Candidate0.8.4 / IPC8 / schema5; caller/service package versions checked before mutation. Bootstrap version1 read-only info/conditional idle shutdown/explicit Shutdown only. No migrations or downgrade of a newer service.
- Active/unknown work is never silently stopped. Legacy7 idle upgrade quiesces its socket before the final idle check; owned rollback/recovery and bounded startup are required.
- Processed udev USB/hidraw/video4linux events wake discovery immediately; coalesce bursts with a bounded debounce, keep periodic status/fallback refresh. Auto-read existing supported adapters on connect/reconnect and30s freshness; one in flight, selected first, retry2s/5s then manual Retry; no writes/capture or draft replacement.
- Late old-connection replies cannot populate new observations. Snapshot polling itself never renews proof.
- Keep frameless header/minimum940×640. Test actual native resizing in private displays; no host input/audio interruption.
- Preserve EQ branch + target-parser test stash, preview branch + codec stash. One final fresh reviewer per branch; current docs and all-nine-asset release acceptance required.

## Review focus

- Replaced executable/new GUI must not silently reuse old discovery, mutate through a mismatched client, or downgrade a newer service.
- Two upgraders, queued legacy work or a killed upgrader must preserve the correct socket, active processing and profile database.
- Failed/empty/late automatic reads must not fabricate proof, overwrite drafts or retry indefinitely.
- Receiver metadata/children must not create duplicate auto loops; unsupported models must remain truthful.
- Edge drags must resize under real owned window managers, leave nearby controls usable and respect maximized/minimum state.

## Task 1: Service identity and upgrade transaction

Files: src/protocol.rs, src/client.rs plus focused new client upgrade helper, src/service.rs, error.rs, worker.rs/mod.rs/shell.rs and client/service/upgrade tests; version/fixture updates.

Interfaces: ServiceInfo{build_version,protocol_version,voice_active,macro_active}; read-only inspection returns kernel peer/socket identity and upgrade eligibility. ensure_service upgrades only a proven older idle peer. Explicit restart takes the reviewed peer identity. Normal requests include client version and replies include service version; reject mismatch before dispatch.

- [ ] Add failing same-protocol mismatched-build mutation, missing metadata, bootstrap/legacy Shutdown and client error-classification tests; observe RED.
- [ ] Add ServiceInfo/ShutdownIfIdle, build guard and IPC8/version0.8.4. Keep service shutdown per instance in tests; signals remain process-wide.
- [ ] Add failing idle/active/unknown/newer/concurrent upgrade, socket rollback/SIGKILL recovery, source executable and AppImage-lifetime tests; implement the owned transaction and bounded launcher.
- [ ] Integrate worker error/upgrade state and explicit Restart action; show connecting/upgrade/failed service states accurately. Preserve active processing unless explicitly approved in the product flow.
- [ ] Pass targeted/headless/fmt/Clippy, document upgrade evidence and commit.

## Task 2: Automatic read lifecycle

Files: desktop worker/hotplug helper and package dependencies, new desktop auto-read helper, readings.rs/mod.rs/shell.rs, device_results.rs, protocol/service adapter, pure scheduler/App tests and native fixtures/flow.

- [ ] Test processed udev USB/hidraw/video4linux event wakeups, burst coalescing, monitoring failure fallback and worker teardown. Use the maintained udev crate with build/runtime package dependencies updated. Then reproduce initial/reconnect/periodic scheduling, selected priority, retry cap, stale completion and receiver-enrichment cases with a fake clock.
- [ ] Add AutomaticReadDevice routed only to existing getters; add connection epochs and result validation. Keep observation/draft boundaries and one in-flight request.
- [ ] Add automatic status/refresh/retry labels, suppress success-toast spam; retain full fake-IPC logs and dedicated auto-read assertions while updating existing explicit-workflow baselines.
- [ ] Run new native auto-read and existing device/microphone/profile flows on X11/Wayland, update relevant docs/screenshots and commit.

## Task 3: Native resizing

Files: new desktop window-chrome helper and tests, viewport setup, native-session/resize QA and CI dependencies.

- [ ] Add failing edge/corner native-command tests and actual private-window-manager drag acceptance.
- [ ] Implement native BeginResize hit strips/cursors, max/fullscreen checks and explicit resizable viewport; preserve minimum/header and adjacent controls.
- [ ] Run true resize flows on owned X11/Wayland desktops, minimum/maximized and click regression checks; update synthetic screenshots/docs and commit.

## Task 4: Delivery

- [ ] Full/headless/fmt/strict Clippy, native regression/resize/auto-read, packaging/Actionlint checks; authored0.8.4 notes and parity/progress current.
- [ ] One fresh final branch review, one regression-tested fix pass, ledger rulings/minors; push/green CI/package checks.
- [ ] Merge/delete branches, publish0.8.4, verify all nine hashes/frozen source/notes and downloaded AppImage upgrade/read/resize acceptance.
- [ ] Archive only this plan's scratch; resume committed EQ work with IPC9 and retain preview work. No premature1.0 claim.
