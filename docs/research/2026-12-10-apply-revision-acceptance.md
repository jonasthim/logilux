# Saved-revision Apply acceptance

Development0.11.0 / IPC11; not a published release or physical acceptance.

Three original behavioral failures were observed in `target/apply-revision-red.log`:
a stale revision reached missing-settings lookup, a request without a revision
deserialized successfully, and delayed success cleared newer pending settings.
The regression tests then pass with required request revision, a service check
before settings/discovery and a profile/revision/device-bound response. Adapter
ApplyReport remains device-scoped and historical feedback remains historical.

Desktop cases preserve newer saved revisions, dirty drafts and missing/duplicate
current profile state; reject wrong profile/revision/device results; and retain
the existing matching-success and partial-error behavior. The private service
uses a temporary database/socket and a nonexistent device with no configuration:
stale intent receives a conflict before configuration lookup, while matching
revision reaches the expected missing-configuration error. Serialization retains
the explicit revision. No physical setting is written by these tests.

The full suite passes595 tests; headless passes462, with33 explicitly ignored
integration cases each. Strict all-target/all-feature Clippy, fmt and the desktop
build pass. Logs are under `target/webcam-preview-release-build/apply-revision-*`.
Two six-command native flows pass against the actual development desktop binary
on private X11 and Weston/Pixman Wayland. Each sends one ApplyDevice with saved
revision1, consumes the matching synthetic result, reports zero physical writes,
and removes its private state. Logs/reports are under
`target/apply-revision-native-{x11,wayland}`. CI runs both flows and retains failure
diagnostics. The single independent whole-branch review of40640f3 found no
actionable findings. Final CI/package/integration gates remain open.

Review scope decisions: physical hardware/vendor equivalence, complete adapter
unsupported-field reporting, and serial I/O/Stop deadlines remain explicit1.0
items because this change does not implement or prove them. The preceding preview
and installer features retain their own acceptance records; this review does not
re-review them. Final CI/package publication must be observed separately rather
than inferred from local results.

No UI layout changed. Existing partial/unsupported-field coverage, physical
readback, serial operation deadlines and the rest of1.0 remain separate gates.
Published0.10.0 notes, assets and tag are unchanged.


Final package run48456036376 exposed a separate camera ownership-fixture signal
race; the stronger signal-isolation test and missing-guard negative control are
recorded in [their acceptance note](2026-12-10-camera-owner-signal-acceptance.md).
Application code remains identical to reviewed40640f3; final-head checks must
include the corrected fixture before integration.

The subsequent native late-cancel failure and strengthened Off-before-navigation
check are recorded [separately](2026-12-10-late-preview-fixture-acceptance.md).
Both are QA corrections; the reviewed application implementation is unchanged.
