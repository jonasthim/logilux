# Private AppImage extraction candidate acceptance

This is an **unreleased runtime candidate**, not a changed 0.12.0 download. The
development fetch path now builds the custom runtime and emits its distinct
provenance record. The staging checkpoint below is complete; full integration,
package/release CI, independent review and published-asset acceptance remain.

## Source and build

Seven original files under `packaging/appimage-runtime/upstream` match the Git
blobs at AppImage/type2-runtime `fedfad51acc2860b2916a1eef32ba4a500ff31ef`.
`upstream.json` records those blob identities and SHA256 hashes. The MIT notice
is retained; `runtime.patch` is separate from unchanged original source.

The patch gives each fallback invocation a unique mode 0700 mkdtemp directory,
retires its owned partial extraction after extraction/fork failure and preserves
NO_CLEANUP. Recursive cleanup uses a nonzero nftw descriptor budget and returns
failure when its callbacks cannot remove entries. It does not change the FUSE
launch branch or add signal forwarding/SIGKILL cache collection.

The private rootless builder uses pinned Alpine 3.21 image digest
`2d8a11041a92082ba21e364dec73559ce44f1de69b60fa68315f6d3774e59117`, upstream
verified libfuse 3.15.0/squashfuse 0.5.2 archives, Clang 19.1.4 and musl 1.2.5-r12.
`runtime-build.json` records all installed package versions, exact builder image,
original/source/patch hashes and the resulting runtime digest. The corrected
candidate's runtime SHA256 is
`a1bc48d9f12d8e38fccaa6b0da55990da8cf738c566bd5fd3c4db33cff7f2ae6`.
Two builds with this cached builder produce identical raw runtime bytes. In the
observed packed image, appimagetool changes only its 16-byte `.digest_md5` section;
release integration must account for that mutation when checking the embedded
runtime against its build digest.

The first builder failed because libfuse's utility installer tried mknod inside
the rootless build. Upstream's library-only utils/examples/tests options avoid
that install step; no extra privileges or devices were granted. Original
dependency scripts remain unchanged on disk; the recorded Containerfile applies
the library-only configuration and bounded compile jobs to its private copy.

## Observed failures before correction

The reusable actual-image harness first fails against the published 0.12.0 AppImage:
an observed O_RDWR partial executable held by one launcher makes a peer exit 126
with Text file busy. The first launcher resumes and exits 0. A separate idle-helper
test starts two helpers but observes only one shared extraction root.

The original libc probe explains retained directories: musl 1.2.5-r12 nftw with
descriptor limit 0 returns success without callbacks or deletion. Limit 32 visits
and removes the same owned tree. This establishes that cleanup boundary; it does
not retroactively establish the earlier failed deletion-overlap hypothesis.

After the ownership/descriptor correction, a deliberate unwritable-root fixture
still returns 0 while files remain. The upstream callback returns false/zero on
removal errors, which means continue/success to nftw. Returning nonzero propagates
the error; the corrected actual fixture returns 127. The harness tests agreement
between observed removal and exit status, allowing a future successful cleanup
repair without pinning an implementation detail.

## Rebuilt actual-image verification

The product candidate packs the unchanged published 0.12.0 app/helper payload with
the corrected runtime, using digest-verified official appimagetool. Repacking the
private extracted AppDir initially failed because upstream extraction created
mode 0700 directories; only the private candidate copy is normalized to 0755 for
packaging. Frozen published files and extracted originals are unchanged.

`tests/appimage_runtime.py` passes against that rebuilt candidate:

- Three observed held-writer interleavings: all peers execute help successfully;
  owned extraction is removed afterward and the outside sentinel is preserved.
- Four cold and four warm concurrent help launches: all succeed without warnings,
  leave no extraction and create no user state.
- Two idle helpers receive distinct private roots. After peer exit, the first
  app and paired audio helper remain usable. Stop-before-Hello acknowledges and
  cleanup removes only owned roots; a symlink's outside target is preserved.
- Eleven fixture checks: exact spaced/Unicode arguments and original identities,
  portable home/config, relative ARGV0, nonzero exit, upstream child-signal result,
  explicit NO_CLEANUP retention, failed exec, invalid extraction, missing TMPDIR,
  actual fork failure under a child-only process limit and reported cleanup failure.

No camera Hello is sent, so the camera factory never runs. No audio stream,
device configuration, user profile or host service is opened/changed. Fork limits
apply only to the fixture child, not the shell or any existing process.

Receipts/logs are under `target/appimage-runtime-{red-012,helper-red-012-diagnostic,fixture-red-final,green-final}`
and `target/appimage-runtime-build-cleanup-errors`; the libc probe is under
`target/appimage-runtime-libc-probe`. Earlier failing build and candidate records
are retained separately. The [design](../superpowers/specs/2026-12-10-appimage-extraction-design.md)
and [plan](../superpowers/plans/2026-12-10-appimage-extraction.md) define remaining delivery gates.

## FUSE boundary

Private user/mount namespace attempts cannot validate normal FUSE here. Host-root
helper ownership is unmapped in the first probe; a trusted helper copied only
inside the ephemeral namespace passes that check but mounting returns EPERM.
Neither attempt opens the app through FUSE. No host mount, helper installation
or privilege change was attempted. Normal FUSE desktop acceptance remains open;
the fallback checks above do not establish it. Full 1.0 readiness is unchanged.

## Task 2 provenance and notice staging checkpoint

Nine tests use the actual built raw runtime and packed candidate. Changed raw
bytes, embedded code or other reserved sections, source/patch hashes, upstream
identity and official binary asset IDs are rejected. Only the observed 16-byte
`.digest_md5` field may differ in the packed prefix. Its location is obtained
from the actual ELF and checked independently with readelf in the tests.

Native/AppDir and generated AUR staging now retain the original runtime source,
MIT notice, patch, manifest and build recipe plus full musl/libfuse/squashfuse/
Zstandard/zlib/mimalloc notices. Source URLs and hashes are preserved in
[the notice source record](../../packaging/appimage-runtime-license-sources.json).
All eight notice texts match their original-byte SHA256 values. A failing package
assertion for missing source/notice material passes after staging changes; all
five packaging and three installer checks pass without host installation.

The development fetch entry point keeps the official appimagetool asset record,
invokes the builder and validates actual output bytes before creating a distinct
custom runtime record. This does not yet complete Task 2. Package CI must run the
actual rebuilt AppImage ownership/fixture harness and existing daemon/helper/
admin/distro checks. Version/IPC selection must follow the independently delivered
camera branch; old published notes/tags/assets remain immutable. Normal FUSE,
whole-branch review and published-download acceptance remain open.


Development workflow wiring now runs actual packed-prefix verification and all
nine provenance tests, builds the launcher boundary fixtures and requires the
actual-image concurrent/lifetime/fixture harness as the ordinary QA user on both
Ubuntu baselines. Installed source/license notices are required on all native
package baselines. The container command bodies are quoted stdin scripts so their
variables expand inside the disposable container. These wiring changes still need
actual rebuilt-package CI after the camera branch lands; static lint is distinct
from that execution gate.


The runtime branch now inherits the delivered 0.13.0 camera source/receipt and
selects 0.13.1 with IPC13 and unchanged saved schemas. Rebase resolution changes
only documentation; all ten runtime implementation/test/workflow blobs match their
previous verified checkpoint. The original source/patch/raw build inputs remain
unchanged. The next actual package CI must validate the new product version with
the rebuilt runtime; the older 0.12.0-payload candidate is not that acceptance.


A second staging regression fails while the static libfuse source is absent.
Native/AppDir and generated AUR staging now retain the complete original 3.15.0
source archive, verified against the pinned upstream SHA256
`70589cfd5e1cff7ccd6ac91c86c01be340b227285c5e200baa284e401eea2ca0`.
The original LGPL/GPL notices remain inside it. The runtime C source, mount patch,
build recipe and archive are available together for rebuilding/relinking. This
source payload is outside the runtime build-input directory; the compiled raw
runtime and its already verified build inputs do not change.


## Whole-branch review and correction pass

One independent whole-runtime review finds the RPM's explicit manifest omits 14
new staged source/recipe/notice/archive files. An actual private native-package
regression builds Debian successfully, then fails RPM with those installed-but-
unpackaged files. After explicitly owning both runtime documentation trees and
the notice files, the real RPM builds and its queried payload contains every
staged regular file. Six packaging tests complete in the private ordinary-user
container, with the separate Arch makepkg case skipped there; native/AUR staging
and makepkg metadata checks are also available on the host as documented.

The first ordinary-user container run emits RPM database warnings because its
default database location is on the read-only source mount; package generation
and package-file querying still exit successfully. No database is installed on
the host, and no staged-file or artifact assertion is bypassed. The actual-product
release CI remains required. This fixture uses inert app/helper payloads; it is
not a newly built 0.13.1 AppImage acceptance claim.

The new runtime tests and fixture tree now trigger the package workflow on PRs.
Stale contributor fetch-path wording is corrected. Fresh 0.13.1 product/package
CI, published assets and normal FUSE acceptance remain distinct open gates. The
single review and its correction pass do not reopen delivered camera/audio code.


## Actual rebuilt-package CI

The first 0.13.1 package run (48566759228, source c7b0aa4) builds the actual
AppImage and verifies its recorded runtime prefix. Both Ubuntu baselines pass
three controlled writer overlaps, cold/warm parallel launches, two owned helper
roots and all 11 launcher/error fixtures. Fedora then fails the installed-source
assertion. The RPM payload already contains the files: the minimal Fedora image
sets `tsflags=nodocs`, excluding `%doc` during installation. Package QA now clears
that container-only flag for the product install, matching the existing Ubuntu
container documentation inclusion. This preserves the source/notice assertions;
it does not waive them or change the runtime. Final corrected package CI remains
required before merge/publication.

The same Fedora image digest as the failed hosted run
(`a7d72ba2745b100a3351087472e5ee7b2450af7cf331e7673007e3817612839c`)
confirms `tsflags=nodocs`. In a fresh private container, the corrected command
installs the actual downloaded c7b0aa4 RPM, retains the runtime source/notices and
exact pinned libfuse archive, passes `rpm -V logilux` and removes the package
cleanly. The container is removed afterward; no host packages or policy change.
ShellCheck and relevant local documentation links pass. This isolates an
acceptance-environment filter, not missing files in the RPM.

The corrected Fedora run reaches Arch, where the source-file assertion finds
its corresponding minimal-image filter: `NoExtract = usr/share/doc/*`. The exact
hosted Arch digest (`7ce4d7b3fadf988721f261c0905557907eaa30f6edc3ada279b0515cdfe567bc`)
confirms that policy. Arch package QA adds a final, package-scoped inclusion for
`usr/share/doc/logilux/*`. Other container exclusions remain intact and all
source/notice assertions remain required. This is separate from changing a
user's package-manager configuration or the distributed AUR recipe.

A fresh private container using that exact Arch image builds the generated AUR
recipe from the actual downloaded portable archive as an ordinary user. Its
metadata matches makepkg, the package contains the runtime license, and the
scoped inclusion allows installation of the complete source/notice payload.
The pinned libfuse archive hash and `pacman -Qk logilux-bin` pass; removal leaves
no installed app/runtime documentation. The container is removed afterward.
Expected non-booted-container hook messages are retained; they do not activate
host modules, udev or user services. Final hosted acceptance is still required.

## Final delivery

Runtime PR26 merges as 7727c96; the independently reviewed footer correction
then merges as 46b380e. Final corrected PR package gates and stable workflow
48589839209 pass all four distribution checks, runtime ownership/lifetime and
administrator setup gates. Stable 0.13.1 publishes all nine assets; their actual
checksums, frozen source, original source/notices and embedded runtime prefix
verify. The downloaded image repeats the three runtime groups and 11 boundary
fixtures. Earlier failed attempts above remain retained and excluded.
[Published acceptance](2026-12-10-0.13.1-release-acceptance.md) records exact bytes,
four actual-image camera/footer flows and the still-open normal FUSE boundary.
