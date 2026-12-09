# Installer-owned device access acceptance

0.8.4 candidate, not yet published. Own policy covers active-seat Logitech
USB/Bluetooth HID, Logitech USB video controls, known Yeti b58e:9e84 HID and
uinput macro playback. It grants no raw input-event access or world write.
Source policy is embedded in the fixed-path root-only helper. GUI and service
remain ordinary-user processes. No developer-host policy was installed/reloaded.

Five temporary-filesystem cases cover independence from Solaar, native/local
precedence, masks, symlink/parent-write refusal, idempotence and atomic policy
replacement. The administrator-mask error lacked its path before a regression
fix. Three real CLI cases prove no HOME/service dependency, root-only helper and
rejection of arbitrary destination/content arguments. Authentication rejection
is captured and retryable. Two App job cases preserve dirty drafts, pending
work and live audio on failure; success requests only inventory, with epoch
retirement and no settings/audio changes.

Normal user installer tests prove setup invocation, nonzero incomplete result
on cancellation, retained GUI for retry, and no repeated setup on uninstall.
Native stage and actual AUR package() execution prove policy/module files and
activation hook are shipped. Initial AUR test fixture omitted bin/logilux; the
inert source fixture was corrected without changing assertions. Full366 and
headless255 Rust tests pass (five opt-in synthetic audio-route tests are separate),
strict Clippy/fmt and Actionlint pass. Eleven native commands on each X11 and Wayland
show Gear/Settings setup and read-only recheck at1280/940, no mutations/capture,
clean fixture teardown. Screenshots are in docs/images/v0.8.4.

Fourteen commands in a disposable Arch container run the real AppImage GUI as
an ordinary user against an inert authenticator: rejection leaves the unsaved
Giant draft and queued service work intact, with no setters/audio starts or
Shutdown. OCR wording initially crossed a wrapped line; the same words were
asserted as separate fragments. Gear's mixed-polarity line needed a cropped
single-line OCR assertion, preserving the visible button assertion. Synthetic
screenshots were inspected directly.

Actual AppImage lifetime initially exposed shared content-addressed runtime
extraction and an upstream/rootless-vfs cleanup limit (even --help left files).
A stronger regression failed because the daemon's executable was in the caller's
TMPDIR. The daemon now has its own0700 state/.appimage-UUID directory and a
fixed-argument shell supervisor that survives the launching client and removes
only that cache on exit. The real AppImage test now passes: separate extraction,
parent exit, second client, explicit Stop and complete owned directory cleanup.
No device settings or capture occur. See the [pinned runtime source](https://github.com/AppImage/type2-runtime/blob/fedfad51acc2860b2916a1eef32ba4a500ff31ef/src/runtime/runtime.c).

AUR metadata order differed from real makepkg after adding its install hook;
a regression against makepkg --printsrcinfo now passes. A restrictive installer
umask also made new policy directories private; a subprocess regression failed
at0700, then passed after setting0755 only on newly created directories.
Existing administrator directory modes remain intact. Native package install/
removal and final review are still required before publication.
Actual active-seat ACL/device-control and physical macro playback acceptance
remain separate; installed policy alone does not prove access under SSH,
inactive seats or application sandbox restrictions. No automatic startup or
host audio/default/permission changes are part of these tests.

The actual fixed-path root helper also runs in a disposable rootless Arch
container: an administrator mask is rejected, installation under umask077
creates root-owned0644 policy files, a normal user reads the completed status,
udevadm verifies the rules, and offline activation is reported honestly. Explicit
repair of an already-installed policy originally returned success without
reactivation; a real CLI regression failed, then passed after routing repair
through authentication. Settings retains **Repair device access** for this case.

The full suite exposed an existing intermittent closed-capture fixture failure.
Diagnostics reproduced comm=sleep/fd1 closed while the pipe still had POLLIN
without HUP. The fixture now establishes the actual HUP precondition with a
bounded wait before exercising the unchanged production rejection guard.
Twenty-five complete parallel unit-suite repetitions and the full suite pass.

The fifteen-command existing-policy repair flow also passes with an ordinary
GUI user in the disposable container. Its visible lime button required a
single-line OCR region; a real pointer click then produced the cancelled-auth
notice and preserved the unsaved character choice. The complete fixture reports
no writes/audio starts/Shutdown and clean teardown. Native package artifacts
still require the distro installation/removal matrix in release CI.

## Final review correction boundary

The fresh branch review held publication for the AppImage administrator cache,
administrative overrides/offline activation, a getter/hotplug ordering race,
all-timeout HID scans, the initial client deadline, user-unit ownership and
terminal authentication process groups. Regression cases cover these inputs;
final suite/native/CI evidence is being refreshed before merge.

The administrator path now elevates the trusted system shell before creating
its private root-owned0700 cache. An actual AppImage and a container-only inert
setuid authenticator verify successful setup: the seeded other-user shared
cache is not used, the private root cache is observed and removed, and policy
files are root-owned. The static old-path fixture did not execute its seeded
entrypoint (the runtime overwrote it), but failed the private-cache invariant.
No host setuid helper or policy is installed by these tests.

Portable/native policy shares one basename per precedence chain. Unknown regular
administrator files and masks block updates; only byte-exact known installer
revisions advance. Native package activation upgrades a recognized portable
revision without masking another administrator file. Blocked policy never
reaches activation tools. Root identity and a live udev reload are required
before modprobe, so offline/chroot installation does not load a host module.
A real private PTY reproduces the authenticator background-process-group read
failure, then passes with the foreground group retained.

The final local source freeze passes381 Rust tests (five opt-in audio cases
excluded),269 headless tests, strict Clippy, formatting, three exact OCR-target
helper cases, two user-installer and four package-layout cases. All five opt-in
audio cases separately pass on an isolated PipeWire/Pulse/WirePlumber server
with hardware monitors disabled. The staged actual AppImage passes successful
administrator setup and portable mask/umask/offline/status acceptance. Native
activation is also exercised against administrator masks and custom files at
each effective /etc, /run and /usr/local/lib location inside the disposable
container. No host policy is touched.

Ubuntu22/Tesseract4 reproduced the old CI targeting environment using the prior
candidate artifact and the current harness: character selection and cancelled
setup now pass with exact normalized text matching. Recovery Copy report uses
a bounded visible-button crop plus the existing actual clipboard JSON check;
the complete41-command recovery flow passes X11 and Wayland. This corrects QA
targeting, not product rendering. New-source distro packaging and the enabled
user-manager check remain required in CI before merge.
