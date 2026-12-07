# StreamCam Native Controls Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [x]`) syntax for tracking.

**Goal:** Add real native Linux camera configuration for the connected StreamCam, preserving the full-app target.
**Architecture:** Query V4L2 control capabilities and current state from the matched capture node. Validate every write against live flags, ranges, steps and menu entries, apply automatic-mode changes before dependent manual settings, and verify readback. The Rust desktop edits profile preferences and invokes explicit application through the private service.
**Tech Stack:** Rust, Linux V4L2 ioctls, existing profiles/IPC/egui desktop.
**Spec:** docs/superpowers/specs/2026-12-07-linux-ghub-design.md

## Global Constraints

- Application-owned desktop UI, core logic and services will use Rust.
- No capture/streaming or camera setting changes during discovery/verification.
- No decorative control may report success without a backend result.
- Query actual hardware bounds and menu entries; do not assume vendor Windows/macOS ranges apply to Linux.

## Review Focus

- USB composite camera metadata nodes must never be treated as capture controls.
- Menu holes (StreamCam exposure values0/2) are rejected even inside numeric min/max.
- INACTIVE/READ_ONLY/GRABBED controls cannot be written; automatic controls are changed first when explicitly requested.
- Readback must equal requested values; a successful ioctl alone is not proof of the outcome.
- An ambiguous match between identical cameras must fail rather than configure the wrong device.

## Task 1: Validated V4L2 control domain and transport

**Files:** src/camera.rs, tests/camera.rs.
**Interfaces:** CameraControl::validate_value(value:i32)->Result<()>, controls(path:&Path)->Result<Vec<CameraControl>>, find_node(device:&Device)->Result<PathBuf>, set_control(path,id,value)->Result<()>.
- [x] Write literal tests for menu holes, range/step checks and inactive/read-only flags. Confirm failures against stubs.
- [x] Implement exact installed-header x86-64 ABI, bounded NEXT_CTRL queries, live range/menu enumeration and G_CTRL. S_CTRL requires explicit invocation and verified G_CTRL readback.
- [x] Discover capture nodes by USB ancestry and serial/bus identity, excluding metadata-only nodes. Reject ambiguous identities.
- [x] Run tests plus read-only actual host query; expected17 verified StreamCam controls and no writes/capture.

## Task 2: Profile/service/desktop integration

**Files:** src/model.rs, src/protocol.rs, src/service.rs, src/desktop/camera.rs, src/desktop/devices.rs, src/main.rs.
**Interfaces:** DeviceSettings.camera is a default-empty map of control IDs to desired values; CameraControls request returns actual control domain; ApplyDevice applies only saved requested controls and returns per-control outcomes.
- [x] Preserve old-profile import through serde default; validate profile map size.
- [x] Implement service query and explicit apply, ordering auto white balance/exposure/focus before dependent manual controls.
- [x] Add native control forms respecting live flags/menu/ranges, Save profile and Apply to device distinction. Display readings as last-read values.
- [x] Run full suite, strict clippy and actual native rendered UI checks without applying host settings.
- [x] Commit source and evidence; camera preview/HDR/EIS and unsupported controls stay explicit full-app gaps.
