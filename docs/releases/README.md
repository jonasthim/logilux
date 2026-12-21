# Creating a release

The **Release packages** GitHub Actions workflow builds x86_64 `.deb`, `.rpm`,
AppImage and portable archives on Ubuntu 22.04. A checksum-pinned `logilux-bin`
AUR recipe and `.SRCINFO` are included. Every package uses the same tested
Rust binary. Runtime baseline is glibc 2.35 plus desktop graphics libraries.
Native packages, the AppImage and the portable installer include AppStream metadata.
The AppImage root launcher uses the AppStream component ID so the builder
can find and validate it. The desktop entry installed by native packages and
the portable installer keeps its existing name. Their optional systemd user
units allow 30 seconds for shutdown so a lighting request can finish its
bounded recovery before the service exits.
The installed package checks run `logilux --version`. The AppImage check
compares the executable version with the release version.
The build job has a 60-minute limit. Ubuntu 22.04, Ubuntu 24.04, Ubuntu
26.04, Fedora, Arch and the AppImage administrator test run as independent
30-minute jobs. Each checks the same package and fixture archive and uses the
exact build source revision. Each download attempt has a five-minute limit.
A failed first attempt clears the partial files and downloads the same
artifact once more before the checksum checks. A failing target leaves the
others running so CI reports each result. APT refreshes the signed indexes
before retrying a failed package download, so a stale package URL can be
resolved again. Hosted APT setup uses the same acquisition helper, 30-second
HTTP/HTTPS timeouts, limited retries and a 15-minute setup step limit. The
installation executes once after successful acquisition. The workflow stages the final release artifact after all
six checks pass. The first 0.51.0 publication attempt reached the old combined
job limit during Ubuntu dependency downloads, after compiled audio checks
had passed. [0.51.0 publication attempts](https://github.com/jonasthim/logilux/actions/runs/49519631063).
The Arch direct-lease check derives the selected playback clock from raw
PipeWire profiler groups, requiring at least two completed cycles at 32 kHz
and again at 48 kHz before PCM comparisons. It records the original node,
rate and driver cycles for both transitions.

The Arch package audio fixture paces its synthetic microphone FIFO at 48 kHz
to avoid input overruns during processing and preserves all signal-ratio
thresholds.
The Arch package check also runs the foreground-profile fixture against the
installed executable. A private D-Bus session and virtual KWin compositor
exercise executable and Steam profile selection, persistent override,
service restart and detection recovery. The fixture runs as an ordinary
user with a temporary compositor executable that has no file capability.

The Arch audio rehearsal checks that recovery keeps an unresolved microphone
record while its PipeWire server is alive and clears it after that server exits.
A separate Arch fixture exercises late policy loading with an active generated
recording and verifies duplicate policy detection in the installed helper.
The compiled surround service checks measure saved speaker mutes and room
balance at startup, live mute and restore, Sports center emphasis, and
unaffected independent channel levels on the existing headset output and
on the multichannel export.
Three private playback recovery sessions restart WirePlumber while running
stereo, 5.1 or 7.1 processing. Each uses the package helper, the same
compiled input digests and a fresh PipeWire server. The installed microphone
graph test restarts WirePlumber during a recording and checks that the
previously applied effects return on the same input.
The Ubuntu 26.04 package check runs the same graph test with the installed
WirePlumber component and DSP. It checks the active lease's recorded
readback mode to prove the test exercised DSP activation. For a local
rehearsal, set `LOGILUX_PACKAGE_QA_TARGET=ubuntu:26.04` when running
`scripts/validate-packages.sh dist/release`. To test fallback with an older
DSP that cannot report activation, run the graph test with
`--expect-virtual` and check that the original recording stays dry.
[Stock PipeWire verification](../research/2026-12-16-pipewire-microphone-readback.md#selecting-the-regular-input-on-older-servers).

The workflow also verifies the portable archive from the preceding public
stable release against GitHub's published digest. Arch QA uses that binary
pair to test idle and active upgrades. In both tests, the app and audio helper
are replaced at the same path while the older daemon still runs. For an active
upgrade, the test verifies that the old daemon keeps the recording processed
until explicit Stop, then verifies takeover by the new executable. The recorder,
saved profile, original input and audio defaults are checked throughout.
A first release has no earlier stable baseline. [Upgrade verification](../research/2026-12-15-release-upgrade-ci.md).

The hosted user-unit check also removes the candidate's native executable
while its daemon is running. It verifies that a launcher of the same version
can start an app-owned daemon with the saved profile once the original
unit exits.

The Arch package check also runs the packed AppImage before and after
`pacman -R`. It requires the AppImage to reuse the installed service first,
then replace that same service after Linux shows its executable was removed.
It verifies the saved profile and checks that Stop releases the successor's
socket.

[AppImage metadata guide](https://docs.appimage.org/packaging-guide/optional/appstream.html).

1. Update the version in both workspace manifests and `Cargo.lock`, and author
   `docs/releases/vX.Y.Z.md`.
   Describe shipped behavior, upgrades and known limits. Use absolute URLs
   in release notes so links resolve on the GitHub release page. Merge after CI/review.
2. For a prerelease, push an annotated `vX.Y.Z` tag pointing to that main commit.
   Tag pushes build, validate and publish automatically as prereleases.
3. For a stable release, either merge a release request on main or run
   **Release packages** manually on **main**, with **Publish release** checked
   and **Mark as prerelease** unchecked. The workflow creates the version
   tag at the exact tested source SHA if it does not exist. An existing
   matching tag can also be selected. To promote an already published
   prerelease, use `gh release edit vX.Y.Z --prerelease=false --latest` and
   publish its validated AUR recipe manually.

## Release request pull request

To publish through a reviewed pull request, create or update
`docs/releases/publish.json` with the exact source version and an explicit
prerelease setting. The following requests a stable 0.70.0 release.

```json
{"version": "0.70.0", "prerelease": false}
```

The version must match `Cargo.toml` and have authored versioned release
notes. The pull request builds and validates packages as a preview. Once
the request is merged into main, GitHub Actions builds that commit, runs
all package checks, publishes the exact tested source and verifies the
public downloads. A stable request also publishes the AUR recipe when
its credentials are configured. Only changes to the request file trigger
this publication path on main. Tag and manual triggers remain available.
The workflow skips a request whose version already has a published release.
Deleting or reverting the request file leaves publication idle.
[GitHub Actions path filters](https://docs.github.com/en/actions/reference/workflows-and-actions/workflow-syntax#onpushpull_requestpull_request_targetpathspaths-ignore).

A manual run without Publish is a build preview.
Manual runs and pull-request previews proceed without looking
up a release. Publication requires a successful build, and the AUR job also
requires successful GitHub publication.
The release workflow pins Node.js 24 versions of the cache and artifact
actions. The build uploads `logilux-package-validation` with the packages,
compiled fixtures and upgrade baseline. The AppImage runtime fixtures travel
as a directory with their manifest and all companion images. Each package job
verifies the archive digest and release file checksums before running. Checks
that need AppImage files extract the checksummed release image inside the
disposable container. Its root-owned reference directories are traversable
by the test account so the portable device-access check can run as an
ordinary user. The bundle omits the unpacked build directory. Arch
also checks simultaneous client startup during idle service replacement and
a retained recording during explicit replacement of an active service.
After validation, the staging job uploads `logilux-release`. GitHub publication reads that
artifact, and the AUR job reads the published recipe.
[GitHub runner requirements](https://blog.github.com/changelog/2025-09-19-deprecation-of-node-20-on-github-actions-runners/).
Pull requests affecting packaging, microphone or playback routing, or the native
audio helper build and install packages and exercise the GUI with synthetic
devices and private IPC.
The preview also checks microphone routing and recovery with generated audio.
The Arch package check briefly delays its private WirePlumber process during
Stop and verifies that the original recorder returns to dry capture. A longer
delay checks the typed Stop result, retained cleanup journal and explicit
retry before the same recorder returns to dry capture.
The Ubuntu audio test images reuse the package retry helper for transient APT
index and download failures. The release workflow builds them with `scripts`
as the Docker context. Signed indexes and package hashes are still verified.
Each new preview replaces any earlier run for the same pull request. Tag builds, merged release requests
and manually dispatched release runs can finish even when a preview changes.
Publication requires main or a version-matching tag whose commit is on main.
Any existing version tag must point to the exact source commit being built. The
build, test and package checks must all pass first. A tag push or merged release request skips the
build if the version already has a public release. The publisher checks the live
tag, build receipt and existing GitHub releases again before creating a draft.
It compares the names, upload states and SHA-256 digests of all nine uploaded
files with the build artifact. The publisher then publishes the draft by its
numeric release ID and verifies that release ID and the resulting tag.
The separate **Verify public release downloads** job downloads all nine files
through the public GitHub URLs and compares their bytes with the tested
artifact. It checks the source tag before and after the downloads. Retry
that job on its own if the public files are temporarily unavailable.
An explicit publish request for an existing release or draft stops before
uploading. Inspect any abandoned draft before deciding whether to recover it
or remove it. Preserve published tags and assets.
[Duplicate draft incident and guard](../research/2026-12-12-duplicate-release-prevention.md).

## Optional GitHub release publishing credential

The publish step defaults to the Actions token. GitHub can reject release
creation or publication when the tested commit's workflow files differ from
the current default branch. This happened during the 0.24.0 build after two
workflow changes merged. The built-in token cannot write workflows.
[GitHub release API permissions](https://docs.github.com/en/rest/releases/releases#create-a-release).

For automatic publication across those merges, set the repository secret
`RELEASE_PUBLISH_TOKEN` to a fine-grained token limited to this repository
with **Contents** and **Workflows** write access. Only the publish step
receives that token. The tag and package provenance still identify the exact
tested commit.

If GitHub rejects the Actions token after a successful build, a maintainer
can download the `logilux-release` artifact from that run and publish it
using an authenticated `gh` session with release access. Confirm the
commit in `BUILD_INFO.txt` belongs to `origin/main` and the package and
install checks passed. Set `GH_REPO` to the release repository, `VERSION`
to the tested version and `SOURCE_SHA` to that exact commit, then run
`bash scripts/publish-release.sh /path/to/logilux-release`. It uses the
artifact's checksums and notes and publishes a stable release by default.

## Build artifacts and checksums

The `logilux-release` Actions artifact contains the same files as the release,
plus an unpacked `aur/` directory. Artifacts expire after 14 days. Published
release assets remain available. BUILD_INFO.txt records the exact source SHA
and Rust toolchain. APPIMAGE_TOOLS.json keeps the verified official appimagetool
asset identity and labels the runtime as a Logilux build with source, patch and
build inputs and its actual SHA256. The custom runtime has no official binary asset ID.
Official appimagetool follows its continuous release. The packaging job uses
its read-only Actions token for the GitHub API metadata request. The asset
download still checks the official SHA-256 digest and receives no token.
For local builds, set `LOGILUX_APPIMAGE_GITHUB_TOKEN` if unauthenticated
GitHub API requests are rate limited. Action dependencies are pinned to commit SHAs.

Checksum assembly first enumerates and sorts the asset names, excluding any
existing SHA256SUMS, then hashes that fixed Bash array and checks the result.
Exactly eight payload files must exist before adding the ninth checksum asset.
It does not discover inputs while opening the output manifest. Run Actionlint
with ShellCheck when changing this workflow.

## Recover publication from a verified build

When package validation succeeds and the publish job fails, retry the failed
job on the same run. If GitHub still rejects publication, a maintainer with
release write access can publish that run's verified artifact.

1. Download `logilux-release` from the stable run. Match the commit in
   BUILD_INFO.txt to the run's source SHA and confirm it is on main. Verify
   all eight payloads with `sha256sum --strict --check SHA256SUMS`.
2. Run `scripts/publish-release.sh` with the exact source SHA and version as
   above. It creates and publishes the verified draft when the tag is available.
   If GitHub already has a draft, inspect its numeric release ID, source,
   notes and all nine file digests. Check that the tag has no public release
   before deciding whether to resume the draft by its numeric ID.
3. Use the same version, source SHA and artifact directory with
   `scripts/publish-release.sh --verify-public release` to check the public
   tag and downloads. The tag workflow skips packaging when it sees the
   published release.

[Logilux 0.24.0 recovery and verification](../research/2026-12-12-0.24.0-release-acceptance.md).

## Optional AUR publication

Create an AUR account and register a dedicated SSH public key there. Add:

- Repository variable `AUR_USERNAME`: your AUR account name.
- Secret `AUR_SSH_PRIVATE_KEY`: that account's dedicated private key.
- Secret `AUR_KNOWN_HOSTS`: verified `aur.archlinux.org` host key entries,
  obtained from the official AUR SSH fingerprints through a trusted channel.

Stable manual publications and merged stable release requests then push PKGBUILD, .SRCINFO and the install hook
to `logilux-bin` after the public GitHub downloads pass verification. SSH requires the configured
host key and pushes without force. The publisher preserves a newer AUR
version or epoch and rejects a different recipe at the same upstream
version. This protects changes an AUR maintainer made after the GitHub release.

If AUR publication was skipped or failed, run **Publish existing release to
AUR** on `main` from the Actions tab, or dispatch the same workflow with:

```sh
gh workflow run aur.yml --ref main
```

This selects the latest stable GitHub release. Both workflows validate the
recipe against the uploaded digest and check that its source downloads the
matching portable archive with the published SHA-256. A retry of an identical
recipe leaves the AUR history unchanged. Drafts and prereleases are rejected.
GitHub still ships the recipe archive for local `makepkg -si` installation
when AUR account credentials are unavailable.

## Local verification

Python 3.10+, `dpkg-deb`, `rpmbuild`, desktop-file-utils, `rsvg-convert`, `file`, a C
compiler, CMake, NASM and the Rust build prerequisites are needed. Official builds
set `TURBOJPEG_SOURCE=vendor` and `TURBOJPEG_STATIC=1`; the pinned codec is built
into the executable, without a new shared JPEG runtime dependency. Package installation checks
require Docker (or a compatible executable selected by `CONTAINER_ENGINE`).
Validation uses cached distribution images when available and retries a
missing image pull up to three attempts. Each install and removal check
then runs once in its disposable container.

```sh
python3 tests/release_packaging.py
cargo test --release --locked --test highpass --test native_limiter --test native_gating
cargo build --release --locked --all-features
cargo test --release --locked -p logilux-pipewire-dsp
cargo build --release --locked -p logilux-pipewire-dsp
cargo build --release --locked -p logilux-pipewire-dsp --example verification_graphs
cargo build --release --locked --no-default-features --example pipewire_policy_client
release_version=$(python3 -c 'import re; print(re.search(r"^version = \"([0-9.]+)\"", open("Cargo.toml").read(), re.M)[1])')
python3 scripts/package-release.py --version "$release_version" --out dist/local-check
rsvg-convert -w 256 -h 256 packaging/logilux.svg -o dist/local-check/Logilux.AppDir/logilux.png
python3 scripts/fetch-appimage-tools.py
ARCH=x86_64 APPIMAGE_EXTRACT_AND_RUN=1 target/appimage-tools/appimagetool \
  --runtime-file target/appimage-tools/runtime dist/local-check/Logilux.AppDir \
  "dist/local-check/Logilux-$release_version-x86_64.AppImage"
python3 scripts/appimage-runtime-provenance.py --runtime target/appimage-tools/runtime --metadata target/appimage-tools/runtime-build.json --image "dist/local-check/Logilux-$release_version-x86_64.AppImage" --out target/runtime-prefix-receipt.json
python3 tests/appimage_runtime_provenance.py --runtime target/appimage-tools/runtime --metadata target/appimage-tools/runtime-build.json --image "dist/local-check/Logilux-$release_version-x86_64.AppImage"
python3 tests/build_appimage_runtime_fixture.py --tool target/appimage-tools/appimagetool --runtime target/appimage-tools/runtime --out target/appimage-runtime-fixtures
cc -O2 -Wall -Werror tests/fixtures/namespace_adminexec.c -o target/namespace-adminexec
scripts/validate-packages.sh dist/local-check
```

Run one target locally with `LOGILUX_PACKAGE_QA_TARGET=ubuntu:24.04` before
the last command. The target names match the workflow matrix. The default
runs all six checks in sequence.

The AppImage fixtures limit the size of one extracted file without filling the
filesystem. A short write must report the affected file, return an error
before launching AppRun and remove the private extraction directory.

Build both `logilux` and its sibling `logilux-audio`; the default Cargo build
above produces both. A custom `--binary` path must also have the matching helper
beside it. Native packages, AppDir, portable tar and AUR payloads include both
executables. The app resolves the installed sibling directly, and playback
requires its package-version/protocol acknowledgement before reporting Running.
User installation also copies/removes both and rejects a missing helper before
replacing an existing app.

The clean-distribution validator allows up to three pulls for each missing
image and up to three attempts to refresh the Ubuntu package indexes.
Ubuntu also retries fetching package archives up to three times. APT verifies
the signed indexes and supplies the downloaded dependencies to a single
installation. Application checks and removal run once per container.

Releases package the Rust LADSPA module for in-place audio.
Build it beside the two executables. Debian and AUR install it in
`/usr/lib/ladspa`. The x86-64 RPM installs it in `/usr/lib64/ladspa`.
The package checks compare the installed module with the copy extracted from
the release AppImage, load its LADSPA entry point as an ordinary user and
check package removal.
On Arch the package check also runs the private PipeWire test using the
installed module and default search path. It plays audio on two sinks,
starts, changes and stops EQ on one with the installed audio helper and
measures both before removing the package. The test verifies cleanup after
the helper is killed and when the selected sink disappears. Its WirePlumber
extension is loaded in the private session's temporary data directory.
The Arch microphone check uses both PulseAudio clients and the ALSA PipeWire
PCM. The ALSA case records the normal AUX0 input with `arecord` in separate
44.1 and 48 kHz PipeWire sessions and verifies that the same stream receives
each character effect and the restored signal.
AppImage and portable tar carry the module inside their payloads.
`scripts/install-user.sh` from the tar archive installs the module
and WirePlumber component under the user's prefix. Its
`environment.d` link adds those directories after the existing
LADSPA and XDG data locations. A fresh systemd user audio session
activates the component on a compatible stack. The installer does
not restart the audio server. Check install, replacement and ownership
preservation with `python3 tests/device_access_install.py`.
The AppImage bundles the same unprivileged installer. Settings and
`audio-setup install` install the AppImage's own module and policy.
`audio-setup remove` removes the user setup. `audio-setup status` reports
`not_installed`, `needs_update` or `current` in the `setup` field. The
`installed` flag records whether the registration belongs to Logilux.
The `different_native_policy` flag tells whether the native WirePlumber
script at a standard system location differs from the bundled script.
These checks describe the files on disk. The audio session loads the files
after it restarts. Package acceptance checks the staged module bytes and
exercises stale setup, update, removal and fresh setup in Settings with a
synthetic service and home.

Camera preview uses an internal mode of `logilux`, rather than a third packaged
executable. The native factory pins the running app before an upgrade can replace
its old path. Its service-owned child must execute that same installed/extracted
app after the desktop client exits. Preview delivery must verify this lifetime
alongside the audio sibling, using a private Stop-before-Hello exchange that
opens no camera, plus generated preview UI flows. Run
`python3 tests/webcam_preview_acceptance.py --backend x11` and the corresponding
`--backend wayland` against the matching build. `LOGILUX_UI_BINARY` selects the
candidate AppImage; use `APPIMAGE_EXTRACT_AND_RUN=1` when FUSE is unavailable.
Use `--out-root target/packaged-preview` to retain separate source/package results.
Keep fixture build/IPC defaults matched to the candidate source. The flows verify
moving pixels while dragging and saving a lower synthetic camera control at
minimum size with Stop still visible. On Wayland, a short redraw delay keeps the
preview active and a sustained delay releases capture. Start/Stop, retry,
navigation/close-only late cancellation and owned
cleanup without opening hardware. Physical camera acceptance is
recorded separately.
The native harness assigns each session its own TMPDIR and command file and
checks the full consumed command count. Parallel extract-and-run tests must not
write the same runtime extraction directory. This isolation does not establish
concurrent fallback-launch support for the published runtime; record that
behavior separately from the desktop flow results.

The AppImage lifetime check inspects the actual daemon's retained app descriptor
after the initial client exits, then executes that pinned file with a valid
Stop-before-Hello exchange. It requires the exact Stopped packet and zero exit
status, without opening a camera. Together with the audio sibling check, this
guards the daemon's private extraction lifetime, rather than only testing that
the initial AppImage launches. Run it as an ordinary user under a retained
container shell: PID1 cannot act as the helper owner in this parent-death proof.

The native helper uses the system PipeWire client library and its matching SPA
plugins. Native runtime dependencies include the distribution's PipeWire library;
AppImages/tar installs require it on the target system. Do not bundle a modern
client library against an older host's plugins. Package acceptance must execute
`logilux-audio --version`, confirm helper removal, and check its continued
availability in the daemon's private AppImage extraction after the client exits.
Those checks supplement actual audio-route tests; a version response does not
establish routing compatibility.

Package CI also builds the guarded Ubuntu 22.04 audio image, compiles its six
integration targets before timing checks, and executes generated-signal capture,
playback, source and application/service cases without network or device mounts.
This includes live microphone buffering at forced 1,024-, 2,048- and
4,096-frame quanta and 5.1 and 7.1 surround playback at a forced
2,048-frame quantum. The surround suite also forces a late direct helper
and verifies the order of its cleanup and export startup before measuring
both layouts through the real exported route.
Failure receipts/server logs are retained with packaging diagnostics; a normal
Cargo test run skips these explicitly opt-in cases and cannot replace this step.
The same optimized helper and test binaries run a separate Arch service
suite with the private WirePlumber policy present. A separate Arch session
restarts WirePlumber during direct stereo playback and checks that the last
applied curve returns on the original output. Each suite checks its exact
expected inventory.

The native packages stage the Logilux configuration fragment and Lua component
under `/usr/share/wireplumber`. Arch package acceptance uses the installed
component and default LADSPA search path. It checks generated capture and
playback, then restarts the private WirePlumber process during stereo EQ and
microphone processing. The installed EQ policy is tested separately with
active playback, an idle output and a suspended output; each private case is restricted to
one available CPU and records its affinity. It verifies old graph removal,
resumed playback, retention of an independent effect and a new EQ lease.
The microphone case checks capture through the original input. Failure logs
and receipts identify the affected private session.
The microphone check also exercises a separate 48 kHz AUX0 fixture. The
graph recovery check exercises 16 and 24 kHz on the original input and
checks recovery from an unsupported 12 kHz graph.
The component is loaded by the session manager on its next startup.

The packager rejects nonempty output directories. It never installs on the
host, enables services or modifies user state. AppImages use system desktop
and graphics libraries; they are not glibc-independent bundles.

Native packages own `/usr/lib/udev/rules.d/60-logilux.rules`,
`/usr/lib/modules-load.d/logilux.conf`, the systemd units
`logilux-hidpp.socket` and `logilux-hidpp.service`, and the listener entry
point at `/usr/libexec/logilux-hidpp-claim`. Package installation activates
the socket and refreshes the policy. The unprivileged listener starts when
a tracked HID++ command needs an ownership record. Use the same entry point
in native and portable installs. Portable setup uses the authenticated
one-shot helper to install the policy and units under `/etc` and provision
a system-owned executable when the native package is absent.

Keep the same unit and policy basenames across package formats to respect
Linux precedence. Unknown administrator files and masks block replacement.
Verify root ownership, offline registration, active desktop activation, and
package removal in disposable systems. Test the GUI setup and repair paths
with the app and user daemon running under a normal account.

The successful AppImage administrator test uses the compiled inert authenticator
only inside a fresh disposable container. It verifies root-owned private
extraction after elevation and cleanup; the fixture is never installed on the
host or shipped. Offline/chroot package activation must defer before loading a
module. Rust CI separately creates and removes a temporary hosted-runner user
to verify an enabled systemd user unit owns the replacement service after a
real 0.8.3 upgrade. Do not run that hosted-only check on a personal machine.

Live camera-control development adds a second internal app mode,
`camera-control-helper`, with no third packaged executable. Its worker pins the
matching app and retains ownership through cleanup. Package lifetime acceptance
must exercise this mode after the GUI client exits as well as the existing
preview/audio helpers, using a fabricated missing-camera ID so no device opens.
Rust CI's `linux` result also requires the racing, headset and receiver
matrix on X11 and Wayland. Each combination verifies the same source revision
and compiled executables, and publishes its own diagnostics on failure.
The existing Device and assignment workflows result also requires the
separate device controls, onboard profile and assignment workers. All share
the same verified QA artifacts and retain their own failure diagnostics.
The release candidate must pass the complete Rust CI and package checks.

The preview/Discard desktop flow and its published-asset checks are release gates;
a working backend alone is not a complete camera-preview release.

`tests/appimage_lifetime.py` checks the pinned `camera-control-helper` after the
original AppImage client exits. It submits a fabricated missing-camera identity
for both a read and a write, requiring exact-command rejections. Neither operation
opens a camera. They share the retained executable and cleanup owner.
Native camera-control acceptance uses `tests/camera_live_acceptance.py --backend
x11` and `--backend wayland` against generated frames. When Rust tests also build a
headless variant, build and copy the complete app/helper pair to a separate private
QA directory first; keep `LOGILUX_UI_BINARY` pointed at that stable copy.

For 0.13.0, downloaded-binary acceptance runs all 12 live-control and nine preview
flows on each backend, plus saved-revision Apply and character-voice flows. Record
all consumed command counts, zero physical writes, removed private state and no
active preview. Hosted source/packaging checks and actual published downloads are
separate gates; a successful earlier candidate does not validate the final SHA.


The development custom-runtime path records `kind=logilux-built-runtime`, exact
build inputs and actual bytes, without an official runtime binary asset ID.
`tests/appimage_runtime_provenance.py` rejects changed source/patch/runtime inputs
and verifies the packed prefix except for its observed 16-byte digest field.
Native/AppDir and AUR staging preserve the runtime source/recipe and dependency
notices. Actual rebuilt-image concurrent-launch/fixture acceptance and all existing
lifetime/admin/distro checks remain required before this integration ships.


Development package validation runs `tests/appimage_runtime.py` as the ordinary
container QA user on both Ubuntu baselines, using the actual product AppImage and
the generated fixture images above. The existing pinned-helper lifetime and
administrator/setup checks remain. Keep a fresh fixture output directory; its
builder rejects an existing path. The lifecycle harness uses private state and
Stop-before-Hello, so it opens no camera or audio stream.


Changes confined to `tests/*appimage*` or `tests/fixtures/appimage-runtime/**`
trigger package acceptance. Native RPM tests build/query a real package from
inert staged binaries and require every staged file in its payload; the explicit
RPM manifest must include both runtime documentation trees and notice files.
This check complements actual-product installation/removal, not replaces it.


The 0.13.1 camera footer check holds the slider without moving it and verifies
a stable Apply region, blocked Ctrl+S during the drag and one Save after
release. Run it on X11 and Wayland. The 0.13.1 release receipt records these
checks and the runtime packaging evidence.
[Published acceptance](../research/2026-12-10-0.13.1-release-acceptance.md).


The native audio gate compiles six integration suites and the linked-profile
library tests on Ubuntu 22.04. It optimizes the embedded Logilux service and
checks byte-for-byte copies of the packaged app and audio helper before
launch. Ubuntu 22.04, Ubuntu 26.04 and Arch run the identical test binaries
and packaged executables. Each stack must pass all 44 fallback cases. Each
private session must report zero hardware devices and retain its audio defaults. The linked
microphone and playback tests measure the processing change and restoration
while retaining the audio endpoints. The guarded daemon child runs as part
of its parent case. The in-place audio suite also replaces a synthetic
playback output with another object of the same name. Each Arch direct-audio
case runs in a fresh private server with a 240-second deadline, a separate
server receipt and the same baseline binary hashes. All cases remain required;
a crash, timeout or changed default fails the release gate. The old EQ stops and
an explicit Start verifies the replacement. A separate direct stereo test
pauses the private WirePlumber process and ends the EQ helper. Start
and service replacement wait for detachment, even if a replacement helper
attached its graph before reporting readiness.

The Ubuntu 26.04 and Arch runs each pass the baseline `compiled-inputs.json`
to `--compare-receipt`. A changed app, helper or test hash fails the check.
Failure artifacts retain logs and the observed defaults for the stacks that ran.
`python3 -m unittest discover -s tests -p test_compiled_audio.py` checks that
empty binaries, unrelated tests and incomplete runs fail.
See the [audio acceptance results](../research/2026-12-10-headset-audio-routing-acceptance.md).

The Ubuntu 26.04 stack runs 43 cases together and runs the legacy microphone
case in a separate private server. A server reporting PipeWire 1.6.2 must
retain the active legacy export and clear a stale marker without a live module.
The dedicated fixture pins its synthetic default input and keeps the old export
until that private server shuts down. The main routing suite still checks
automatic defaults. The other tested server versions must unload the exact
owned modules and preserve unrelated exports.

The public 0.74.0 release exercises the expanded preview workflows on
both X11 and Wayland, including independent Mirror/Grid, explicit size and
frame interval selection, and external Show Mode framing conflicts. The
private camera fixtures verify actual request payloads and capture-session
cleanup. All nine public downloads were independently byte-verified.
[0.74.0 release acceptance](../research/2026-12-21-0.74.0-release-acceptance.md).

The public 0.75.0 release includes generated onboard profile selection, directory
changes and stored settings workflows. All six package checks and the nine
public download comparisons passed. Four public AppImage desktop checks
completed. [0.75.0 release acceptance](../research/2026-12-21-0.75.0-release-acceptance.md). Its kernel fixtures exercise the exact
wired format-7 PRO X Superlight 2 and format-2 G502/G502 HERO sectors, and its
private desktop tests check settings export and confirmed writes on X11 and
Wayland. [Onboard review acceptance](../research/2026-12-21-onboard-review.md).

The 0.76.0 candidate expands the guarded onboard editor to selected and enabled
slots and to G502 Spectrum, G502 LIGHTSPEED on direct USB, G203/G102 LIGHTSYNC
and the original PRO X SUPERLIGHT on direct USB. The guest receipt covers all
four input-ownership guards and actual disabled-slot write restoration in
addition to the earlier profiles. Native desktop cases verify an automatic
read after an unconfirmed active-slot write while retaining the reconnect
requirement. [Review evidence](../research/2026-12-21-onboard-active-write-review.md).

The private release audio suite also verifies automatic surround fallback
with the previous renderer policy marker and label requests still present. The
compiled application must use the exported renderer for 5.1 and 7.1 without
changing defaults or claiming direct surround.
