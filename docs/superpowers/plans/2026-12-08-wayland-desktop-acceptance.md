# Wayland Desktop Acceptance Implementation Plan

> Execute inline with superpowers:executing-plans; one fresh final reviewer.

**Goal:** Verify existing native UI and real clipboard copy/paste on isolated Wayland.
**Architecture:** Add an explicit Wayland mode to the current native fixture, with
owned Xvfb→Weston→Logilux processes and private clipboard consumers. Preserve X11
as the default; enforce actual Wayland client/protocol/render evidence.
**Tech Stack:** Python QA helpers, Xlib/XTest, Weston Pixman/kiosk, wl-clipboard;
existing Rust/egui app and IPC7 fixtures.
**Spec:** ../specs/2026-12-08-wayland-desktop-acceptance.md

## Global Constraints

No new product features. Preserve user preview PIDs988394/988400 and personal state.
No physical input/capture/device writes, real clipboard or host desktop access.
Private short user-owned runtime/state paths, no host DISPLAY/Wayland/DBus fallback.
Existing X11 remains default; requested Wayland fails when unsupported, never skips
or silently substitutes X11. Published 0.8.1 notes/assets remain immutable.
Docs and synthetic images accompany verification changes. No schema migrations.

## Review Focus

- A listening socket without a rendered client must not pass backend acceptance.
- Clipboard checks must read real native data, not the app's in-memory fallback.
- Startup exceptions must clean every owned process without touching host sessions.
- Clipboard readers may change focus; subsequent keyboard routes must remain real.
- Existing X11 fixtures and packaged binaries must retain their current behavior.

### Task 1: Isolated Wayland backend for existing native fixtures

**Files:** tests/native_ui.py; tests/native_session.py (new if useful);
tests/wayland_clipboard_ui.py (new); docs/research/2026-12-08-wayland-acceptance.md,
CONTRIBUTING.md, docs/progress.md.
**Interfaces:** LOGILUX_UI_BACKEND=x11(default)|wayland;
LOGILUX_WESTON_BINARY optional local wrapper; owned session setup/cleanup; app env
has private WAYLAND_DISPLAY/XDG_RUNTIME_DIR, no DISPLAY. Backend assertions use
actual client protocol/first-frame and rendered content, not a mode variable.

- [ ] Write a failing native sequence asserting a real Wayland backend and current
  rendered UI; run existing fixture and observe missing/unsupported backend proof.
- [ ] Add owned Xvfb/Weston bootstrap with explicit X11 backend/Pixman/kiosk/no
  user config. Wait for compositor/client readiness; adapt parent window lookup,
  input, captures/resize and clipboard reads to the actual private backend.
- [ ] Run the existing recovery40 sequence on Wayland; actual profile/draft/report
  clipboard reads must succeed. Run existing X11 recovery/character/source/retry
  flows against the same helper; expected unchanged exact requests and no writes.
- [ ] Exercise failed startup cleanup. Record compositor/tool versions, native
  protocol/render evidence and remaining limits. Commit code/docs after GREEN.

### Task 2: UTF-8 paste, CI and bounded delivery

**Files:** tests/wayland_clipboard_ui.py, tests/native_ui.py,
.github/workflows/ci.yml, CONTRIBUTING.md, docs/parity.md, docs/desktop-design.md,
docs/images/wayland-2026-12-08/, docs/1.0-readiness.md, focused acceptance/progress.
**Interfaces:** Private wl-copy producer/wl-paste consumer; existing ImportProfile
request in the synthetic server; current real service import tests stay authoritative.

- [ ] Failing native check: copy UTF-8 profile/report data to the real clipboard,
  paste external fresh-ID JSON into Import, assert the intended name/body and one
  import, zero Apply/RunMacro/Start/Restart. Exercise both window sizes/dialogs.
- [ ] Implement only needed fixture clipboard/import support; fix any reproduced
  existing product defect separately with RED→GREEN before claiming acceptance.
- [ ] Add CI Wayland dependencies and explicit native step/failure diagnostics.
  Run meaningful Rust/full/headless/lint/package contracts when affected; all native
  X11 and Wayland gates pass. Update truthful docs/current synthetic images.
- [ ] One fresh final review, one regression-tested fix pass, final CI and authorized
  merge/branch cleanup. No release for test/docs-only changes; if product behavior
  changes, author patch notes/version and verify all published assets. Archive this
  plan ledger, remove only its workspace, continue the existing 1.0 goal.
