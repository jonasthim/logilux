# Recovery and support improvement loop

The owner requests continued improvement in a loop and docs with every change.
Run three visible cycles, each with implementation, focused tests and updated
docs, then one independent integration review, CI, merge and release.
Pre-1.0 schema/IPC changes are allowed; compatibility migrations are not a goal.
Existing personal data must not be reset as an incidental effect of development.

1. Export draft copy: locally serialize current edited settings without service
   access. Fresh identity/revision 0 and no persistent override permit importing
   alongside the original. Validate contents and enforce the existing 1 MiB import
   bound. Clearly distinguish saved JSON from draft copies, including during
   service failure. Exports are explicit clipboard/JSON actions, not auto-upload.
2. Save copy: persist current edited settings under a new identity, leaving the
   original saved profile intact. Select the copy only after matching success and
   only if the editor still matches the submitted source. Preserve newer edits,
   unrelated selections and all failure paths. This never activates a profile or
   applies hardware settings.
3. Diagnostic report: preview and copy a structured support summary from the
   latest snapshot. Include version, connection status, model/kind/USB identity,
   feature coverage and aggregate counts. Exclude profile/macro contents, names,
   local paths, application executables, audio node identities and free-form
   diagnostic messages, which may contain personal data. No automatic uploads.

Keep Rust/native design, explicit hardware Apply, capture consent and truthful
DSP/device support boundaries. Use synthetic native QA and private state; preserve
the existing real preview. Record all three cycle outcomes in docs/progress.md,
README, feature ledger, desktop guide and fresh screenshots where relevant.
