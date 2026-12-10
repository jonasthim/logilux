# Concurrent AppImage extraction implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans for native execution task-by-task. One independent whole-branch review follows verification.

**Goal:** Remove the demonstrated concurrent fallback shared-writer failure and preserve owned extraction/helper lifetimes.

**Architecture:** Build a pinned open-source runtime with a recorded per-launch mkdtemp patch. Integrate its explicit build provenance into existing tools metadata and exercise actual rebuilt AppImages through private packaging fixtures.

**Tech stack:** Existing Python/shell packaging, upstream C runtime, private Alpine static builder, existing Docker/Podman tools.

**Spec:** [AppImage extraction design](../specs/2026-12-10-appimage-extraction-design.md).

## Global constraints

- Named branch in this checkout; no extra worktree or host packages/chroot/state changes.
- Upstream commit fedfad51acc2860b2916a1eef32ba4a500ff31ef, preserved original source/MIT notice and source/patch hashes.
- Unique 0700 extraction root beneath selected TMPDIR; clean only that owned root.
- Keep original launch arguments/environment/portable state, NO_CLEANUP, FUSE path and upstream child exit/signal result.
- Preserve existing daemon/private admin wrappers and unprivileged user processes.
- IPC 13 and saved schemas unchanged; patch release 0.13.1; old published assets/notes/tags immutable.

## Review focus

- Peer exit during a held app must not delete its executable or later sibling-helper access.
- Extraction/start errors must retire only owned partial files, never outside sentinels/symlink targets.
- Paths/arguments containing spaces and portable-home/config selection must retain exact identities.
- A controlled-write test must observe a real writable executable descriptor; a missed race is not a pass.
- Custom runtime provenance must not inherit the official binary's asset identity or silently accept tampered inputs.

### Task 1: Pinned runtime build and actual-image ownership correction

**Files:** create `packaging/appimage-runtime/` containing original pinned source,
license, build-input manifest, patch, Containerfile and private build entry point;
create `scripts/build-appimage-runtime.sh` and `tests/appimage_runtime.py`.

**Interfaces:** `scripts/build-appimage-runtime.sh OUTPUT_DIR` consumes
`CONTAINER_ENGINE` (default docker), producing executable `OUTPUT_DIR/runtime`
and `OUTPUT_DIR/runtime-build.json`. Metadata identifies kind=logilux-built-runtime,
upstream commit, source/patch hashes, exact builder/toolchain/dependencies and
the output SHA256. `python3 tests/appimage_runtime.py IMAGE --out DIR` validates
an actual product AppImage; `--fixture-image IMAGE` adds explicit fixture cases.

- [x] Record the original private-libc cleanup probe with nftw descriptor limits 0 and 32, actual libc version and real filesystem results. Retain the failed deletion hypothesis separately.
- [x] Write the actual-image controlled held-writer check, ordinary cold/warm overlap and held-helper/cleanup checks. Require observed O_RDWR descriptor, peer return0, root uniqueness/mode 0700, retained sibling access and outside sentinels. Run against published 0.12.0; observe the intended failure.
- [x] Vendor pinned source/build/license inputs with hashes. Pin the builder image by verified digest and upstream dependency archive hashes; build without host mounts beyond exact inputs/output.
- [x] Apply minimal per-launch mkdtemp/owned-error-cleanup patch and the cleanup correction established by the libc probe. Preserve existing behavior outside fallback ownership.
- [x] Build the runtime and actual product/fixture AppImages with verified official appimagetool. Run the same harness; require baseline RED/fixed GREEN, including nonzero exit/child signal, exact argv/path/portable state, NO_CLEANUP, invalid TMPDIR/start failure and symlink/outside preservation.
- [x] Verify normal FUSE in a private mount namespace if available; otherwise record the unavailable boundary without claiming acceptance.
- [x] Commit this independently testable runtime/build/acceptance deliverable and corresponding progress/parity/acceptance docs.

### Task 2: Release integration, notices and delivery

**Files:** modify `scripts/fetch-appimage-tools.py`, `.github/workflows/release.yml`,
`scripts/validate-packages.sh`, packaging/notice staging and relevant tests;
update crate version, daemon extraction comment and user/contributor/release docs.

**Interfaces consumed:** Task1 builder output/metadata and actual-image harness.
Keep `python3 scripts/fetch-appimage-tools.py` producing appimagetool/runtime/tools.json
at existing locations. The official appimagetool record retains verified API
identity. The runtime record explicitly carries kind=logilux-built-runtime,
actual digest/upstream source/patch/build metadata and no official binary asset ID.

- [x] Add provenance rejection checks using actual built bytes: modified runtime, source/patch hash or an official-binary identity on the custom record must fail. Confirm failure before connecting verified runtime metadata.
- [x] Integrate the builder into the existing fetch/build path, preserve tool-download digest validation, and stage runtime source/license/build notices with existing package notices.
- [x] Run Task1 harness against the actual rebuilt package in Ubuntu package CI. Keep lifetime/pinned-helper, user-unit upgrade, admin authentication/cancellation and distro install/remove checks; do not replace them with a synthetic metadata-only pass.
- [x] Bump to 0.13.1 without schema/IPC change and update README/parity/progress/contributor/release documentation and authored new notes. Do not edit 0.12.0 notes or assets.
- [x] Run relevant packaging/provenance checks, actionlint and private native desktop acceptance; inspect final Rust/package CI. No unrelated DSP changes/tests.
- [x] Obtain one independent whole-branch review, address actionable findings and rerun affected checks. Verify docs describe the emitted runtime and remaining limits.
- [x] Merge after final gates, verify main and remove both feature-branch copies while preserving stashes/WIP. Publish via Actions, verify actual downloaded assets/provenance/native flows and update the release receipt. Keep the full 1.0 goal active.

Builder check of the design found nothing important left. Execution remains the
user-authorized native loop; routine build choices are recorded as implementer
decisions, not attributed to the user.


Delivery sequencing refinement: camera recovery 0.12.1 is already frozen and live
camera controls 0.13.0 are independently in delivery. Choose the next unoccupied
patch release and inherit the actual merged main IPC/schema versions when runtime
integration is ready. Do not reuse the original 0.12.1/IPC11 plan values or alter
any published notes/assets. Provenance/notice staging is an intermediate Task 2
checkpoint, not completion of package/runtime CI or delivery.

Version selection after camera delivery: 0.13.0 is frozen at 005a9d6 and its
actual downloads are verified. No v0.13.1 tag exists at selection time. This
runtime iteration therefore targets 0.13.1, inheriting IPC13 and unchanged saved
schemas from the camera delivery. The earlier 0.12.1/IPC11 sketch is superseded.

Delivery completes at stable source 46b380e / release 0.13.1. Final four-distro
CI, actual downloads/runtime provenance, four native core/footer flows and the
ordinary-user runtime harness pass. The [published receipt](../../research/2026-12-10-0.13.1-release-acceptance.md) preserves normal FUSE and physical/full-1.0 limits. The broader 1.0 objective remains unfinished.
