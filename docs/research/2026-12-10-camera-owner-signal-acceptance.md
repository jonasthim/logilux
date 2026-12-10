# Camera ownership proof: isolate competing signals

Package CI run [48456036376](https://github.com/jonasthim/logilux/actions/runs/48456036376)
failed the before-helper-guard ownership test on source635cb68. Its child was
reaped with signal 1 (SIGHUP), while the test correctly required signal 9
(SIGKILL). The failed run is retained as a failure, not retried as proof of a fix.

The helper intentionally stops itself before installing any helper-side death
guard. Linux can send HUP/CONT to a stopped process group when it becomes
orphaned; see [the process-group manual](https://man7.org/linux/man-pages/man2/getpgrp.2.html).
The CI signal's exact source was not traced. Thirty local repetitions of the old
test passed, so repetition alone did not reproduce or resolve the failure.

A deterministic control sent HUP/CONT to the known private helper while its
owner was still alive. The original C fixture became a zombie and the stronger
proof failed with “Startup fixture was killed by the competing SIGHUP”. This
establishes that an independent signal could terminate the fixture before the
guard under test did so.

The C fixture now ignores HUP. The Rust proof explicitly exercises HUP/CONT,
observes the surviving helper asleep, stops it again, kills its known owner,
and still requires exact SIGKILL termination plus actual reaping. It does not
accept an arbitrary signal, skip the check or retry a failed assertion. The
fixture never installs its own parent-death guard. Application lifecycle code
is unchanged.

The corrected test passes. An isolated Git-archive source copy then deliberately
omitted only the production pre-exec death-signal setup; the same stronger test
failed with “Startup helper survived owner death before its own guard”. Its
owned cleanup killed and reaped the surviving child. The actual worktree's
product source was not mutated. This negative control confirms that ignoring
HUP has not made the ownership proof pass without the required guard.

The negative copy initially shared the ordinary Cargo target directory. A later
run reused its test executable; dep-info still named the copied manifest and its
binary lacked the new diagnostic text. That run is not accepted as checkout
validation. Project build artifacts were cleaned, then the real checkout passed
595 full tests, 462 headless tests (33 integration cases ignored in each), and
strict all-target/all-feature Clippy. Future negative copies require a separate
Cargo target directory. The clean test's dep-info names `/source`.

Local logs: `target/camera-owner-signal-repro.log`,
`target/camera-owner-hup-isolation-{red,green}.log` and
`target/camera-owner-no-preexec-negative.log`, and clean revalidation logs
`target/webcam-preview-release-build/apply-revision-signal-*-clean.log`.
Final-head CI/package checks gate integration. No physical camera, host
audio or ordinary service was touched. Physical acceptance remains open.
