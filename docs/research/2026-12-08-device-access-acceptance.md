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
