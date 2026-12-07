# High-pass acceptance and review decisions

The0.3.0 increment adds the measured Rust first-order high-pass, saved enable
and20–400Hz cutoff, existing microphone routing integration and upgrade guards.

Verification:106 automated tests,3 explicit synthetic PipeWire route tests,
9 optimized high-pass tests, strict clippy, fmt and optimized build. Native UI
saved135Hz then retained it when disabled. Physical input was never started.
The current native window was also opened on the user's actual desktop using
a private copy of saved profiles, preserving the previous window and data.

A fresh reviewer found two Important persistence problems at411b177. Regression
tests first reproduced both, then passed after database/profile versioning and
legacy-default serialization fixes. Actual packaged0.2.0 now refuses both the
new database and schema2 exports. The1048548-byte legacy profile imports,
duplicates, exports and restores without default-field growth. No Critical or
Minor findings were reported. No second review was requested.

## Decisions and limits

- Continue in the dedicated feat/linux-ghub checkout and established design.
  This preserves existing project context; unrelated changes would require
  separate review, and no unrelated working-tree changes were present.
- Normalize finite enabled PCM before recurrence. This prevents overflow;
  captured vendor comparison therefore applies to normalized input only.
- Use IPC3. Older services cannot erase the field through mixed-version socket
  writes; upgrading requires stopping the older GUI/service. Explicit v1
  shutdown is retained.
- Keep physical acoustics and complete Blue VO!CE/spatial equivalence outside
  the synthetic claim. Real acoustic and complete-chain acceptance remain.
- Root verifies the final package's source identity, contents, installed CLI
  and uninstall. Distribution/compositor portability beyond this host remains
  unverified.
- Use database/profile version2 and omit only exact disabled60Hz defaults.
  This prevents downgrade field loss and legacy profile expansion; older builds
  intentionally cannot open upgraded data. Schema1 remains readable by0.3.0.

No vendor executable or analysis workspace is included in the release archive.
