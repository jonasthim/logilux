# Video-only webcam discovery implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans.

**Goal:** Discover the existing catalogue's BRIO 4K Stream 046d:086b through video4linux, without HID requirements.

**Architecture / short design:** Independently enumerate USB ancestors of video4linux nodes. Group interfaces by physical USB ancestry; join HID entries only when they share that ancestor. Preserve the descriptor-scored HID endpoint and address when joining. Camera IDs consistently use USB topology plus serial when available, so they cannot transfer during duplicate-serial hot-plug. This supersedes the initial serial-only compatibility choice after a reproduced review finding; old development camera preferences require re-entry, without migration. Discovery reads sysfs only; camera control resolution uses the same identities and retains per-node QUERYCAP capture filtering and ambiguity rejection.

**Tech Stack:** Rust, existing std/libc/sysfs V4L2 adapter. No new dependency, IPC7/schema5 unchanged.

**Spec:** Short design above. Standing authorization covers autonomous fixes and release; preview work is preserved on feature/webcam-preview plus stash.

## Global constraints

- No capture, device writes, invented vendor equivalence or physical BRIO acceptance claims.
- Preserve HID discovery if video4linux is absent and discover video if hidraw is absent.
- Catalogue labels do not establish hardware acceptance. No pre-1.0 migration machinery.
- Native QA requires complete Xvfb readiness within15s, bounded partial announcements and owned cleanup; application assertions are unchanged.

## Review focus

- Missing HID directory must not return before video enumeration.
- Multiple video/metadata nodes must not duplicate a camera.
- Same-model cameras and duplicate/empty serials must not select another unit.
- HID/video composite entries must retain the scored HID control interface/address and share one topology-plus-serial identity.
- Metadata-only nodes must not become camera control targets; ambiguous capture nodes must fail.

## Task 1: Discovery and identity regression fix

Files: src/devices/mod.rs, new src/devices/video.rs, src/camera.rs, tests/discovery.rs.

- [x] Add failing video-only BRIO, multi-interface, two-unit, no-serial, duplicate-serial, unrelated vendor and HID/video join tests. Run cargo test --no-default-features --test discovery; observe missing camera failures.
- [x] Implement independent sysfs enumeration and shared physical identity matching; update camera node resolution without VID/PID-only fallback.
- [x] Add scripted node-resolution tests for capture-vs-metadata, wrong unit and ambiguity; run targeted tests RED then GREEN.
- [x] Update README, parity, progress and focused acceptance; run full/headless/fmt/Clippy checks; commit.

## Task 2: Review and 0.8.3 delivery

- [x] One fresh whole-branch review; regress each Important fix once, ledger minor deferrals and rulings.
- [x] Author new 0.8.3 notes and bump package version; verify release packaging contracts.
- [x] Push/CI/package checks, merge and delete branch, publish prerelease and verify all nine artifacts against frozen source and notes.
- [x] Archive acceptance/ledger; preserve preview work while the user-prioritized headphone EQ workflow proceeds.

Delivered0.8.3 atc429f44; full frozen-source/all-nine-asset and downloaded AppImage
acceptance is recorded in the focused research note. Physical BRIO confirmation
remains pending. Preview resume order changed under the latest user steering.
