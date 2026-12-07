# Rust Application Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [x]`) syntax for tracking.

**Goal:** Build the native Rust desktop, device service, persistent profiles and executable configuration paths that the complete Linux G HUB application requires.

**Architecture:** A Rust desktop communicates with a separate user-session Rust service over an owner-only Unix socket. Shared domain types validate profiles, device settings and macro sequences; adapters report actual hardware results and never turn saved intent into a claimed device success. REA evidence and a feature ledger drive subsequent device-specific and DSP implementation plans.

**Tech Stack:** Rust 2024, egui/eframe native UI, SQLite through rusqlite, serde JSON IPC, libc for Linux HID/input and Unix process integration. Pin resolved versions in Cargo.lock.

**Spec:** docs/superpowers/specs/2026-12-07-linux-ghub-design.md

## Global Constraints

- Full G HUB equivalent remains the final target; completing this plan is an implementation increment, not a full-parity claim.
- Application-owned desktop UI, core logic and services will use Rust.
- First supported host is this Linux x86-64 workstation.
- The UI runs as the normal user. No globally world-writable device nodes.
- The native Rust UI and service share versioned Rust request/event types and communicate directly over an owner-only Unix socket.
- No decorative control may report success without a backend result.
- Tests with recorded traces establish replay conformance, not physical hardware support.
- Vendor files stay ignored and are used as analysis inputs; the app ships original code and normalized functional facts.

## Review Focus

1. Empty first launch must allow the user to create a usable profile without seeded state (Task 2 and Task 5).
2. Disconnects, permission denial and unknown device models must remain visible and cannot become successful configuration writes (Task 3).
3. Invalid import, stale updates and process interruption must preserve the last valid profile database (Task 2).
4. Macro failure/cancellation must release every key the program has pressed (Task 4).
5. A second app launch, stale socket or unresponsive audio server must not hang or corrupt the UI/service (Task 3 and Task 5).

## File Structure

- Cargo.toml, src/lib.rs: package, public module boundaries and dependency features.
- src/model.rs: validated domain types and capability/configuration semantics.
- src/store.rs: SQLite migrations and transactional profile/macro CRUD/import/export.
- src/devices/mod.rs, src/devices/sysfs.rs: stable device discovery and capability mapping.
- src/devices/transport.rs, src/devices/headset.rs, src/devices/hidpp.rs: bounded HID communication and verified device-specific protocols.
- src/audio.rs: Linux audio inventory/volume adapter and explicit unavailable states.
- src/dsp.rs: playback/microphone processing primitives and measured numeric tests.
- src/macros.rs, src/input.rs: macro scheduler and Linux uinput output with release cleanup.
- src/protocol.rs, src/service.rs, src/client.rs: typed local IPC, ownership, deadlines and user-session service.
- src/desktop/mod.rs, src/desktop/theme.rs, src/desktop/devices.rs, src/desktop/profiles.rs, src/desktop/macros.rs, src/desktop/settings.rs: native Rust views and background client worker.
- src/main.rs: GUI/default command, daemon and diagnostic CLI.
- tests/domain.rs, tests/store.rs, tests/discovery.rs, tests/macros.rs, tests/service.rs: externally visible behavior tests.
- data/device-catalog.json: normalized model/USB-ID/type/capability facts with artifact provenance.
- packaging/ghub-linux.desktop, packaging/ghub-linux.service, scripts/install-user.sh: user-scoped desktop/service installation.
- docs/parity.md, README.md: full feature progress and reproducible build/run instructions.

## Task 1: Validated profile and configuration domain

**Files:** Cargo.toml, src/lib.rs, src/model.rs, tests/domain.rs.
**Interfaces:** Produces Profile::new(name: &str) -> Result<Profile>, Profile::validate(&self) -> Result<()>, DeviceSettings, MacroDefinition, MacroStep, LightingEffect and stable IDs. Profile serialization has schema_version=1; UUID identity is generated once and survives export/import.

- [x] Write domain tests for whitespace-only names, overlong names, DPI outside 50..=44000, report rates outside the supported numeric set, non-finite/out-of-range EQ, invalid sidetone, malformed macros and validated JSON round trips. Expected failures are missing validation, not test-only text checks.
- [x] Run `cargo test --no-default-features --test domain`; confirm the new behavioral assertions fail before implementing their validation.
- [x] Implement shared domain types and semantic validation. Capability adapters later enforce model-specific narrower limits.
- [x] Run the domain tests and complete backend suite. Expected: zero failing tests.
- [x] Commit task with its verification result in docs/progress.md.

## Task 2: Real profile and macro persistence

**Files:** src/store.rs, tests/store.rs.
**Interfaces:** Consumes Task 1 domain types. Produces Store::open(path), Store::profiles(), Store::save_profile(profile, expected_revision), Store::delete_profile(id), Store::export_profile(id), Store::import_profile(bytes), Store::save_macro(definition), Store::macros(). Mutations return validated saved objects and increment revisions; duplicate import IDs are rejected rather than overwritten.

- [x] Write tests creating an empty database, creating a profile via the public API, reopening and checking the same profile/UUID/settings; rejected invalid imports and stale updates preserve data; deletion handles active selection; macro definitions survive reopen.
- [x] Run `cargo test --no-default-features --test store`; verify failures for the missing persistence behavior.
- [x] Implement migrations and transactions, limits and typed revision conflicts; store serialized validated settings with separately indexed identities/names/revisions.
- [x] Run persistence tests and backend suite. Expected: zero failing tests and no temporary state outside each test directory.
- [x] Commit task and verification ledger.

## Task 3: Device discovery, local service and live Linux adapters

**Files:** src/devices/*, src/audio.rs, src/protocol.rs, src/service.rs, src/client.rs, tests/discovery.rs, tests/service.rs, data/device-catalog.json.
**Interfaces:** Consumes Task 1 types and Task 2 store. Produces discover(root: &Path) -> Vec<Device>, DeviceBackend::apply(device_id, settings) -> Result<ApplyReport>, Request/Response version=1, Client::request(Request) -> Result<Response>, serve(state_dir). Each ApplyReport distinguishes saved settings, applied controls, unavailable capabilities and failures. No arbitrary shell evaluation is exposed.

- [x] Write fixture-based discovery tests for composite HID devices, missing sysfs fields, stable physical/serial identities, unknown models and vendor filtering. Write real Unix-socket integration tests for profile CRUD, malformed/oversize requests, stale socket, second service and ownership/mode restrictions.
- [x] Run tests; confirm behavior fails before implementation.
- [x] Implement sysfs discovery and factual catalogue; implement bounded correlated HID transactions only for source-backed commands; write protocol tests using captured/literal messages before their adapters. Integrate pactl through typed arguments with bounded process completion and structured status; test malformed/absent output as unavailable.
- [x] Implement normal-user service lifecycle with directory mode0700/socket0600, instance lock and explicit stale-socket recovery; deny data mutation until request validation and report store conflicts.
- [x] Run backend suite and a read-only `devices`/`doctor` command against this host. Expected: actual connected Logitech devices visible; sandbox/device permission failures accurately reported.
- [x] Commit task and verification ledger.

## Task 4: Macro execution and audio processing behavior

**Files:** src/macros.rs, src/input.rs, src/dsp.rs, tests/macros.rs.
**Interfaces:** Consumes validated MacroDefinition. Produces execute(definition, sink: &mut impl EventSink, cancellation) -> Result<ExecutionReport>; EventSink::key(code, pressed); LinuxInputSink via uinput. DSP produces validated biquad settings, process_block(input, output), reset and bypass. Virtual audio routing is a separate adapter and must not be claimed from numeric tests.

- [x] Write tests for ordered press/release/delays, repeat bounds, cancellation, sink failures, automatic release, invalid input and bounded gain/finite audio output; expected numerical values use independent reference calculations or literal fixtures.
- [x] Run focused tests and verify failures before implementation.
- [x] Implement scheduler, uinput device/output and cleanup; provide explicit manual execution and cancellation first. Recording/physical assignment triggers require separately verified input ownership and remain ledgered until implemented.
- [x] Implement playback EQ primitives, gate/compressor and bypass with deterministic numeric validation. Do not label independent effects as Blue VO!CE or DTS algorithm equivalence without measured reference evidence.
- [x] Run full backend suite. Expected: zero failures, no stuck synthetic keys in fault/cancellation fixtures.
- [x] Commit task and verification ledger.

## Task 5: Working native Rust desktop

**Files:** src/desktop/*, src/main.rs, tests/service.rs.
**Interfaces:** Consumes Task 3 Client/Request/Response and Tasks 1/2 domain/store behavior. Background worker sends snapshots and completed operations to UI; rendering never waits on HID, socket or audio operations.

- [x] Write integration tests for the actual client sequence used by first launch: connect/start service, load empty profiles, create/select/save/reload/export/import and delete; hardware apply must preserve explicit failures. Add view-model tests only for selection reconciliation, request ordering and error presentation risks.
- [x] Run tests and confirm missing consumer behavior fails.
- [x] Build original dark desktop UI with device cards, device configuration views, profiles/application bindings, macro editor, lighting/EQ editing, settings and diagnostics. Capability gaps have concrete reasons and remain in parity.md. Profile edits are drafts until saved; hardware apply is a separate acknowledged operation. Original vector illustrations can be drawn in Rust.
- [x] Build and launch the actual native executable in an isolated test state directory; verify first-launch CRUD/restart behavior, no-device/permission states and window responsiveness. Capture an actual rendered frame for layout inspection. No browser frontend is used.
- [x] Run `cargo test --all-features`, `cargo clippy --all-targets --all-features -- -D warnings`, `cargo build --release`; expected all pass. Fix defects with regression tests.
- [x] Commit task and verification ledger.

## Task 6: Packaging, review and next full-parity plans

**Files:** packaging/*, scripts/install-user.sh, README.md, docs/parity.md, docs/progress.md.
**Interfaces:** Consumes release binary. Installation is explicitly invoked and user-scoped; no system changes are made merely by building or launching.

- [x] Add install/uninstall instructions and artifacts, build/run/diagnostic CLI guide and profile backup/recovery steps.
- [x] Verify desktop/service definitions against produced binary flags and perform isolated install-path checks; test commands do not overwrite existing user data.
- [x] Review complete branch with a fresh reviewer, resolve important findings and rerun required checks.
- [x] Update every parity row with evidence, separating implemented, partially implemented, unverified and blocked. Preserve all remaining full-app requirements and write subsequent plans for uncovered features; do not mark the user's full-app objective complete.
- [x] Commit this increment, leave a runnable executable and exact progress record.
- [ ] Continue the full-parity subsystem work in 2026-12-07-full-parity-next.md; the complete G HUB objective remains unfinished.
