# Webcam Preview Implementation Plan

> Execute inline with superpowers:executing-plans; one fresh final reviewer.

**Goal:** Add explicit live webcam preview alongside existing controls.
**Architecture:** A service-owned Rust capture helper streams bounded RGB frames
through a dedicated authenticated Unix lease; the GUI owns a latest-frame reader
and texture. Capture starts after explicit Start and subscription; lifecycle is
independent of the ordinary control queue.
**Tech Stack:** Rust/egui, native V4L2 MMAP, statically linked vendored
libjpeg-turbo via turbojpeg-sys1.2.0, binary Unix streams. The review correction
supersedes the original image0.25.10 decoder choice; see the ledger ruling and
[measured correction](../../research/2026-12-10-camera-preview-review-corrections.md).
**Spec:** ../specs/2026-12-08-webcam-preview-design.md

## Global Constraints

No unrelated product features. Explicit Start/Stop; no automatic capture/recording.
Preserve saved preferences, dirty drafts, other sessions and preview988394/988400.
No physical camera capture in QA before consent for a concrete runnable build.
Use generated frames/scripted devices/helper processes for acceptance first.
Target 0.10.0/IPC10/profile schema5; no migrations. Publish 0.10.0 with updated docs, licenses,
synthetic images, authored notes and verified nine assets. Published 0.9.0 remains
immutable; its nine-file and native-AppImage acceptance is complete. Change
current fixtures to IPC10 only with Task2's completed service contract.
Input maximum4096 per axis/8,847,360pixels/16MiB; checked decoder output allocation
64MiB and helper address-space cap512MiB. RGB preview fits1920x1080, aspect intact.
First frame5seconds; live stall3seconds; socket write200ms; cleanup target1second
with truthful pending/error when reaping cannot finish. Four sessions maximum,
one per camera. Unclaimed leases expire3seconds. No implicit camera fallback.

## Review Focus

- Start replies arriving after navigation/close must never open a camera.
- Kernel-adjusted formats, buffer sizes and malformed JPEG/headers must remain bounded and release ownership.
- A slow/disconnected consumer and Stop during startup/stall must reap its helper without waiting for control RPCs.
- Frame/session identity and device identity must stay tied to the selected camera; other windows retain their sessions.
- Preview and retry controls must accept actual input at940x640, including unread/empty controls and dirty drafts.

### Task 1: Frame contract and native capture helper

**Files:** src/camera.rs and new camera/frame.rs, decode.rs, capture.rs, helper.rs;
src/main.rs helper dispatch; Cargo.toml/lock and dependency notices; tests/camera_*.rs.
**Interfaces:** RgbFrame{session_id:Uuid,sequence:u64,width:u32,height:u32,rgb:Vec<u8>};
PreviewPacket::{Hello,Frame,Stop,Stopped,Error}; frame::read_packet/write_packet
with expected session/direction and checked fixed header. PixelFormat::{Mjpeg,Yuyv};
VideoFormat carries negotiated size/stride/colour metadata. CaptureEngine<D> owns
StreamIo, decodes/requeues buffers and finishes idempotently; NativeStreamIo uses
one identity-validated opened FD. helper::run(device_id,session_id) uses stdin
for cancellation and stdout for packets; internal CLI camera-preview-helper.

- [x] Write failing codec tests for valid RGB roundtrip and wrong magic/version,
  session, sequence, dimensions, multiplication/length, wrong direction and truncated
  header/body. Pin limits and no allocation for invalid headers. Expect missing
  module/behavior RED; implement bounded packet contract, then GREEN.
- [x] Add failing decode tests: YUYV601/709 full/limited colour goldens, row padding,
  odd width/short rows; generated JPEG dimensions/oversize/corruption. Implement
  bounded decode/downscale with pinned image/jpeg. Expect exact golden pixels and
  explicit errors, no panic/unbounded allocation. Regenerate dependency notices.
- [x] Add scripted StreamIo tests for negotiated changes, unsupported formats,
  bounds/indices/bytesused, queue-on-decode-error, cancellation and every partial
  init cleanup; C ABI check against Linux headers. Implement native MMAP and
  opened-FD identity resolution. Streaming helper starts only when invoked and
  reports bounded errors. No live camera invocation during tests.
- [x] Run focused/backend/full/headless/fmt/Clippy checks; document backend-only
  state and remaining integration. Commit after GREEN and task-done evidence.

Task1 complete: [scripted/ABI capture acceptance](../../research/2026-12-09-camera-capture-core-acceptance.md)
and [owned-child helper acceptance](../../research/2026-12-09-camera-helper-acceptance.md)
pass, with full 545/headless 421, strict Clippy and formatting. No physical camera
was opened. Task2 must retain the helper's spawning thread, enforce termination/
reaping around blocked driver calls and count previews as active service work.

### Task 2: Service-owned authenticated preview leases

**Files:** new camera/preview.rs, service.rs, protocol.rs, client version tests,
service/preview lifecycle tests, Cargo.toml/lock; all existing synthetic IPC fixtures/version docs.
**Interfaces:** Request::StartCameraPreview{device_id,session_id};
Response::CameraPreviewSession{device_id,session_id,socket_name}. VERSION10.
PreviewSessions::start(device,session_id)->session descriptor; cancel/reap/drop
retain owned helper until confirmed exit. Source factory defaults to internal
native helper; tests inject scripted producers through Rust interfaces only.

- [x] Write failing actual Unix/helper tests: Hello+same-UID/session validation,
  no-consumer expiry with zero capture opens, wrong-camera/source, duplicate/session
  caps, two-camera ownership, slow reader, stop at startup/live/stall, abrupt peer
  loss, helper crash and daemon crash. Expect RED before manager exists.
- [x] Implement random abstract sockets, credential/handshake checks, helper spawn
  after subscription, bounded complete-frame forwarding and duplex Stop. Ack Stop
  only after cleanup/reap; retain pending ownership on timeout. Stop/data-channel
  loss works independently of blocked ordinary RPCs. Exercise malformed producer
  packets and forced kill/reap through real child processes.
- [x] Wire service fresh-device resolution and cleanup/reap; bump IPC to10 and package version to0.10.0 together; update
  current clients/fixtures. Verify old shutdown1 compatibility and old IPC rejection.
  Published 0.9.0 artifact acceptance is complete; preserve that release and its
  frozen IPC9 evidence. Run full/headless/lint/package contracts; docs and commit.

Task2 complete: [service acceptance](../../research/2026-12-09-camera-preview-service-acceptance.md)
records actual Unix/owned-process/RPC verification, full 561/headless 437,
strict Clippy/fmt and packaging/installer contracts. The native factory pins its
executable across pathname replacement. Physical driver/cross-user acceptance
and desktop preview are not established by these checks.

### Task 3: Native preview controls, latest texture and recovery

**Files:** new desktop/camera_preview.rs and preview_client.rs; desktop/{mod,shell,
camera,presentation}.rs; client.rs cancellation/deadline support; tests/native_ui.py and webcam_preview_ui.py; CI/docs/images.
**Interfaces:** PreviewClient owns request generation/session, socket reader,
one latest frame and state Off/Starting/Live/Stopping/Error. Widget Start sends
StartCameraPreview through its own cancellable RPC; valid matching response starts
reader. The overall Start deadline is5seconds, including RPC; late responses cannot
connect. Keep ordinary client behavior/timeouts unchanged. Stop uses frame channel.
View reconciliation requires Page::Device + DeviceTab::Image + the camera actually
present in Snapshot (do not use current_device's last-device fallback), matching
identity, visible viewport and no close intent. Late replies/frames are ignored.

- [x] Add failing real App/client tests: double Start, late reply after navigation,
  stale frame/generation, close/minimize/disconnect, stop during pending start,
  error/retry, data backpressure and no profile requirement. Preserve mic/save state.
- [x] Implement dedicated reader/latest slot/egui texture and explicit controls,
  with preview available before unread/empty control returns. Wide side-by-side
  preview and scrollable controls; compact preview above independent controls
  at minimum size, with a stable save dock during slider edits.
  HDR/stabilization retain their unfinished labels separately from preview support.
- [x] Extend synthetic native service with authenticated generated moving RGB
  sessions. First observe missing Start/preview RED, then actual changing pixels,
  Start/Stop/failure/retry, delayed response/navigation, empty/unread controls,
  dirty drafts and disconnect. Click Start/Stop and Read controls at940x640; exact
  op/consumer/cleanup counts, zero physical capture and unrelated writes. Run on
  X11 and private Weston. Close the deferred0.8.2 minimum-size retry gap.
- [x] Run relevant old native save/character/microphone flows and full page matrix.
  Update docs/current images and explicit CI/failure artifacts. Commit after GREEN.

### Task 4: Complete preview acceptance and release

**Files:** README/CONTRIBUTING/parity/desktop-design/progress/1.0-readiness,
focused acceptance, docs/releases/v0.10.0.md, Cargo version and packaging docs.
**Interfaces:** Existing GitHub Actions publish flow; unchanged nine asset formats.

- [x] Run full/headless/optimized/fmt/strict Clippy/native/package contracts on the
  final integration; inspect real native rendering and cleanup. Prepare a runnable
  preview before asking for actual camera validation consent; continue independent
  docs/package work while waiting, without starting physical capture.
- [x] With consent, validate selected-camera frames and Start/Stop/disconnect/error
  cleanup locally, keeping private images out of repo/assets. Without consent,
  retain explicit physical acceptance status and keep1.0 gate open; synthetic
  results cannot establish physical support. Do not silently downgrade that gate.
- [x] One fresh whole-branch review and one regression-tested fix pass. Final CI,
  authorized merge and branch cleanup; publish 0.10.0 and verify all9 downloaded
  assets, source/notes/digests/AUR hash and downloaded AppImage native preview.
  Archive this plan ledger/remove only owned scratch after delivery. Continue the
  original1.0 goal and the remaining compatibility/deadline audits.


Task4 delivery closure: PR16/0.10.0 published from3ddf749; all9 actual downloads,
467 source files, notes/digests/AUR hash and18 downloaded native flows verified.
QA correction PR17 merged as0714a8c after Rust48453408247/48453448512 and package
48453448526 passed. Physical permission was not supplied; no capture occurred and
that1.0 gate remains open. Shared-TMPDIR fallback concurrency remains open as well.
The original1.0 loop continues with saved-revision Apply and vendor DSP reference
measurement; this checkbox closure does not complete the overall goal.
