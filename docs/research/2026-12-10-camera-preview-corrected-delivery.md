# Corrected webcam preview candidate

Date: 2026-12-10. Candidate source:
`d95a993489d2673ecd5c0c409c92fc0d7c0c4d4f`, version0.10.0, IPC10, schema5.
This replaces the non-promotable [earlier local candidate](2026-12-10-camera-preview-delivery-acceptance.md)
after the single fresh review and its [seven Important corrections](2026-12-10-camera-preview-review-corrections.md).
It is a local acceptance record, not a publication receipt or physical-camera
acceptance. [Draft PR16](https://github.com/jonasthim/logilux/pull/16) remains gated
on the checks below.

## Build, linkage and source

The current source builds offline with Rust/Cargo1.98.1 in the prepared
Ubuntu22.04 image
`2dbd4be9c9992360f42bca8278129c0964dcdfe2eeca76b9dc0adfb57ac5c1a1`,
including CMake/NASM for the vendored codec. Both executables are frozen before
optimized headless tests can replace build-directory outputs. All28 optimized
high-pass/limiter/character cases and10 optimized headless character cases pass.

The app's highest required glibc version is2.35; the audio helper requires2.34.
The actual app ELF defines `tj3Decompress8` and has no shared TurboJPEG dependency.
The JPEG dependency is statically linked. Frozen executable SHA256 values:

| Executable | SHA256 |
|---|---|
| logilux | `52c7776421beebd1b902945e770021e419a2b6fdd4849d365a4f02426a1779bd` |
| logilux-audio | `31a2a468b77515892dce8547fe777a7dad2de06383c31141e68ecf8adecc770e` |

The portable archive contains466 tracked source files matching the exact commit;
its two executables match those frozen files byte for byte. Its build provenance
names the same source commit. The official cached AppImage tools match their
recorded upstream digests before reuse. No published assets were overwritten.
The AUR recipe and .SRCINFO hashes match that archive, and its activation hook
matches the tracked package hook. Regenerating notices for439 resolved crates
reproduces the bundled file byte for byte.

Debian, RPM, portable archive, AUR recipe and AppImage candidates are under
`dist/webcam-preview-d95a993`. File sizes/digests, linkage and source receipts are
under `target/webcam-preview-d95a993`; build/package logs use the same prefix.

## Actual packaged preview

The corrected AppImage passes all nine generated-video flows on both private
X11 and Weston/Pixman native Wayland:18 completed results with removed private
state, no unexpected errors, zero physical writes and no active session after
cleanup. The compact flow performs a full Zoom drag and saves the synthetic
preference while actual moving pixels and Stop remain visible. Retry, delayed
navigation-only/close-only responses, unread/empty controls, no profile,
disconnect and actual close/minimize are included.

Evidence: `target/webcam-preview-d95a993-packaged`, orchestration logs
`target/webcam-preview-d95a993-packaged-{x11,wayland}.log`, and the summarized
`target/webcam-preview-d95a993/candidate.json`. These are generated pixels from a
private fixture; no camera is opened and they do not prove physical video or
driver behavior.

## Distribution, lifetime and delivery gates

The complete installation/removal/setup matrix exits0 on Ubuntu22.04/24.04,
Fedora and Arch, including the administrator setup path in its disposable
container. Native package and AppImage launch, policy installation/activation,
repair/cancellation, effective masks/overrides and removal checks pass. Both
Ubuntu AppImage lifetime tests pass: after the original client exits,
the actual daemon retains its executable extraction, audio sibling and pinned
camera-helper descriptor. A private Stop-before-Hello exchange returns the exact
Stopped packet without opening capture; repeated client access and clean service
Stop remove the owned extraction. Log:
`target/webcam-preview-d95a993-package-matrix.log`.

Local candidate acceptance does not establish final-head CI or publication.
The candidate remains non-promotable while those gates are pending. Authorized
merge/branch cleanup, Actions publication and verification of all nine downloaded
assets, source, notes, digests and downloaded AppImage flows remain required.
Physical camera/driver acceptance and the original full1.0 roadmap remain open.
