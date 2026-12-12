# Full-parity continuation plan

Full Linux G HUB remains the target. This plan continues after the shared Rust infrastructure/device increment; no approval pause is required for work already requested. Every new adapter requires source/capture evidence and failure tests before writes. Windows 11 now runs the matching G HUB reference with Guest Additions and a clean baseline snapshot. Source conformance, synthetic native DSP comparison, Linux hardware acceptance and full vendor behavior equivalence remain distinct evidence boundaries.

## 1. Complete connected-device audio and camera paths

- [x] Add Rust-owned live camera preview with explicit Start/Stop, bounded capture and decoding, disconnect handling and process/buffer cleanup. Negotiate the format and advertised rate. [Rate negotiation](../../research/2026-12-11-preview-frame-intervals.md)
- [ ] Verify physical camera preview and format/interval restoration across supported drivers and disconnect conditions.
- [ ] Query PipeWire graph and introduce explicitly selected virtual output/microphone routing; route existing independent DSP only after sample-rate/channel and lifecycle tests. Restore prior links/route state on disable/failure. Test with virtual nodes before touching the user's default audio.
- [ ] Reconstruct headset microphone gain/mute and hardware EQ/preset semantics from pinned native feature references and Linux traces. Verify setter readback on deliberately chosen settings, then restore originals; log actual physical acceptance separately.
- [ ] Analyze available Blue VO!CE/native plugin binaries using REA static analysis and retain original evidence. Define measurable filter/compressor/gate contracts; vendor equivalence requires independent reference output or acoustic tests, not UI labels.

Progress: explicit Rust microphone routing and lifecycle are implemented and
synthetically verified. The first-order high-pass now matches retained native
output at the captured default; other chain stages and playback routing remain.
G HUB PRO X2 UI controls have also been observed in the working Windows VM.

## 2. Application switching, macro recording and assignments

- [ ] Discover native/Steam/Proton applications from explicit executable identities and library manifests. Parse VDF using fixtures; do not identify foreground merely from a running process.
- [ ] Implement X11 foreground adapter; add KDE/GNOME Wayland integrations only when their session capabilities allow it. Provide visible manual selection for unsupported sessions.
- [ ] Apply active/persistent profile transitions consistently; cancel/release output on every transition, disconnect and failure. Do not silently auto-apply unverified model settings.
- [ ] Add evdev recording and trigger input with explicit device ownership, hotplug identity, SYN_DROPPED recovery, no recursive self-triggering, release cleanup and a visible recording indicator. Complete text/layout conversion through a tested keyboard-layout adapter.
- [x] Read the connected device's advertised HID++ button identities and capabilities through Assignments. [Button readback](../../research/2026-12-11-assignment-controls.md)
- [ ] Execute typed key/chord/macro/text/launch assignments through narrow adapters; diverted button/G-SHIFT handling must be backed by each model's HID feature discovery.

## 3. Mice/keyboards/LIGHTSYNC and onboard memory

- [x] Implement HID++2 short/long/very-long framing, dynamic feature discovery, software-ID correlation, bounded failure recovery and recorded error/notification fixtures. See the [family increment](../../research/device-families.md).
- [ ] Add DPI, report rate and device-bound constraints from libratbag/Logitech public references; model capability presence alone cannot enable a write.
- [ ] Implement original Rust LIGHTSYNC effect rendering/transport and zone mapping with actual capability queries. Add lighting preview and device readback where available.
- [x] Add read-only onboard profile export and exercise directory checksums, profile checksums, read interruptions and sector boundaries with generated fixtures. [Reader evidence](../../research/2026-12-11-onboard-profile-backup.md)
- [ ] Verify recorded sector images and a physical device. Implement writes and verify interrupted-write recovery before advertising persistence.

## 4. Racing, firmware, pairing and integration surfaces

- [ ] Add model-scoped wheel/pedal calibration, Linux force-feedback handling, safe bounded force tests and recovery on device loss.
- [ ] Reconstruct firmware manifest/signature/transport protocols and recovery modes from public artifacts. Build offline validation/selection first; no unsigned or mismatched firmware path.
- [ ] Implement pairing with explicit selected receiver/device identity and progress/recovery states.
- [ ] Reconstruct community/login/download/SDK boundaries from the retained REA desktop and AST feature evidence. Use actual endpoints/auth schemas with typed request limits; never simulate cloud success.
- [ ] Implement Lua/SDK host integration with explicit capability limits and lifecycle tests; legacy vendor plugins require compatibility work rather than loading arbitrary Windows binaries into the Linux service.

## 5. Acceptance and delivery

- [ ] Maintain docs/parity.md per capability and device, including unsupported/untested states.
- [ ] Broaden desktop/compositor/distribution acceptance and package formats after host-linked x86-64 acceptance.
- [ ] Run whole-branch review, tests, strict lint, build and actual native UI QA after each subsystem. Keep artifacts/source provenance and GPL notices accurate.
