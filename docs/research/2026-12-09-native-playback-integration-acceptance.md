# Native playback integration acceptance

**Date:** 2026-12-09. **Scope:** Development application and packaging scripts;
installed release artifacts and complete audio-stack acceptance remain pending.

The application now launches the native Rust playback helper described in
[helper acceptance](2026-12-09-native-playback-helper-acceptance.md). The default
path is beside the actual executable, without a PATH search. Embedded library
and service callers can supply the matching helper explicitly.

This is the initial playback checkpoint. Subsequent
[voice integration](2026-12-09-native-voice-integration-acceptance.md) replaces
microphone capture and records the remaining older virtual-export failure.
The observations below retain their original scope.

## Startup and lifecycle

The child sends a bounded acknowledgement containing its compiled package
version and internal protocol revision. The parent accepts only the complete,
matching prefix from a live child, then independently verifies its authenticated
client identity, selected sink and export ownership. It does not report Running
on a partial acknowledgement. Extra output, another package/protocol version,
truncated EOF and a dead child reject. The parent continues checking child
liveness and acknowledgement output while processing.

Existing five-second startup/rollback and one-second worker Stop budgets remain.
The helper is spawned by the persistent owner thread, retaining parent-death,
process-group, direct-child reaping and scoped export recovery behavior. Missing
and mismatched helpers fail setup and remove the owned export; no pw-cat fallback
or alternative target is selected.

## Modern private-server results

PipeWire 1.6.12 / WirePlumber 0.5.19 / linked libpulse 17.0.0:

- All six application playback cases pass. Measured Flat/edited/Flat amplitudes
  are 0.08000/0.15210/0.08000 left and 0.08000/0.04208/0.08000 right. Export
  identity is stable through updates, the microphone keeps processing, and Stop
  reaps the actual logilux-audio child before the measured silence check.
- Missing-helper setup fails in about 38 ms; mismatched acknowledgement in
  about 48 ms. Both leave zero recovery records. Stalled load/child fail in
  about 3.92 s; stalled cleanup returns in about 4.90 s with one retained record
  for explicit scoped recovery. These are private observations, not universal
  scheduler/server latency guarantees.
- Three saved-revision service cases, three standalone helper cases and all
  five existing microphone regression cases pass.

The first integrated PCM test failed its Stop-silence assertion after changing
the synthetic producer from modern-only pw-cat flags to pacat. An instrumented
run confirmed the helper was gone and pacat had moved from the removed export
to the private default sink. The producer now explicitly forbids fallback and
reconnection; the test asserts no remaining producer stream and retains its
original silence thresholds. This correction applies only to QA input. It does
not weaken the production helper's authenticated ownership or explicit links.
The failed run and diagnostic remain retained.

## Ubuntu 22.04 results and remaining failure

The application/helper were compiled against actual PipeWire 0.3.48 headers and
libraries, with WirePlumber 0.4.8 and linked libpulse 15.99.0. Five of six
application playback cases pass; all three service lifecycle and all three
standalone helper cases pass. The measured combined playback/microphone case
reaches the same correct Flat/edited/Flat stereo amplitudes, then fails its
microphone frame assertion: VoiceStatus is Failed with zero frames because the
unchanged capture child rejects `pw-cat --raw`.

This is an observed remaining application failure. The passing service cases
check saved revisions, export identity and cleanup; they do not prove working
microphone PCM on this baseline. Do not remove the frame assertion or substitute
those narrower passes for complete compatibility. Native capture and affected
microphone/combined regression acceptance remain required before delivery.

All seven private receipts report unchanged audio defaults and zero hardware
devices, including the failing Ubuntu combined run. Owned servers/runtime were
removed. No host service, physical device, microphone or camera was used.

## Packaging and verification

Native staging, portable tar, AppDir and generated AUR recipes include both
executables. User installation copies/removes both and rejects a missing helper
before replacing existing files. Debian/RPM/AUR metadata requires the system
PipeWire client library; AppImage/tar targets also need that system runtime and
its matching SPA plugins. No newer PipeWire library is bundled against older
host plugins. Container validation now executes helper --version and checks
removal; the AppImage lifetime test checks helper availability after the parent
client's extraction disappears. Those installed-artifact checks have been
updated but have not yet been rerun against newly built release assets.

Four packaging contracts and three user-installer checks pass. The packaging
checks compare actual staged/archived/AUR helper bytes, including executable
installation. Parent acknowledgement, explicit helper configuration and helper
version checks were observed failing before implementation, then passing.
Full Rust tests: 472 passed. Headless: 348 passed. Strict all-target/all-feature
Clippy, formatting, Python compilation, shell syntax and Actionlint pass.

Modern evidence: target/native-integrated-modern-{playback,service,helper,voice}-final.
Older evidence: target/headphones-audio-matrix/ubuntu22/native-integrated-{playback,service,helper}-final.
Failure/diagnostic evidence: target/native-integrated-modern-playback and
target/native-integrated-modern-stop-diagnostic. These local directories are
retained evidence, not required source fixtures in a fresh checkout.

No UI interaction changed in this increment. Existing native Headphones UI
acceptance remains separate. Final whole-branch review, installed package/audio
acceptance, physical/acoustic validation and complete vendor DSP equivalence
remain open. This is not a release or a 1.0 completion claim.
