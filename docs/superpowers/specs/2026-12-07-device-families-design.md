# Shared Logitech device families

User has authorized implementing broad device support in Rust. Continue the existing full-parity plan without another approval questionnaire. Work on feat/device-families, preserving the running 0.4 application and profiles.

## Approach
Implement HID++2 feature-based adapters rather than one PID switch per model or a dependency on an external daemon. Reuse Transport; dynamically discover feature indices and versions. Protocol support can cover several models; verification is per feature and device. Implement battery, adjustable DPI (2201/2202), normal/extended report rate (8060/8061), and discovered zone lighting (8070/8071). Preserve PRO X2 Centurion and V4L2 paths. Onboard flash, firmware, physical key assignments and racing need subsequent source-grounded adapters, not fake support.

## Contracts
Parse descriptor report sizes with bounded HID item decoding. Select the actual HID++ interface deterministically over input-only sibling interfaces. Frame 7/20/64-byte reports only when advertised; match device, feature, function and nonzero software ID; distinguish notifications and both error formats. Ping with challenge; unsupported major version is not a feature match. Never retry a failed transaction in the same session. Queries never issue setters.

Explicit Read probes direct address ff first; if that is not a HID++2 endpoint, enumerate slots1..6 separately, using a fresh handle per slot. Each receiver child has its own stable profile identity and explicit slot label; never apply to whichever paired device happens to answer first. Cached child resolution requires the same connected physical parent and is removed when the parent disappears. A disconnected/changed slot is re-probed before writes.

DPI respects advertised discrete/ranged values and uses current/default semantics. Only the selected software stage becomes active DPI; onboard stage programming remains unavailable. Extended DPI validates both axes and preserves lift-off distance; long descriptor lists lacking a complete terminator are rejected pending pagination support. Report rates respect supported flags and read back. Lighting maps discovered effect IDs to per-zone indices, supports Off/Static/Breathing/Cycle where advertised, writes active RAM only (8070 enum0 /8071 volatile bitmask value1 destination), and reports acknowledgement separately from optional readback. Unsupported controls produce actionable per-feature results. Do not silently switch onboard modes.

## UI and compatibility
Expose live device state, advertised DPI/rates/zones and explicit Read for eligible devices. Keep saved preferences, Save/Apply separation, dirty guards and all current views. Receiver children appear independently. Generic HID++ state is optional on Snapshot; wire5 prevents old services ignoring it, profile/database schema4 guards newly supported legacy polling values. Display unverified physical acceptance honestly. No automatic hardware setter or physical microphone capture during QA.

## Acceptance
Literal source-grounded transaction fixtures, wrong endpoint/swid/function/error/truncation/timeout cases, malformed descriptors, range holes, unsupported rate and readback mismatch tests; multi-slot identity/disconnect tests. Full tests, fmt, strict clippy, optimized build, native screenshot check and one fresh whole-branch review. Document pinned sources and exact tested boundaries. Publish branch/PR when concrete; public main is not silently replaced.
