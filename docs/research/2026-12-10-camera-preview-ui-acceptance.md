# Camera preview desktop acceptance

Date: 2026-12-10. Development source: 0.10.0, IPC10, schema5. Published 0.9.0
artifacts and notes are unchanged. This checkpoint implements the desktop client
over the previously accepted [capture/helper/service paths](2026-12-09-camera-preview-service-acceptance.md).
No physical camera was opened during these checks.

The review-corrected source now passes all nine generated flows on both native
backends, 589 all-feature Rust tests, 460 headless tests and strict Clippy.
The full source rerun is recorded under `target/webcam-preview-review-complete`,
with orchestration logs `target/webcam-preview-review-complete-{x11,wayland}.log`.
The original Task3 counts below are retained as a historical checkpoint;
[review corrections](2026-12-10-camera-preview-review-corrections.md) and final
package/CI/publication gates remain separate.

## Behavior and ownership

Image has explicit Start/Stop and error/Retry controls, with a wide preview beside
scrollable hardware controls and a compact 128px letterboxed stage above an
independent control scroll pane. Image retains the save dock when a profile is
selected, avoiding a geometry change during the first control drag.
It is available before profile, unread-controls and empty-controls returns. The
header retains Refresh controls or Retry camera read and a compact read count.
Preview does not save/apply a profile or alter microphone state. HDR and
stabilization remain separately labelled Not built.

The dedicated client owns one worker, generation, UUID and replaceable latest RGB
slot. It validates response build/protocol/request/device/session identity and
requires the frame socket to have the same UID and PID as the inspected RPC peer.
Its 5s startup deadline includes RPC, connection, Hello and first frame; live
stalls time out after 3s. Stop can cancel RPC without subscribing to a late lease.
After subscription, it sends Stop and waits up to 1.5s for cleanup acknowledgment.
An incomplete packet or missing acknowledgment yields an error, never a false
successful Stop. Beginning a packet allows up to 200ms to complete that packet,
so terminal acknowledgment is never parsed from inside RGB payload.

Only main-thread egui code uploads the latest complete frame. Stop, error,
navigation and disconnect clear the old texture. Selection must exist in the
current snapshot; the disconnected-device display fallback cannot retain capture.
The custom minimize button and close intent cancel immediately, including while
the unsaved-changes dialog is shown. Keep editing preserves the draft and leaves
preview Off. App logic also reconciles reported visibility during hidden repaint
passes; external compositor visibility reporting varies.

## Evidence

The published 0.9.0 AppImage, with an explicitly version-matched private fixture,
first fails for missing Start preview. Seven new real Unix client tests then
cover double Start, burst/latest-only delivery, cancelled late RPC, wrong
descriptor/frame identity, retry with a new UUID, Stop before the first frame,
view changes, Drop/join, overall startup and live-stall deadlines, incomplete
frames and absent cleanup acknowledgment. Four App tests cover eligibility
without controls/profile or during ordinary work, exact snapshot selection,
navigation/close/hidden viewports and minimize intent without compositor feedback.
They preserve existing dirty/microphone state.

Both private X11 and Weston/Pixman native Wayland pass the following generated
video flows. All results have no unexpected fixture errors, no active session
after cleanup, removed private state and zero physical writes.

| Flow | Evidence per backend |
|---|---|
| Core | Two opens, two cleanup acknowledgments; actual rendered generated-color regions and changing pixels at 1280×800 and 940×640; dirty draft preserved; explicit control read still works |
| Compact controls | Three opens/cleanups and two Stops; lower Zoom slider stays editable beside visible Stop and moving video at940×640, full drag saved to the synthetic profile, stable save dock and minimum-size error/Retry |
| Recovery | Four opens/cleanups, three Stop acknowledgments and one typed startup error; Retry, navigation, Stop before the delayed first frame (zero delayed frames delivered), disconnect |
| Late reply | One expired lease, zero capture opens after cancelling Start and leaving Image |
| Navigation-only late reply | One expired lease and zero opens after leaving Image with a held response, without pressing Stop |
| Close-only late reply | One expired lease and zero opens after close intent with a held response, preserving the dirty confirmation dialog without pressing Stop |
| No profile | One open/cleanup/Stop with no profile selected, minimum-size rendering |
| Unread/empty | Two opens/cleanups/Stops, failed controls followed by actual header Retry at 940×640, then preview despite empty controls |
| Visibility | Two opens/cleanups/Stops; actual close button cancels before the dirty dialog, Keep editing retains edits, actual minimize hides the client and releases capture |

The fixture authenticates subscriptions and generates moving 480×270 RGB. It is
a Python service substitute; the separate Rust service/helper tests establish
their real implementation boundaries. Image comparison checks blue video pixels
and changing output, rather than treating a Live label as proof of display.
The compact-control regression explicitly saves its synthetic Zoom preference;
other flows assert zero unrelated Save/Apply/microphone operations. All retain
zero physical writes.

Native testing caught minimum-size read/retry information below the preview;
the header now exposes that information. Harness corrections keep exact OCR
matching while reading painted button interiors, avoid clicking dialog prose
instead of its button and keep the Wayland desktop compositor larger than the
positioned client. These were observed test-input/rendering problems, not
evidence of a camera driver failure. Cleanup errors also fail final fixture
results rather than appearing after a successful result.

At the original Task3 checkpoint, all-feature Rust tests passed572 and headless
passed444. Each had33
intentionally ignored helper/benchmark entries, whose owned parent tests run
normally. Strict all-target/all-feature Clippy and formatting pass.

Existing automatic-read, device-read recovery, video-only BRIO, save-integrity,
character-voice, microphone-restart and microphone-input native flows also pass
on both backends. Both complete 221-command page matrices pass at both window
sizes with synthetic devices and zero physical writes. BRIO's compact flow now
checks the read/preview header and actually scrolls to Brightness below preview;
its two explicit reads and zero Save/Apply/capture assertions remain unchanged.
The read-recovery flow uses the new header Retry after failure, retaining six
explicit reads and its zero-write assertions. Nine native harness unit tests,
four staged-source packaging contracts and three installer contracts pass.

Reproduce the native flows after a release build:

```sh
cargo build --release --locked --all-features
python3 tests/webcam_preview_acceptance.py --backend x11
python3 tests/webcam_preview_acceptance.py --backend wayland
```

Raw local evidence is under `target/webcam-preview-ui-*`, with orchestration logs
`target/webcam-preview-acceptance-*` and `target/webcam-preview-visibility-wayland-final.log`.
Rust logs are `target/webcam-preview-ui-{full,headless,clippy}.log`.
Existing UI results are under `target/preview-old-*-{x11,wayland}`; their orchestration
logs are `target/webcam-preview-old-*.log` (the failed pre-adjustment flows are
retained alongside the successful remaining-flow runs).
CI runs the same native flows and retains their images/logs/results on failure.
The [wide](../images/v0.10.0/camera-preview-wide.png) and
[minimum-size](../images/v0.10.0/camera-preview-940.png) documentation images contain
only synthetic profiles/devices and generated pixels.

## Limits

Physical camera frames, driver error/disconnect behavior and interactive
KWin/GNOME acceptance remain unverified. Consent for a concrete StreamCam test
has been requested; silence does not authorize capture. No private images are
saved in these artifacts. The single fresh branch review has completed; its
corrections and delivery gates are tracked in the
[review correction note](2026-12-10-camera-preview-review-corrections.md).
HDR/EIS, package/release delivery
and full 1.0 readiness remain open. Generated preview and matching vendor preset
values do not establish complete vendor equivalence.
