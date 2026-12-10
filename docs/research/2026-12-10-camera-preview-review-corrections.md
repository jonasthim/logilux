# Camera preview review corrections

The single fresh review of `9762ef0..9e6001a` holds the preview release. It found
six Important issues: late subscription during navigation, helper parent-death
startup, truncated JPEG acceptance, capture-format restoration, optional ioctl /
mode fallback, and compact preview/control interaction. Extended color-field
validity was also raised to Important because it can reject usable formats or
produce incorrect colors. Probe error detail and the Off illustration are
deferred minor findings. No corrected-candidate acceptance is claimed here.

## JPEG completeness: component correction verified

A new generated 64×64 RGB regression checks real scan truncation, rather than
only a damaged header. The complete JPEG and trailing buffer padding decode;
one-byte, half-scan and missing-EOI inputs must fail. The baseline accepts all
five negative cases, including truncated scans with a forged EOI. Log:
`target/webcam-preview-review-jpeg-red.log`.

A bounded SOI/segment/SOS/EOI walker initially rejected missing final markers,
but two forged-EOI cases still failed the regression. Both direct zune-jpeg0.5.15 strict mode and a
measured jpeg-decoder0.3.2 alternative also accepted those cases. Those attempted
dependency changes were removed, rather than treating a passing subset as a fix.
Logs: `target/webcam-preview-review-jpeg-{strict,alternate,framing-partial}.log`.

A separate generated-image probe of the installed libjpeg-turbo API with
`TJFLAG_STOPONWARNING` accepts complete/padded JPEG and rejects all five negative
variants, including premature scan termination with EOI. Its result is recorded
in `target/webcam-preview-jpeg-turbo-probe.json`. That measurement led to the
current native correction. A fresh RAII decoder uses pinned vendored
libjpeg-turbo through turbojpeg-sys1.2.0, stopping on warnings. Pixel count is
limited before decode, dimensions must match negotiation, output is checked and
tightly allocated RGB, intermediate memory is limited to64MiB and progressive
scans to100. The vendored build uses the no-backing-store allocator; its source
errors instead of writing image buffers to temporary files. The isolated helper
still caps address space at512MiB and disables core/collector dumps. These are
separate bounds, not a single allocation guarantee.

Ten decoder tests pass, including small1×1/8×8 scans, RGB/grayscale, missing
standard Huffman tables, valid buffer padding, malformed entropy, header limits
and resizing. A new helper test first fails against the old product decoder by
publishing malformed pixels, then passes with the correction. It verifies Error
before any Frame, unchanged sequence0, buffer requeue and exactly one release.
A valid JPEG still publishes and stops with cleanup acknowledgment. All15 helper
parent tests pass (the child entry remains intentionally ignored). Logs:
`target/webcam-preview-review-jpeg-{native-green,integration,helper-behavior-red}.log`.

The exercised test ELF contains the native decoder symbol and has no shared
TurboJPEG dependency. The codec is linked statically; CMake/NASM are added to
documented development and CI build tools, with explicit vendor/static settings
for official builds. The license generator preserves the Rust binding's pinned
upstream MIT/Unlicense copies and vendored C BSD/IJG notices across439 resolved
crates. Final release-binary linkage, packages and the rest of the review fix pass
still require validation. No physical video was used in these checks.

## Parent ownership before exec: component correction verified

The native factory captures the expected owner PID before fork and installs
`PDEATHSIG=SIGKILL` plus the parent check in `pre_exec`, following the existing
audio path. Only the signal-safe syscalls run there. The helper-side hardening
remains for direct entry; the retained creating thread still lives until reaping.

The new owned-subreaper regression runs the actual native factory with a compiled
inert helper. It consumes Hello and suspends before installing any helper-side
guard, then the proof kills its owner. The old factory leaves the helper alive;
the corrected factory kills it with SIGKILL and the proof reaps it. The fixture
opens no camera. Its isolated owned group also cleans up the negative test, and
is disarmed after both processes are reaped so it cannot signal a reused ID.
Logs: `target/webcam-preview-review-startup-owner-{diagnostic-red,green}.log`.
The initial compile-only failure is not counted as behavioral evidence.

## Navigation and subscription: component correction verified

The UI now holds a navigation transaction through route/snapshot changes and
their final preview reconciliation. The worker must acquire the same permission
before sending Hello, with a cancellable wait and a bounded write. It releases
permission before reading frames or requesting a repaint. A page change cancels
the pending worker while permission is held, so it cannot authorize capture in
the middle of the UI pass. Dropping that worker remains cancellable under the
held transaction.

A new regression first observes an unwanted subscription against the old worker
and then passes with synchronization. All nine client tests pass. Generated
native navigation-only and close-only flows also pass on both private X11 and
Wayland displays: each delayed lease expires with zero opens, frames or active
sessions. Neither flow presses Stop before navigating or closing; the dirty
close flow preserves its confirmation dialog and draft. Logs:
`target/webcam-preview-review-navigation-{red,green,x11,wayland}.log`.
These are synthetic lifecycle checks, not physical camera acceptance.

## Native format and interval restoration

The kernel's [stream parameter contract](https://docs.kernel.org/userspace-api/media/v4l/vidioc-g-parm.html)
permits S_FMT to change the frame interval. Native capture now saves G_FMT and
readable adjustable G_PARM before the first S_FMT. Cleanup releases all owned
buffers, restores the saved format, then restores its interval. Failed startup
and Drop use the same path. Restoration failures retain the saved state for a
retry and prevent successful cleanup acknowledgment. Returned format and interval
identity are checked instead of assuming a successful ioctl accepted the request.

The scripted native kernel boundary reproduces the old lost format and missing
restoration error. Its corrected cases cover normal cleanup, failure before
streaming, Drop, buffer-release ordering and restoration retry. Logs:
`target/webcam-preview-review-restore-{red,green}.log`.
Forced process termination or unplugging cannot run successful cleanup, and a
driver that cannot report an adjustable original interval cannot have that
interval restored. No readable original means preview does not explicitly write
a new interval. Physical driver acceptance remains open.

## Optional ioctls and bounded mode fallback

An unsupported optional size/interval enumeration or G_PARM (EINVAL/ENOTTY) no
longer rejects an otherwise supported preview mode. The helper ranks and
deduplicates bounded modes, trying at most 16. An unusable adjusted format or
EINVAL can try the next mode; busy, disconnected, permission and I/O errors
remain fatal with their original error. The scripted regression first fails
on ENOTTY and unusable preferred MJPEG, then succeeds through supported fallback.
Positive fatal-error checks ensure those errors are not swallowed. Logs:
`target/webcam-preview-review-negotiation-{red,green}.log`.

## Extended color validity

The [single-planar format contract](https://docs.kernel.org/userspace-api/media/v4l/pixfmt-v4l2.html)
requires both EXT_PIX_FORMAT and PRIV_MAGIC before interpreting extended color
fields. The request now initializes those fields and unused bytes, setting magic
only for capable devices. The returned YCbCr encoding, range and transfer values
are used only with both conditions; other devices use base-colorspace defaults.
A regression with undefined extension bytes first fails, then passes alongside
explicit metadata and kernel-header ABI/constant checks. Logs:
`target/webcam-preview-review-color-{red,green}.log`. These generated format tests
do not establish physical color fidelity.

## Compact preview and lower control interaction

The original native 940×640 regression scrolls to Zoom and observes that Stop
has disappeared. Image now owns a separate hardware-control scroll pane; its
preview/action card remains fixed. At minimum size the card pairs metadata and
actions with a 128px letterboxed image. With a profile, the save dock is present
before the first edit. A new unit regression reproduces its absence, then passes
with the stable dock, preventing a first drag from shifting the controls.

The 32-command native flow passes on private X11 and Wayland. It scrolls to Zoom,
verifies changing generated pixels before and during a real slider drag, checks
visible Stop and unsaved state, saves the changed synthetic Zoom preference in
the expected 250–330 range, and exercises Stop and error/Retry at 940×640. Each
backend reports three opens/cleanups and two Stop acknowledgments with no active
session or physical writes. The initial ordinary click did not perform a full
slider drag; the harness now drags from an actual OCR-located control target.
No image assertion was relaxed. The first 104px arrangement failed the unchanged
moving-pixel threshold and was replaced by the compact two-column arrangement.
Logs: `target/webcam-preview-review-compact-{red,dock-red,dock-green}.log` and
`target/webcam-preview-review-complete-{x11,wayland}.log`.

The updated documentation screenshots show generated pixels, including the
lower editable control and visible Stop at minimum size. All nine flows pass on
both backends, with18 completed results, removed private state, no unexpected
errors and zero physical writes. Corrected-candidate release gates remain open.

## Combined correction checks

After the JPEG and startup-owner changes, all-feature tests pass
577 cases and headless tests pass 449, each with33 intentionally ignored
helper/benchmark entries. Strict all-target/all-feature Clippy and formatting
pass. Logs: `target/webcam-preview-review-two-fixes-{full,headless,clippy}.log`.
At that checkpoint the compact-layout finding and corrected release/package
gates were still open; these counts do not establish full preview or1.0 acceptance.

After navigation and native format/rate/color corrections, all-feature tests
pass 588 cases and headless tests pass 460, each with33 intentionally ignored
entries. Strict all-target/all-feature Clippy and formatting pass. The native
kernel-boundary cases separately exercise optional size, interval and G_PARM
errors; fatal errors remain fatal, and restoration waits for buffer release.
Logs: `target/webcam-preview-review-native-{full,headless,clippy}.log`.
The compact-layout correction is described above. Corrected release/package
gates remain open. After the layout and stable dock change, all-feature tests
pass589, headless remains460 (backend source unchanged), and strict Clippy passes.

## CI Stop-before-first-frame input

Exact-head CI run48431584554 failed the preview recovery flow: OCR of Starting
and Stop took longer than the fixture's three-second first-frame delay. Thirty
frames arrived before the actual click. This was an invalid assumption about
automation speed, not evidence that Stop had failed after being clicked.

The revised 27-command flow waits for the subscribed session, captures Starting,
and immediately clicks the same button using its previously observed OCR target.
It then checks the captured Starting/Stop text after cancellation. Both X11 and
Wayland pass locally with four opens/cleanups, three Stop acknowledgments and
zero delayed frames delivered. Positive UI and exact ownership assertions remain
in place; the deadline and zero-frame assertion were not relaxed. Logs:
`target/webcam-preview-ci-timing-{x11,wayland}.log`. Corrected exact-head CI remains
required after the product fixes.

All seven Important product corrections are implemented and covered by the
regressions above. They do not replace corrected-candidate package, exact-head CI
and publication validation. The baseline package
matrix and local AppImage passes are preserved in the [delivery checkpoint](2026-12-10-camera-preview-delivery-acceptance.md),
whose binaries cannot be promoted. Physical acceptance and the original full 1.0
goal remain open.
