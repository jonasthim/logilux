# Shared Device Families Implementation Plan
Spec: docs/superpowers/specs/2026-12-07-device-families-design.md

## Global constraints
Original Rust; source-grounded framing; explicit hardware Apply; no synthetic claim of physical verification. Existing public app/data preserved.

## Review Focus
Wrong receiver slot/profile identity; notifications mistaken for replies; malformed descriptors accepted as HID++; unsupported DPI/rate/effect setters; flash writes; stale cache after disconnect; old service compatibility.

## Task 1: HID++ framing and transport sessions
Files: src/devices/hidpp.rs; src/devices/mod.rs; tests/hidpp.rs.
Interfaces: ReportSupport::from_descriptor(&[u8])->Self, Hidpp<T:Transport>::connect(T,u8,ReportSupport)->Result<Self>, request(index,function,params)->Result<Vec<u8>>, feature(u16)->Result<Option<Feature>>.
- [x] Write literal report, ping, mismatched response/error and poisoned-session tests; observe RED.
- [x] Implement descriptor framing/parser/session and rerun GREEN.
- [x] cargo test --locked; commit.

## Task 2: Feature adapters and receiver registry
Files: src/devices/hidpp.rs; src/devices/hidpp_controls.rs; src/devices/registry.rs; tests/hidpp_controls.rs; tests/discovery.rs.
Interfaces: HidppState optional battery, sensor/rate/lighting data; Hidpp::state/apply uses DeviceSettings and ApplyReport. Device.hidpp optional address includes parent ID/index/reports. Registry resolves only physically connected parents, enumerates child identities.
- [ ] Write source-derived controls/negative/readback/multi-slot tests; observe RED.
- [ ] Implement adapters and descriptor-aware discovery/registry; rerun GREEN.
- [ ] cargo test --locked; commit.

## Task 3: Service, native UI and delivery
Files: src/{service,protocol}.rs; src/desktop/{mod,devices}.rs; tests/client_versions.rs; README.md; docs/parity.md; docs/research/device-families.md; Cargo.toml/lock.
Interfaces: Snapshot.hidpp_states map and Response::HidppStates; ProbeDevice produces distinct endpoints; ApplyDevice resolves exact live identity. Wire5/profile3.
- [ ] Add wire4 rejection and registry/service contract tests; observe RED.
- [ ] Connect adapters to explicit probe/apply and show live ranges/rates/lighting; keep dirty guard and existing controls.
- [ ] Full suite, strict clippy/fmt, release build and native UI QA; one fresh review and one fix pass.
- [ ] Update documentation, commit, push branch and create PR with validation and physical boundaries.
