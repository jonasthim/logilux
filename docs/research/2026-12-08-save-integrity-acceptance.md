# Save integrity acceptance — 2026-12-08

This iteration improves existing saves while the [1.0 loop](../1.0-readiness.md)
continues. It adds no product feature and does not establish full compatibility.
The user separately requested character voices for the next microphone iteration.

## Reproduced defects and fixes

Four editor regressions failed against the prior profile acknowledgement logic:
changed saved content, unchanged/skipped revisions, overflow and a delayed old
response replacing a newer saved editor. A desktop test also reproduced false
saved/apply/restart indicators. Confirmation now requires the exact persisted
body and next revision, allowing the same schema normalization as Store.

Four macro acknowledgement tests failed before the correction: missing saved
records discarded the draft; changed/stale results cleared dirty state; an
unconfirmed result advanced newer edits' revision; an old response rewound a
newer saved editor. Ten focused macro tests now pass, including the guarded save
method, successful saves, failure preservation and newer edits kept dirty.

The published 0.7.0 binary, extracted from its verified portable archive, issued
**two SaveMacro writes** after two Ctrl+S presses on a clean macro. The native
regression expected zero and failed. The corrected build passes the same check
with zero writes. Both the button and shortcut now share the guard.

## Native boundary

The 56-command save-integrity sequence checks a new macro, actual button and
keyboard saves, a held response, editing during that save, repeated shortcuts,
failed save/retry, command-palette/delete-modal blocking and both window sizes.
Exactly four SaveMacro attempts are expected, including one deliberate failure.
The original macro stays present, persisted revisions advance 1/2/3, and newer
edits remain open until separately saved. RunMacro, ApplyDevice, StartMicrophone
and profile-save requests remain zero.

The primary Save button is clicked at visually inspected coordinates at
1280x800: Tesseract did not recognize its dark text on the accent background.
The disabled Discard-and-switch button also uses inspected coordinates because
CI OCR omitted its dimmed label. Header/content and request/data assertions verify
the pending dialog remains open after that click, then the confirmed switch; no OCR tolerance for
incorrect letters was introduced. The fixture models per-identity macro storage
and optimistic revisions. Real SQLite persistence remains covered by domain tests.

The extended 69-command profile-switch and 40-command recovery/report clipboard
sequences also pass. All state, devices, clipboard and X11 servers are private
synthetic fixtures; no real input playback, microphone recording or device writes.

## Validation

256 full-feature Rust tests and 195 headless tests pass; three synthetic PipeWire
tests remain opt-in. Strict Clippy, formatting, optimized desktop build, Python
syntax, two OCR locator tests, Actionlint and diff checks pass. No dependencies,
storage schema, IPC protocol or package formats changed. CI and independent
whole-branch review are required before merge.

```sh
python3 tests/save_integrity_ui.py
LOGILUX_UI_OUT="$PWD/target/save-integrity-ui" python3 tests/native_ui.py < target/save-integrity-ui/commands.jsonl
```

![Saved macro, 1280x800](../images/save-integrity/macro-saved.png)

![Saved macro, 940x640](../images/save-integrity/macro-saved-940.png)

## Independent review fix pass

Two Important findings reproduced through native controls. Discard while saving
could restore an old body and later save it under the new revision. Discard
controls now wait for pending operations, including the disconnected-device and
switch-dialog paths. Tests cover editing before and after the acknowledgement;
clean restored editors also adopt the actual confirmed body defensively.

An ordinary save followed by a profile-switch request previously left a stale
unsaved dialog that issued another write. A matching confirmed clean editor now
completes that requested switch; newer edits keep the choice open. Four focused
switch tests and the held native flow verify no redundant write. The seven added
review-pass regressions, full suite and both expanded native sequences pass.
Two defensive IPC/snapshot review minors remain recorded in the readiness ledger
for a following iteration; neither has a normal-path trigger in the current daemon.

CI also showed that running OCR while a response was deliberately held could
exceed the real client's read deadline on a slow runner. The held test now
captures the pending dialog, releases the response promptly, and checks that
saved image afterward. It verifies the same disabled-click/content/request
contract without extending production timeouts or keeping the fixture blocked
on OCR. Service work remains asynchronous and normal failure deadlines unchanged.
