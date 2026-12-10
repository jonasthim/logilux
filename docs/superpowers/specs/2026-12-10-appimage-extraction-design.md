# Concurrent AppImage fallback extraction

## Intent and authority

Make concurrent fallback launches of Logilux dependable within the existing
installer/release scope. The user authorized continued native implementation,
verification, documentation, merge and release cycles without approval pauses.
This is a reliability correction, not a new product feature. Implement on named
branch `fix/appimage-concurrent-extraction` in the existing checkout.

The [actual-image reproduction](../../research/2026-12-10-appimage-fallback-concurrency.md)
establishes a shared-writer failure in the pinned open-source runtime. Three
controlled schedules fail with Text file busy; sixteen ordinary overlaps succeed.
The attempted cleanup-deletion reproduction does not establish that second bug.

## Approaches and chosen design

A lock around a shared extraction cache needs separate lifetime/refcount handling
and can serialize independent windows. An AppRun wrapper executes after the
conflicting writes and cannot prevent them. Choose a unique private extraction
directory per fallback launch, created by `mkdtemp` under the selected TMPDIR.
This trades shared-cache reuse for independent ownership. It preserves FUSE's
existing path and the original AppImage's portable-state/argument behavior.

Build the pinned AppImage/type2-runtime source at
`fedfad51acc2860b2916a1eef32ba4a500ff31ef`, applying a small recorded patch.
Vendor the original runtime/build inputs and MIT notice, with source hashes;
do not include any proprietary Logitech implementation. Use a disposable
rootless container locally and Docker in Actions, never host chroot/packages.

## Runtime contract

- Keep the content-identifying prefix if useful, but add an unpredictable unique
  suffix using `mkdtemp`; the new extraction root must be mode 0700.
- Only that launch writes/removes its root. A peer can exit while the first app
  and its sibling helper remain usable. Normal success/failure removes the root;
  honor the existing explicit NO_CLEANUP diagnostic behavior.
- Trace the emitted runtime's currently ineffective cleanup before correcting
  it. The source passes zero descriptors to nftw; establish the actual cause
  using the same libc/build environment, not source inference alone.
- Clean owned partial extraction on extraction/fork failure. Do not follow
  symlinks during cleanup, and preserve sibling/outside temporary paths.
- Preserve original APPIMAGE, ARGV0, APPDIR, arguments including spaces, portable
  `.home`/`.config`, child exit codes and upstream child-signal result. Do not
  add signal-forwarding or SIGKILL garbage-collection promises in this change.
- Preserve normal FUSE behavior. Verify it in a private mount namespace when
  available; explicitly retain an open acceptance limit when it is unavailable.
- Preserve the existing separate daemon TMPDIR/supervisor, pinned camera-helper
  descriptor and elevated setup wrapper. GUI/session daemon remain unprivileged.
- No schema/IPC change (IPC 13). Target patch release 0.13.1; do not mutate old tags,
  published notes or asset bytes. No host audio/device/profile/service changes.

## Build and provenance

`scripts/build-appimage-runtime.sh` builds into a supplied output directory using
`CONTAINER_ENGINE` (default docker), with source/build output mounts only. A
pinned Alpine 3.21 image and upstream dependency archive hashes define inputs.
Retain source/patch hashes, exact builder identity, compiler/libc/dependency
versions and output digest in `runtime-build.json`.

`scripts/fetch-appimage-tools.py` retains its existing call interface, fetches and
verifies official appimagetool, and invokes the runtime builder. Its tools.json
record must label the runtime as locally built/patched, with its actual output
digest, upstream commit and build provenance. Do not attach the official binary's
asset ID/digest to a custom executable. Keep official tool identity separate.
Package runtime notices/source recipe with the existing license material.

## Verification and delivery

1. A tracked Linux Python harness runs against actual AppImages with private
   HOME/state/TMPDIR and only help/fixture work. Controlled held-writer scheduling
   must expose baseline failure, then prove a peer succeeds with the fixed image.
   A missed writer observation is not a pass; bound/retry observation and fail if
   it never establishes the intended descriptor/interleaving.
2. Verify cold/warm overlap, unique roots/mode 0700, peer-exit/helper continuity,
   owned cleanup and outside sentinel retention. A minimal fixture AppDir covers
   original path/argv/portable state, nonzero exit, child signal, NO_CLEANUP and
   extraction/start failure without changing the product CLI.
3. Keep the existing appimage_lifetime, device-access authentication/cancellation,
   user-unit upgrade and clean distro installation/removal gates. Add concurrent
   fallback acceptance to package CI against the actual rebuilt AppImage.
4. Verify source/patch/binary provenance and notices; reject mislabeled or
   mismatched runtime metadata. Run relevant packaging contracts, actionlint and
   existing private desktop checks. Rust product behavior is unchanged apart
   from its version and an outdated extraction comment; no new DSP tests needed.
5. One independent whole-branch review after implementation; address actionable
   findings, verify final/main/package gates, merge and clean both branch copies.
   Publish 0.13.1 with authored notes, verify actual downloads/native flows and
   update documentation. Full 1.0 compatibility/physical gates remain open.

The original runtime source, build/dependency audit and baseline receipts are
retained at `.analysis/appimage-concurrency-20261210`; the published release
record is separate from this not-yet-implemented design.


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
