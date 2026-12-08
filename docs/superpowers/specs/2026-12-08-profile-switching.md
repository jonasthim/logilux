# Profile switching with unsaved edits

The owner delegates application improvements and requires docs to stay current.
This increment replaces the dirty-profile warning with a recoverable native
Save and switch / Discard and switch / Keep editing dialog. Existing Rust/egui
architecture, saved profile schema, IPC and device behavior remain unchanged.

Selecting another existing profile opens it for editing. Activation remains
explicit through Make active. Same-profile selection is a no-op. Clean drafts
switch immediately; dirty drafts require a choice. Escape/outside dismissal
keeps edits, and Keep editing receives initial focus.

Save validates the current draft and waits for its exact successful save
acknowledgement before switching. Failed validation, worker errors, revision
conflicts, missing target and additional edits while saving preserve the draft
and present a recoverable error. Unrelated or stale acknowledgements cannot
finish a transition. Controls/keyboard shortcuts cannot queue competing saves
while the modal is open. Closing the window during a pending switch preserves
the existing dirty-draft protection. No hardware writes or microphone capture
are part of this flow.

Document the behavior, limitations and validation; correct stale packaging docs.
Persist a repository-wide docs rule in AGENTS.md and CONTRIBUTING.md. Published
0.6.0 notes stay immutable. Update screenshots when the documented UI changes.
