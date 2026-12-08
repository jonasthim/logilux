# Logilux contributor instructions

Logilux is an independent open-source Linux application written in Rust.
Preserve the distinction between implemented code, synthetic verification,
physical hardware acceptance and complete vendor behavior equivalence.

## Documentation is part of every change

Update documentation in the same change as behavior, UI, setup, packaging or
support changes. Do not leave docs for a later PR.

- Update README.md for user-visible workflows, requirements and downloads.
- Update docs/parity.md whenever implementation or verification status changes.
- Update docs/desktop-design.md and relevant screenshots when documented UI or
  interaction changes; use synthetic fixtures, never private user state.
- Record significant implementation/validation results in docs/progress.md and
  a focused acceptance note where useful.
- Keep CONTRIBUTING.md and docs/releases/README.md accurate for development,
  verification and release procedures. Write notes for new releases; do not
  rewrite published release notes to describe later builds.
- Verify documented commands and links relevant to the change. State remaining
  limits honestly; catalogue entries and preset values do not prove parity.

Before merging, verify code and docs describe the same shipped behavior.
After merging, delete remote and local feature branches, switching worktrees
away first and preserving uncommitted work.

## Pre-1.0 development

Schema and IPC changes are allowed before 1.0. Prefer the current app's clean
model; do not add compatibility migrations solely to support old development
builds. Document breaking changes and handle existing personal data deliberately.
