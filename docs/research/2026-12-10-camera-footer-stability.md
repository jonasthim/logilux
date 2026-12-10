# Stable footer during live camera adjustment

## Physical report and reproduced defect

On 10 December, the user confirms that moving a camera slider changes their
StreamCam picture immediately in published 0.13.0, and Discard restores the
previous picture. This is a user-reported physical result for those two actions,
not automated hardware acceptance or complete camera behavior equivalence.
They then report that Apply blinks while dragging. No private video, screenshots,
serial numbers or personal settings are retained.

A private native probe of the actual published 0.13.0 AppImage uses generated
video and captures 12 queued/settled positions. Save alternates enabled and
disabled between live replies. Its two styles differ in width, moving Apply by
two pixels and changing the dock boundary. The 17-command probe completes with
no errors or physical writes, removed fixture state and no retained preview.

## Correction and evidence

The camera Image footer uses a constant Save button style and dimensions. Save
requires a released control drag and no queued/in-flight camera write, through
both the button and Ctrl+S. Existing draft/pending/modal/copy guards remain.
After release, a normal Save still commits one exact revision. Explicit saved-
revision Apply and verified Discard restoration keep their existing contracts.
Other pages keep their existing button styles and drag behavior.

Two semantic Rust regressions fail first: Save submits during a held drag after
readback settles, and rendered Apply text alternates between x=647.3 and x=649.3.
They pass after the correction. The rendering check also covers the actual
300-pixel sidebar allocation at 1280×800 and the 940×640 minimum, requiring
constant Apply bounds inside the viewport. All 175 desktop tests pass.

The native regression also fails against actual published 0.13.0: the queued vs
settled Apply region differs. Its intentional failure consumes 11 commands;
cleanup still removes private state and preview resources, with no physical
writes or fixture errors. It is not counted as a passing native acceptance.

The corrected build passes 692 full and 517 headless tests (35 external test
entry points explicitly ignored in each), strict Clippy and formatting. The
held-drag native flow passes on X11 and Wayland: 24 commands each, exact Apply
region equality, no Save through Ctrl+S while held, one Save after release, and
verified subsequent Discard/Stop. Both complete without fixture errors, physical
writes, retained private state or active preview.

The first Wayland attempt exposes a fixture defect: screenshot capture moves
the software pointer to the corner for OCR while the slider is still held,
writing zero into the fake control. Captures now observe the private pointer's
button state and preserve it while held. The original failed attempt is retained
and excluded; the corrected run passes without a further Rust behavior change.

All 13 camera cases pass on each backend: 26 flows / 428 commands, including
Save, navigation, disconnect, uncertain/rejected writes, automatic-mode baseline
restoration, late replies, missed reconnects, close and minimum-size controls.
Every command is consumed, with no fixture errors, physical writes, retained
private state or active preview. One fresh UI-scope review reports no Critical,
Important or actionable Minor findings. Final hosted CI/package and publication/
download gates remain required before delivery. Publication of 0.13.1 is held until this correction is verified;
its unpublished notes include both this UI change and the separately reviewed
AppImage extraction correction. Published 0.13.0 assets, tag and notes remain
unchanged. No host camera, audio routing, service, policy or package is changed
by this automated QA.


## Review scope and retained checks

The review covers the UI branch from merged runtime source 7727c96 to 88b6a0b.
Runtime/DSP and the earlier camera implementation are already separate reviewed
work; this correction does not reopen those reviews. Physical models, other
compositors/drivers and vendor equivalence remain limited to the evidence stated
above. Final hosted/package/download gates are not waived by the review.

The reviewer inspected logs rather than rerunning shared-target builds while
native acceptance was active. Its standalone build-log path was container-local;
the host mapping is `target/webcam-preview-release-build/camera-footer-build.log`,
which records successful final compilation. The implementer separately confirms
formatting with installed Rust 1.98.1. The original published-image probe input
still matches frozen SHA256
`0b425b8e88a020edf05cd642ad079a24130efc9a103d32edd1d4323d1b3162f6`.
The failed old-image and first Wayland fixture attempts remain excluded.

## Delivery

PR27 merges as 46b380e; the stable 0.13.1 workflow passes build and publication.
All nine actual downloads verify. The released AppImage passes core plus footer
on each private backend: four flows / 82 commands, exact command consumption,
no fixture errors/physical writes, removed state and no retained preview. The
[release receipt](2026-12-10-0.13.1-release-acceptance.md) distinguishes these bytes
from the separately accepted PR candidate. Broader physical limits remain.
