# Save integrity — first 1.0 quality iteration

Improve existing profile and macro saves without adding product features.
The current desktop can accept an unchanged/mismatched profile acknowledgement,
and macro Ctrl+S bypasses the footer's pending-operation guard. Macro responses
can clear dirty state before checking the saved record. Failures must preserve
work, including newer edits made after submission.

Use the existing Snapshot response and SQLite optimistic revisions. A confirmed
profile save must match submitted content, schema normalized to PROFILE_SCHEMA,
and revision exactly submitted+1. A macro save must match all submitted content
and revision exactly submitted+1. Overflow cannot confirm. A valid acknowledgement
may advance only the matching draft's submitted revision; newer content remains
open and dirty. Missing/altered/stale results report failure and leave content and
revision intact. Pending hardware/restart indicators change only on confirmed saves.

Both macro save button and keyboard shortcut call one guarded save method:
require dirty draft, no pending operation and no modal. Clean shortcuts perform
no writes. Existing profile Save uses the same dirty/pending/modal principle.
No automatic activation, hardware apply, macro execution or audio capture.

Approach: strengthen the existing state/ack boundaries rather than changing the
IPC or storing parallel drafts. Implement inline using the established branch
workflow; the user requested autonomous looping and previously opted out of
approval questionnaires. Update docs with each behavior change. One fresh final
review covers this branch, followed by CI and authorized merge. Packaging remains
unchanged; no intermediate release is needed for every quality iteration.
