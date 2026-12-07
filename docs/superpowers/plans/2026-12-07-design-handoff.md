# Design Handoff Implementation Plan

> Execute inline using superpowers:executing-plans; preserve the provided design and current functional adapters.

**Goal:** Implement the supplied37-screen Logilux handoff as a working native Rust interface.
**Architecture:** Central theme/fonts/SVG assets and reusable widgets; UI-only support/read-time/draft/dock state; existing IPC/device/DSP paths remain authoritative. New catalogue, search and assignment editing use typed existing data.
**Tech:** Rust/egui0.38, bundled OFL Inter/JetBrains Mono, embedded supplied original SVGs.
**Spec:** docs/superpowers/specs/2026-12-07-design-handoff.md (user-supplied).

## Global constraints
Window1280x800/min940x640, custom48px title bar,68px global rail,232px device pane. No sample readings. Save/Apply separate; no Apply for microphone; no automatic capture/writes. Native X11/Wayland build; preserve source/runtime compatibility and uncommitted drafts. Fonts/assets bundled, no runtime CDN. Retain all0.5 HID++ feature controls, receiver rescan and errors even where the handoff predates them.

## Review focus
Small windows/long profile names keep Stop/Save/Discard reachable; catalogue facts never imply working adapters; background snapshots never refresh reading timestamps; dirty switching/search cannot lose edits; keyboard title-bar/close behavior and microphone restart remain explicit.

## Task 1: Theme, fonts, SVGs and shared widgets
Files src/desktop/{theme,widgets,artwork}.rs, assets, Cargo.toml/lock, notices.
Interfaces title/mono, support badge/button/card/stage; draw(ui,kind,size) and draw_tinted preserve signatures.
- [x] Bundle licensed fonts, exact handoff SVGs and tokens; compile against current APIs.
- [x] Style controls and dot-grid artwork stages; verify native rendering and existing widget behavior tests, cargo test --locked; commit.

## Task 2: UI state, support, catalogue and search models
Files src/desktop/{presentation,catalogue}.rs, tests or module tests.
Interfaces typed SupportLevel and feature support derived from device/runtime; last-read metadata only on explicit read responses; local Tile/List preference; change count from saved/draft; catalogue filter/search results return typed routes.
- [x] Meaningful tests for support/read timestamps/dirty counts/catalogue filters/search; observe RED then implement GREEN.
- [x] Full suite and commit.

## Task 3: Window shell, home, device overview and dock
Files src/desktop/{mod,shell,devices,overview}.rs.
Interfaces fixed title/global rail/device pane; existing App.send/save/switch_profile; typed view states; floating dock explicit Apply/dirty and mic restart semantics.
- [x] Implement native window controls, persistent tile/list gallery, side panes, device-type routes, hotspot overview/readout and disconnected draft controls.
- [x] Test dirty guards/restart request ordering/long-name Stop geometry; native1280/940 QA; full suite, commit.

## Task 4: Headphone, camera, mouse and keyboard pages
Files src/desktop/{headphones,camera,devices,assignments}.rs.
Interfaces existing settings and actual adapter ranges; software EQ separate; generic identity inspector; all Assignment variants.
- [ ] Rebuild EQ graph/inspector, grouped V4L2 cards with automatic-mode guards, sensitivity/rate/lighting and complete saved assignment editor.
- [ ] Exercise graph/assignment validation and real saved-request paths without hardware setters; full suite, commit.

## Task 5: Microphone interface
Files src/desktop/{voice,voice_effects}.rs.
Interfaces existing VoiceConfig/presets/StartStop; single selected advanced stage; highpass/log frequency EQ graph; transport/status uses real frames/peak.
- [ ] Implement preset list, EQ/cleanup grids, single detail strip and explicit restart after saved edits; preserve independent numeric processing contracts.
- [ ] Update deliberate disclosure behavior test with pointer selection; verify global Stop and restart only from saved profile; full suite, commit.

## Task 6: Profiles, macros, presets and settings
Files src/desktop/{profiles,macros,settings}.rs, dialogs.
- [ ] Rebuild list/detail views and import/export/delete dialogs; retain all macro storage/play/cancel, persistent override and audio/service diagnostics.
- [ ] Native empty/populated/error QA; full suite, commit.

## Task 7: Catalogue and command palette UI
Files src/desktop/{catalogue,palette}.rs and shell.
- [ ] Implement facets/search/details, report-device action, and keyboard CtrlK/arrows/Enter/Esc navigation from the real searchable models.
- [ ] Verify routes preserve dirty drafts and never invoke writes/capture; full suite, commit.

## Task 8: Acceptance, fresh review and delivery
- [ ] Native reference/actual1280x800 and940x640 matrix including all page families, empty/disconnected/error/long-name states.
- [ ] Full suite, strict clippy/fmt/release; one fresh review and one material fix pass with meaningful regressions.
- [ ] Record real coverage/deviations; package/install/uninstall; publish reviewable branch/PR and leave existing running sessions/data intact.
