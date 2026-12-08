# Recovery loop acceptance

Three cycles implement local draft export, saved edited copies and structured
support reports. Code, feature docs and progress were committed together in each
cycle. Pre-1.0 schema/IPC changes are permitted; this work needs no storage change.

## Cycle 1 — export draft copy

Three pure helper/database tests and three desktop tests verify fresh identities,
Unicode name bounds, deep settings, import beside originals, the1MiB bound,
validation errors, offline export and delayed saved-export responses. Backups
contain edited profile data; they are distinct from the allowlisted support report.

## Cycle 2 — save edited copy

Seven desktop tests cover expected-revision0/new identity, duplicate clicks,
worker errors, newer edits, other selections, unrelated/missing/changed responses
and competing source saves. A separate real SQLite optimistic-conflict test
proves a stale draft can become a new profile while the newer original survives.
The earlier retry regression now uses a transient-failure label rather than a
simulated revision-conflict recovery.

## Cycle 3 — support report and native clipboard

Three formatter tests inject private strings into profile/macro fields, device
names/IDs/paths/status/capabilities, audio and raw diagnostics; none are echoed.
The formatter uses known catalogue facts and validated USB IDs, includes only
structured field-presence metadata, and caps devices at64. Three desktop tests
cover local previews, frozen content across updates and guarded background saves.

A 40-command native fixture copies profile JSON and support reports, then reads
UTF8 text from the actual clipboard on its private X11 server. It validates fresh
recovery identity/name/revision, reviewed report contents, failed/successful copies,
original-profile preservation, both window sizes and zero activation/apply/capture
requests. Two SaveProfile attempts are expected, including the deliberate failure.

That native check failed before enabling eframe's clipboard feature: without it,
egui used an in-app fallback. It also exposed notices covering retry controls;
notices were moved above the dock, and the same sequence passed afterward.

All inventory and profiles are synthetic. Xvfb, runtime directory and clipboard
are isolated. Screenshots do not contain personal profiles or live device data.
Real Wayland clipboard acceptance is not established by these X11 checks.

## Reproduce

```sh
cargo test --locked --all-features
cargo test --locked --no-default-features
cargo clippy --locked --all-targets --all-features -- -D warnings
cargo test --release --locked --test highpass --test native_limiter
cargo build --release --locked --all-features
python3 tests/test_native_text.py
python3 tests/profile_switch_ui.py
LOGILUX_UI_OUT="$PWD/target/profile-switch-ui" python3 tests/native_ui.py < target/profile-switch-ui/commands.jsonl
python3 tests/recovery_loop_ui.py
LOGILUX_UI_OUT="$PWD/target/recovery-loop-ui" python3 tests/native_ui.py < target/recovery-loop-ui/commands.jsonl
```

Both native sequences run in Rust CI. The release workflow validates installed
packages separately. Screenshots and final verification are recorded with 0.7.0.

CI's Tesseract output can merge spaces in button labels. The locator accepts
whitespace segmentation differences while requiring exact letters, case and one
OCR line. Regression tests cover merged labels, extra letters and split lines;
profile-save and actual clipboard assertions remain unchanged.

## Integrated local verification

Version 0.7.0: 234 full-feature Rust tests, 190 headless tests and 18 optimized native
DSP fixture tests pass. Strict Clippy, formatting, packaging contracts and
Actionlint pass. Both 55-command profile-switch and 40-command recovery/report
native workflows pass. License notices cover 395 resolved crates.

![Draft export](../images/v0.7.0/draft-export.png)

![Saved edited copy, original still active](../images/v0.7.0/edited-copy.png)

![Diagnostics, 1280x800](../images/v0.7.0/diagnostics.png)

![Diagnostics, 940x640](../images/v0.7.0/diagnostics-940.png)
