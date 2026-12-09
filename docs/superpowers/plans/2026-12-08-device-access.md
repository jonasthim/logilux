# Installer-owned device access implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: use superpowers:executing-plans inline, then include this addendum in the current branch's one fresh final review.

**Goal:** Install required access through normal packages or portable setup.
**Architecture:** Embedded policy, a fixed-path root-only CLI helper, native
package hooks, and an asynchronous GUI authentication action.
**Tech stack:** Rust, udev/logind, pkexec, DEB/RPM/Arch packaging.
**Spec:** docs/superpowers/specs/2026-12-08-device-access-design.md

## Global constraints

- No root GUI or daemon, no world write, no dependency on Solaar.
- No host policy changes during development or tests.
- Keep current 0.8.4 / IPC8; setup does not use service RPC.

## Review focus

- A mask or higher-priority override must not be silently bypassed (task 1).
- Symlink or writable parent must not redirect a privileged write (task 1).
- Missing udev in offline install must yield deferred activation (task 1).
- Authentication cancellation must preserve drafts/live work (task 3).
- Native/AppImage launcher selection must ignore inherited foreign APPIMAGE
  (existing resilience regression plus task 3).

### Task 1: Policy and fixed-path setup

Files: packaging/60-logilux.rules, packaging/logilux.conf,
src/device_access.rs, src/device_access/system.rs, src/main.rs, src/lib.rs.
Interfaces: Status{policy_installed,module_load_configured}, status()->Status,
setup()->Result<SetupReport>, install_system()->Result<SetupReport>,
activate_system()->Result<SetupReport>. No public arbitrary-root argument.

- [ ] Write failing tests for own policy versus Solaar, native/local precedence,
  masks, root-owned regular file replacement and symlink/writable-parent refusal.
- [ ] Run targeted tests RED; implement bounded reads, secure atomic fixed-file
  installation, root-only helper and trusted bounded tool activation.
- [ ] Run targeted/full/headless tests GREEN; update acceptance and commit.

### Task 2: Packages and user installer

Files: scripts/package-release.py, scripts/install-user.sh,
packaging/logilux.install, tests/release_packaging.py,
tests/device_access_install.py, scripts/validate-packages.sh.

- [ ] Write/run RED checks for staged policy/module files, DEB/RPM/AUR install
  hooks and normal installer invoking setup; uninstall must not remove policy.
- [ ] Add package-owned files, root activation hooks and required udev/kmod
  dependencies. Installer calls installed binary's setup; cancellation reports
  incomplete setup and leaves a GUI retry path.
- [ ] Run packaging/installer tests GREEN and disposable package validation.
  Update installation/release docs and commit.

### Task 3: GUI setup and final acceptance

Files: src/desktop/device_access.rs, mod.rs, shell.rs, devices.rs, settings.rs,
native UI fixtures, README.md, docs/parity.md, docs/progress.md,
docs/desktop-design.md, docs/releases/v0.8.4.md, focused acceptance note/images.

- [ ] Write/run RED test proving setup failure/cancellation preserves drafts and
  pending service work; add read-only status card and explicit authentication
  action outside serial RPC. Receive result without blocking rendering; refresh
  inventory/getters only on successful setup.
- [ ] Run native UI and full checks; record remaining physical active-seat limits.
- [ ] Freeze branch and include all addendum code/docs in the one final review,
  package/release acceptance and delivery from the parent plan. Continue 1.0 loop.
