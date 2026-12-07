# Linux G HUB — full application design

Status: proposed, awaiting user design approval. No product implementation exists yet.
Date: 2026-12-07

## Intent and scope

Build a complete Linux desktop equivalent of Logitech G HUB, using REA to recover and verify behavior from the supplied vendor software. The user explicitly requested the **full app**, not a headset utility, UI mockup, or reduced MVP. The connected PRO X 2 LIGHTSPEED is an available validation device, not the scope boundary. The user requires the application to be built in Rust: application-owned desktop UI, core logic and services will use Rust.

The delivery target is functional parity with the application version associated with the supplied 2026.8 installer. Its exact downloaded payload version must be pinned during discovery; a bootstrapper version is not proof of the installed application version. Newer releases require explicit version comparisons rather than silently changing the baseline.

Completion means every discovered feature and device family has an explicit, evidence-backed implementation and acceptance result. Work may be delivered in increments, but an increment must not be represented as the completed full app. Unresolved proprietary algorithms, services, hardware, and platform constraints remain open requirements rather than quietly excluded features.

## Evidence available today

See ../../research/2026-12-07-installer-findings.md for identities and evidence IDs.

- The workspace initially held only lghub_installer(1).exe, with no Git repository or source code.
- REA 6.7.0 is already cached locally and its CLI works. The current agent has no connected REA MCP tools; CLI analysis is an available route without changing agent configuration.
- REA resource inspection identifies an embedded 70,836,656-byte setup executable at original file offset 497068; extraction was verified against its resource SHA-256.
- REA managed inspection identifies that executable as x86-64 .NET Framework 4.7.2 CIL. It is an installer, not recovered application source.
- REA member evidence and corroborating ILSpy decompilation show Logi.Core loading logi_installer_shared.dll; Logi.Engine binds native update/download entry points. Static findings do not establish runtime behavior.
- Linux sysfs identifies a Logitech PRO X 2 LIGHTSPEED receiver (046d:0af7) and StreamCam (046d:0893). No device commands have been sent. Device nodes are unavailable inside the current sandbox; host access needs separate verification.
- Actual G HUB application payload, device catalogue, UI resources, IPC contracts, profile schema, firmware flow, and DSP implementation are not yet inspected.

## Approaches

1. **Native Linux implementation informed by REA (recommended; builder's proposal).** Build a maintained Linux UI and native services around recovered behavioral contracts. Integrate existing Linux device backends where their capabilities and licenses fit; implement missing protocols from verified evidence. This can address Linux input, audio, hotplug and background operation directly, but requires substantial reconstruction and device validation.
2. **Port the vendor frontend and replace its backend.** This was considered for UI fidelity, but adopting a non-Rust frontend would conflict with the user's Rust requirement. Treat any vendor frontend as behavioral reference material for a native Rust implementation. Do not assume the installer proves an Electron frontend.
3. **Run the Windows app through Wine.** May help inspect behavior, but leaves Windows driver, audio processing and input integration unresolved. It is not the proposed full Linux delivery architecture.

Proceed with approach 1 as the proposed design, implemented in Rust throughout. Vendor frontend analysis can inform behavior, schemas and workflows; it does not change the required implementation language.

## Proposed implementation architecture

Rust is an explicit user requirement. The architecture and toolkit details below are builder proposals for review.

- **Desktop:** Native desktop UI written in Rust, with tray operation, single-instance behavior, desktop integration and keyboard-accessible controls. The implementation planner will select a Rust UI toolkit against the required device visualizations, editable curves, accessibility and Linux session support. First supported host is this Linux x86-64 workstation; keep distribution packaging separate from device support.
- **Session service:** Rust process owning profiles, capability discovery, device communication, macro scheduling and events. It continues when the UI closes and exposes typed IPC over an owner-only Unix socket. The native Rust UI and service share versioned Rust request/event types and communicate directly over that socket; there is no unauthenticated localhost control API.
- **Device adapters:** capability-based interfaces for inventory, configuration, assignments, lighting, battery, onboard memory, pairing and firmware. Use hidraw/hidapi and udev for vendor protocols; evaluate libratbag, Solaar, HeadsetControl and kernel interfaces as integrations, respecting their actual scope and licenses. Their existence is not proof of coverage.
- **Input:** evdev/uinput for supported remapping and macro execution, with per-device access rules and explicit collision handling. The UI runs as the normal user. Permission installation must be narrowly scoped; no globally world-writable device nodes.
- **Audio:** PipeWire/WirePlumber integration for routing, virtual processing nodes, playback EQ, microphone effects, metering and application selection. Preserve output levels, latency bounds, and bypass recovery. Vendor DSP equivalence requires measured reference results.
- **Profiles and persistence:** transactional SQLite schema with versioned migrations, stable device identity, per-application bindings, default and persistent profiles, locks and validated import/export. Read-only import of vendor settings must be based on the recovered schema, using backups and provenance.
- **Application detection:** Steam/Proton and native application discovery plus session-specific foreground adapters. KDE/Wayland, GNOME/Wayland and X11 require separate capability checks. A process running is not necessarily the foreground application. Provide explicit manual profile selection when a compositor does not expose a required operation; record any resulting automatic-switching parity gap.
- **Scripting and integrations:** inventory the shipped scripting/API contracts first, then implement compatible lifecycle, events, timing, isolation and user permissions. Never execute imported scripts during preview or import.
- **Updates:** independently version the Linux app and device data. Firmware is a separate verified protocol and transaction, never an arbitrary raw HID write facility exposed by the UI.

## Full feature inventory and acceptance boundaries

This table is a required discovery checklist; it is not a claim that every row exists on every device. Expand and correct it against the pinned application payload before implementation planning is finalized. Do not remove a discovered feature merely because its backend is difficult.

| Area | Required behavior to inventory and implement | Acceptance evidence |
| --- | --- | --- |
| Home and devices | Install/onboarding, discovery, hotplug, reconnect, connection type, battery, capabilities, device settings, recovery | Fresh user launch and real hotplug/reconnect |
| Profiles | Desktop/default/persistent profiles, per-game switching, locks, duplicate/delete, import/export, onboard versus software modes | User-created state survives service/UI restart and device reconnect |
| Games and applications | Library discovery, manually added apps, launchers, Steam/Proton identity, foreground selection and profile bindings | Real native and Proton applications with compositor-specific results |
| Mouse settings | DPI stages/shift, report rate, sensor-specific settings, buttons and supported performance controls | Captured requests/responses and readback on representative hardware |
| Keyboard settings | Layouts, assignments, G-SHIFT, KEYCONTROL layers, multi-action triggers and device-specific actuation | Reference behavior plus physical input/output traces |
| Assignments | Keys, chords, multimedia/system/app commands, disable/default behavior, shifted bindings | Recorded physical triggers produce expected Linux actions |
| Macros | Recording, editing, sequence/repeat/toggle modes, delays, press/release semantics, cancellation and profile transitions | Timed event traces, cancellation tests and no stuck keys after failure |
| LIGHTSYNC | Static/effect/animation editing, zones and per-key lighting, device sync, screen sampling and audio response where present | Reference timing/color traces and physical device checks |
| Headsets and speakers | Battery, sidetone, mute, gain, balance, EQ, surround/spatial behavior, sleep and device-specific options | Hardware readback plus measured audio behavior |
| Microphones and voice | Gain, EQ, filters, gate, compression/de-essing/noise processing, monitoring, presets and sampling where present | Reference audio corpus, transfer/latency measurements and real microphone tests |
| Cameras | Determine the actual G HUB-supported models and camera controls; map supported controls to Linux interfaces | Model-specific reference and Linux capture/control tests |
| Wheels and other supported gear | Inventory steering/pedal, force-feedback, pairing, POWERPLAY and other device-family controls actually present | Model-specific protocol/driver traces and physical acceptance |
| Presets and content | Local factory/user presets, search/preview/apply, import/export and shared preset compatibility | Schema fixtures plus end-to-end user-created presets |
| Account and community | Inventory login, content download/upload, sharing, permissions and remote dependencies | Authorized end-to-end service results; unavailable service access stays unresolved |
| Scripting and SDKs | Lua or other shipped scripting support, lifecycle, events, bindings, game integrations and lighting SDKs | Conformance fixtures and actual integration behavior |
| Firmware and pairing | Inventory delivery/authentication, compatibility checks, pairing and recovery, device/receiver updates | Verified vendor-image identity, model checks and controlled physical validation |
| Settings and lifecycle | Language, startup/tray, diagnostics, update settings, reset/backup, install/uninstall and service lifecycle | Clean-install and upgrade/uninstall tests in Linux environments |

## Reconstruction workflow

1. **Pin artifacts.** Preserve original hashes and extract the application payload without installing Windows redistributables or drivers onto the host. Trace the setup library's public release metadata and use that to fetch the exact payload if necessary. Keep vendor artifacts outside version control.
2. **Inventory the complete app.** Use REA on native binaries, managed metadata, JavaScript/ASAR if actually present, resources, schemas and device definitions. Build a parity ledger with feature, version, entry point, evidence ID, inputs, state transitions, outputs, side effects, device scope and unknowns.
3. **Resolve platform and service boundaries.** Identify Windows driver dependencies, vendor-cloud authentication, licensed DSP and firmware validation. Determine implementation, compatible integration, or an explicit blocked parity requirement for each boundary. Never label an approximation as the original algorithm.
4. **Capture reference behavior when needed.** Static analysis cannot establish live USB behavior, DSP outputs or UI interaction. Use an owned Windows environment and physical devices for gaps that require execution. If that environment is unavailable, continue static work and keep those requirements open; request only the specific missing evidence.
5. **Implement shared infrastructure and complete vertical paths.** Profiles, capability-driven UI, device service and adapters evolve together. Use the connected headset as an early real path while retaining the complete parity ledger. No decorative control may report success without a backend result.
6. **Expand all device and feature families.** Reuse shared behavior while preserving model-specific capabilities and protocol versions. Tests with recorded traces establish replay conformance, not physical hardware support.
7. **Package and verify the full application.** Publish a capability/support matrix and parity report with exact evidence. The full-app acceptance gate fails while any required feature is partial, blocked, unverified or omitted.

## UI behavior

Use familiar G HUB navigation and terminology, with original redistributable UI assets. The device view exposes only capabilities actually detected, with clear unavailable/permission/disconnected states. A connected but unimplemented device is visible with its reason and diagnostics, never silently presented as working.

Functional navigation proposal:

    Devices -> selected device -> settings / assignments / lighting / audio (by capability)
    Games & Profiles -> application -> profiles -> assignments / macros / linked devices
    Presets -> factory / saved / imports / community
    Settings -> background operation / permissions / updates / diagnostics

Layout, visual styling, and component details are builder choices. Fidelity concerns workflow and behavior, not copying a vendor font or logo.

## Reliability, permissions and changes to real devices

Serialize device commands, correlate replies, enforce bounds and timeouts, handle disconnects, and report readback mismatches. Mark cached state as cached. Profile changes are transactional; a failed write must not become a persisted success. Prevent conflicting writers where possible and report ownership conflicts.

Release all synthetic keys/buttons and terminate repeating macros on crash, disconnect, profile transitions or service shutdown. Restrict command capabilities rather than exposing arbitrary shell strings through external input. Import files with size/schema limits and preview their effects.

Do not change firmware, pairing, device flash or host audio routing during discovery. Installation steps that change host permissions/services and destructive hardware operations need concrete operation-specific review. Read-only inspection and local reconstruction remain authorized by the original build request.

## Verification and completion

- Unit/property tests for real parsing, validation, state, timing and protocol risks; do not mirror implementation details.
- Protocol tests from pinned vendor artifacts and captured transactions, including timeouts, mismatched replies and disconnects.
- Integration tests of persistence, service IPC, hotplug and capability negotiation with honest transport boundaries.
- UI tests begin with an empty user installation and create profiles/macros through shipping controls, then restart and verify persistence.
- Real uinput event tests and audio measurements are distinct from mocked backend tests.
- Hardware acceptance lists exact models, firmware, transport and tested features. Additional required hardware must be available before claiming its support verified.
- Distribution tests cover the development host first, followed by reproducible package checks for declared supported distributions and desktop sessions. Packaging alone does not establish hardware or compositor parity.
- Final delivery includes installable Linux artifacts, source/build instructions, checksums, migration/backup instructions, a user guide and the complete feature/device parity ledger.

## Open facts and escalation rules

The full application payload is not yet available locally. Whether it contains portable frontend resources, exact device inventories, settings schemas and usable protocol descriptions remains unknown. Foreground-window access on each compositor, vendor cloud access, DSP equivalence, firmware tooling, and validation hardware are empirical requirements, not decisions the user must guess now.

The builder should investigate these first and update this design with evidence. A genuine inability to match a required behavior must be brought back as a specific result with alternatives. Do not redefine completion to exclude it. Exact visual styling, crate/library selection, internal module names, test harness details and incremental implementation order are delegated to the builder.

## Approval

The full-app scope and Rust implementation language are confirmed by the user. This implementation design remains proposed. Approval authorizes writing the implementation plan and then building toward the complete scope, while host access restrictions and operation-specific irreversible changes remain separate.
