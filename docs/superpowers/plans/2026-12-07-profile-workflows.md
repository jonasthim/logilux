# Profile workflow continuation

Full G HUB target and existing Rust architecture remain authorized. Implement inline while REA compares the exact vendor profile action flow. Source findings and project design choices remain separate; no protocol equivalence is inferred from action names.

## Design

Profiles need independent duplication and a single application-wide persistent override. Focused vendor action tracing shows the persistent selector reflects activeProfile when autoSwitching=false, and null when autoSwitching=true; a separate persistent-ID reducer does not by itself define selector behavior. Selecting a persistent profile disables switching and activates it; releasing the override enables switching without explicitly replacing activeProfile. The Rust implementation will mirror that global state, preserve explicit manual selection, and keep actual foreground automation separately unfinished. Normal activation releases an override; selecting a different profile in the persistent selector retains pinned mode. Current per-profile persistent serialization is retained for compatibility, but no longer used as the UI control. Editing a profile remains separate from selecting it and from explicit hardware Apply.

Duplication creates a new UUID/revision1 with copied device settings and assignment references, a validated name, and no active-selection side effect. Macro definitions remain shared library references. The UI preserves edits made while requests are in flight. Unknown/deleted source or invalid name leaves storage unchanged.

## Task1: Duplicate profile through shipping controls

- [x] Add failing store tests for independent identity/data/edit persistence and invalid/deleted source without mutation.
- [x] Implement Store::duplicate_profile(id,name)->Result<Profile>, request/response, CLI and native button. Preserve dirty drafts if a duplicate response arrives after new edits.
- [x] Verify focused tests and actual isolated CLI flow; run full tests/lint.

## Task2: Global persistent override

- [x] Record focused vendor REA evidence and exact limits, then write transition tests before implementation.
- [x] Add global active-ID/switching metadata, effective selection semantics, cleanup on deletion, UI and CLI controls. Cancel active macros when effective profile changes; explicit manual Apply remains separate.
- [x] Check persistence/restart/invalid IDs, dirty-editor preservation and native UI.

## Task3: Review and checkpoint

- [x] Fresh review of changes since d4cb84d; address important findings with regressions.
- [x] Update parity/progress and source-grounded comparison report. Keep full-app continuation active.
