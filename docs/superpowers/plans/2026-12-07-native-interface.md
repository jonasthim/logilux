# Native Interface Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [x]`) syntax for tracking.

**Goal:** Replace the rejected generic interface with a native G HUB reference-driven layout, keeping working controls.

**Architecture:** Theme/font/icon/artwork primitives support a narrow navigation rail, contextual device navigation and separated headphones/microphone workspaces. Reuse existing editor/service/DSP paths.

**Tech Stack:** Rust egui/eframe, original painter artwork, bundled OFL Fira Sans.

**Spec:** docs/superpowers/specs/2026-12-07-native-interface-design.md

## Global Constraints

- Rust native UI, original artwork, no vendor executable/assets in distribution.
- Preserve dirty/revision protection, explicit Apply and explicit microphone Start.
- Support940x640 and larger, scrollable content and named keyboard-focusable icons.
- No fake device readings, nonworking Blue VO!CE switches or invented vendor presets.

## Review Focus

- Contextual navigation must leave camera/mouse/keyboard/macros/profile controls reachable.
- New profile selection must not discard unsaved drafts or silently activate hardware.
- Small windows and long device/profile names must keep controls reachable.
- UI geometry must not hide Save/Apply/Stop or cause accidental capture/hardware changes.
- Disabled/incomplete processing must remain visibly distinguishable.

## Task 1: Rebuild the native shell and connected-device workspaces

**Files:** src/desktop/{theme,mod,devices,voice,camera,settings}.rs;
src/desktop/{widgets,artwork,headphones}.rs (new as useful); assets/fonts/*;
Cargo.toml/Cargo.lock; notices/docs.

**Interfaces:** DeviceTab gains Microphone; existing Request/VoiceConfig unchanged.
Theme/icon/artwork functions accept Ui/available geometry and do not touch devices.

- [x] Bundle OFL fonts and build black/charcoal/cyan typography, named icons and detailed original device artwork.
- [x] Rebuild shell, profile selector and contextual rail; retain dirty guards and all global pages.
- [x] Rebuild gallery and headphones EQ/settings; make microphone a focused separate workspace using existing processing controls.
- [x] Build and inspect native screens, exercise profile save/navigation/disable/stop at1180x780 and940x640 without physical recording or Apply.
- [x] Run existing suite, strict clippy/fmt/release build; get one fresh review and fix material findings; package and open the revised app while preserving old drafts.

Expected checks: cargo test --locked; cargo clippy --locked --all-targets --all-features -- -D warnings; cargo fmt --check; cargo build --release --locked --all-features. Native screenshots and actual interaction establish the visual acceptance boundary.
