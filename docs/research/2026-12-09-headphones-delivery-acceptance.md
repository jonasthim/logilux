# Headphones and native-audio local delivery acceptance

This is the historical local-candidate checkpoint. Corrected CI, immutable
publication and downloaded-byte acceptance are now recorded in the
[published 0.9.0 receipt](2026-12-09-0.9.0-release-acceptance.md).

**Date:** 2026-12-09. **Scope:** Local release candidate built from
32cc2ca439f54f908ba726f5d61c2b72faa2e723. This supplements
[application audio acceptance](2026-12-09-native-voice-source-integration-acceptance.md).
At this local checkpoint, final CI and published-asset acceptance remained required.

The subsequent whole-branch review below is complete. CI and published-asset
acceptance remain open at this checkpoint.

A subsequent forced-quantum check found and corrected live microphone data loss;
see [the corrective measurement](2026-12-09-native-voice-source-integration-acceptance.md#corrective-live-buffer-boundary-check-before-merge).
The32cc2ca binaries below predate that fix and cannot be promoted. Final CI must
rebuild the corrected source and rerun package validation before publication.

## Build and package inputs

Both release executables were compiled with Rust1.98.1/Cargo1.98.1, all desktop
features enabled, in an isolated Ubuntu22.04 build image. The build used that
distribution's PipeWire0.3.48 headers/libraries and glibc2.35. Optimized character,
high-pass and native-limiter tests all pass: 28 cases. ELF version inspection
finds maximum required glibc2.35 for logilux and2.34 for logilux-audio; both load
against the build distribution's libraries.

The immutable build-image ID is
814e905645ad417e3d329506a2ebd8a3fbd33c2168c6bf69f9e276b95ec6385a.
Packaging adds the file utility in image
04bd28610da4abbe56b74ae8b704ba43daac8f67e0c0f4d76549150e4b3a09b3.
The initial local build lacked rustc on PATH for libudev's probe; correcting the
container environment fixes that setup failure without modifying dependencies.
AppImage tooling also required file in the clean image, now declared explicitly
in the release workflow and guide.

Debian, RPM, portable tar and AUR recipe payloads include the same app/helper
pair. The AppImage uses the checksum-verified official tools already recorded in
APPIMAGE_TOOLS.json. No modern PipeWire library was bundled against older SPA
plugins. Local files, hashes, image IDs and UI results are recorded under
target/release-0.9.0-candidate-32cc2ca/candidate-build.json.

## Installed packages and portable setup

The complete scripts/validate-packages.sh run exits0 against the actual candidate
artifacts, using disposable containers:

- Ubuntu22.04.5 LTS: native deb, native UI, AppImage UI and persistent-daemon
  extraction lifetime, policy repair/cancellation, removal and portable policy.
- Ubuntu24.04.5 LTS: the same native and portable checks.
- Fedora45: actual RPM installation, unprivileged native UI, rpm verification and
  removal of both binaries and device policy.
- Arch Linux: checksum-pinned local AUR recipe build, .SRCINFO comparison, package
  installation, unprivileged native UI and complete removal.
- A separate fresh Ubuntu24.04 container exercises successful administrator
  setup: attacker-controlled extraction cache is ignored, the privileged cache
  is root-owned/private, fixed policy is installed and the owned cache is removed.

Every installed package executes logilux-audio --version. The portable lifetime
check verifies that the helper remains beside the daemon after the client exits.
Device-access files are installed and removed through normal package setup;
portable setup preserves administrator masks and reports deferred activation in
containers. No host udev policy, installed service, profiles or devices are changed.
These are package/setup/UI checks, not physical audio tests or AUR registry
publication. Actual generated-signal routing has separate older/current-stack
acceptance.

## Native desktop

The actual all-feature release binary passes the 85-command graph and 10-command
mode scenarios on private X11 and Weston Wayland sessions. Both1280×800 and940×640
are exercised: drags, keyboard/numeric edits, presets, exact saved values and
saved/running revisions, Start/Update/Stop, retry, Stop during pending startup,
onboard/playback mode separation and microphone isolation. All four fixture
results report successful completion, no errors, no physical writes and removed
private state. Wide X11 and narrow Wayland captures were visually inspected.

The service is synthetic IPC for these desktop tests. Worker/service behavior is
covered separately by the seventeen real private application audio cases; the UI
fixture is not end-to-end microphone capture or an end-to-end Stop latency proof.
Screenshots remain synthetic and the documented layout is unchanged.

## Workflow verification and remaining publication

Actionlint initially rejected the checksum discovery/output pipeline with
SC2094. Assembly now enumerates assets before opening SHA256SUMS, passes the
fixed sorted array to sha256sum and requires eight payload files. The actual
shell block rejects0,7 and9 payloads, accepts8, excludes a stale manifest and
correctly handles a spaced filename. The prior empty directory incorrectly
produced a successful checksum of stdin. No ShellCheck suppression was added.
Actionlint and the three private-audio configuration guards pass.

Evidence: target/release-0.9.0-build-path-fixed.log,
target/release-0.9.0-package.log, target/release-0.9.0-appimage.log,
target/release-0.9.0-install-matrix.log and the candidate's ui-* fixture results.
The source-code full500/headless376 checks remain recorded in application
acceptance; this local build's optimized28 do not replace them.

The local candidate precedes later workflow/documentation commits and is not a
published release. Final CI must build the reviewed main commit, publish all nine
frozen assets with authored notes and matching source, and verify downloaded
bytes/AppImage behavior. Full1.0 remains open: physical/acoustic verification,
vendor DSP equivalence, the reported onboard EQ mismatch, preview and other
unfinished device behavior are not closed by package installation.

## Whole-branch review

One fresh read-only review covered 914a2ea..1e702fa across production, native
FFI/lifecycle/PCM, desktop/state/IPC, packaging and evidence. It found no Critical
or Important issue. The one Minor finding identified four contradictory current-
status statements left after transport/delivery acceptance; those now link to
the completed stages while preserving historical investigation details.

The reviewer independently reran 51 pure audio cases, three installer and four
staging packaging checks, inspected the full/headless and native receipts, and
reported a clean checkout/diff. One explicitly opt-in replay remained skipped.
No additional review seat or implementation changes were requested.

Executor rulings preserve every declined boundary: physical audio/hardware/real-
seat ACL checks and the onboard mismatch remain open; complete vendor DSP and
other1.0 work remain in the full goal; non48kHz/layout combinations need runtime
evidence; KWin/GNOME/GPU and end-to-end UI/service Stop latency are unverified;
CI/publication/download and AUR registry status require their actual delivery
results; unchanged hardware protocols and preserved preview work are not closed
by this branch. None is silently waived or counted as full1.0 completion.
