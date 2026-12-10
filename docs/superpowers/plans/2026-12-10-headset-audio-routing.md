# Headset audio routing implementation plan

> **For agentic workers:** Use superpowers:executing-plans inline with the standing native workflow. One fresh review covers the whole new audio branch.

**Goal:** Repair existing microphone/EQ routing for bounded auxiliary layouts and automatically associate the selected headset's output.

**Architecture:** Preserve typed ordered channel positions across inventory, native formats and graph proofs. Associate USB audio endpoints by ALSA card and canonical physical USB ancestry; validate selection in the service as well as the UI.

**Tech stack:** Rust, PipeWire SPA, egui, Python private audio/native desktop harnesses.

**Spec:** [Design](../specs/2026-12-10-headset-audio-routing-design.md).

## Global constraints

- No host audio/device/camera/service/package/policy access during QA; use existing isolated container/server/desktop fixtures.
- Preserve frozen release artifacts and the three existing stashes; no additional worktrees.
- Complete actual 0.13.1 release acceptance before changing Cargo/IPC or its fixtures.
- Next increment uses 0.14.0 / IPC14 for changed transient wire identities, without profile/database migration.
- No new effect, arbitrary multichannel mixer, guessed hardware writes or weakened readback.
- Documentation and original synthetic screenshots accompany behavior changes.

## Review focus

- Channel labels, count and order must agree at parser, SPA format and live ports; replacement invalidates readiness.
- No PCM before route proof; rejected/failed starts retain bounded cleanup and working Stop.
- Two identical headsets, misleading names or reused ALSA card indexes must not route to the wrong unit.
- A running session remains owned by its original device/profile when the user changes pages.
- Unsupported/missing metadata must be actionable; physical and synthetic acceptance remain distinct.

## Task 1: Ordered auxiliary channel layouts

**Files:** New `src/audio_layout.rs`; `src/lib.rs`, `src/capture.rs`, `src/capture_pcm.rs`, `src/playback/{target,links}.rs`, `src/native_audio/stream.rs`; affected parser/graph/native helper tests and README/parity/acceptance docs.

**Interfaces:** One serializable layout type exposes ordered native channel labels and frame sizes. Capture consumes mono/stereo variants; playback targets require a two-channel variant. The native stream receives the same physical layout. Virtual microphone export stays canonical MONO.

- [ ] Add semantic regressions using the actual private aux0 / aux0,aux1 observations, layout identity replacement and unexpected port order. Run focused headless tests in the existing audio QA container. Expected: assertions fail because AUX layouts are rejected or mapped to canonical ports.
- [ ] Add generated native helper cases for mono/stereo AUX capture and stereo AUX playback, measuring known PCM and channel order. Run through `tests/private_audio.py` inside the isolated container. Expected: capture fails with the reported unsupported-layout error and playback fails its bounded startup.
- [ ] Implement shared typed layout parsing/serialization, exact native positions, capture conversion and playback route matching. Retain all serial/client/port ownership and readiness checks. Expected: new regressions and existing capture/playback helper tests pass.
- [ ] Run full/headless Rust suites, strict Clippy/fmt and the existing private audio suites; document confirmed compatibility and remaining physical uncertainty. Expected: no failures; explicit ignored harness cases stay separate.
- [ ] Commit this independently testable compatibility repair and record evidence in the ledger.

## Task 2: Automatic headset output association

**Files:** Focused audio identity module and fake-sysfs tests; `src/audio.rs`, device discovery identity, service/protocol snapshot and Start validation; `src/desktop/playback.rs`, headset view and relevant native fixtures; README/parity/desktop design/acceptance docs.

**Interfaces:** Transient audio inventory exposes verified owner device IDs from ALSA card/USB ancestry. The GUI selects a unique matching output and offers only same-owner alternatives. Start re-resolves current device/endpoint identities before helper launch; it does not change system defaults.

- [ ] Add failing ownership tests for two same-model units, conflicting/missing metadata, card reuse/reconnect, misleading descriptions and multiple outputs. Expected: current unrestricted picker/service cannot enforce the requested association.
- [ ] Implement bounded identity resolution with a parameterized sysfs root; connect inventory and service validation. Expected: exact physical matches pass, missing/conflicting matches fail without a fallback.
- [ ] Update automatic/ambiguous/unavailable output UI and preserve existing active-session Stop. Add native X11/Wayland fixture flows and minimum-size screenshots. Expected: unique output needs no manual picker and unrelated outputs are unavailable.
- [ ] Replace the misleading hardware-Apply software microphone message while retaining explicit spatial-audio limits and onboard-EQ failures. Add report regression before the change. Expected: hardware results remain truthful and software Start remains discoverable.
- [ ] Run affected service/UI tests, full suites, private audio and native desktop checks; commit code and documentation together.

## Task 3: Integration and delivery

**Files:** Cargo/protocol/fixtures version where required, authored `docs/releases/v0.14.0.md`, README/parity/design/progress and focused acceptance.

- [ ] Verify combined saved-revision, Start/Restart/Stop, disconnect/recovery and owner-switch behavior on the supported private server baselines. Expected: measured PCM, bounded resources and unchanged unrelated defaults/routes.
- [ ] Obtain one fresh whole-audio-branch review. Correct Critical/Important findings in one RED/GREEN pass; retain any declined scope/remaining physical limitations. Do not re-review merged runtime/footer code.
- [ ] Inspect final hosted CI/package gates, merge and remove the feature branch remotely/locally after switching away.
- [ ] Publish through Actions, verify actual downloaded assets/source/notes and run the relevant actual AppImage audio UI checks. Record AUR recipe versus registry outcome separately. Do not claim physical headset acceptance or 1.0 readiness from synthetic results.
