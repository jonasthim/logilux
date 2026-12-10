# Headset audio routing correction — work in progress

## Report and reproduced boundaries

The user reports PRO X2 microphone startup failing with “Capture channel layout
is not yet supported” and playback EQ failing with “Operation timed out”. The
physical device's exact audio channel map is not yet established. A pending
read-only diagnostic was requested once; the device description's “Pro” suffix
does not prove a layout.

On an owned PipeWire 0.3.48 / WirePlumber 0.4.8 server with no hardware monitors,
the 0.13.1 SourceTarget parser rejects actual generated `aux0` and `aux0,aux1`
sources with that capture error. The paired helper starts an ordinary FL/FR sink
in about 40 ms, but its AUX0/AUX1 sink times out after 4.008 s. This establishes
a real unsupported configuration, not physical attribution or full vendor parity.

## Ordered layout correction

Development 0.14.0 uses a shared typed layout for MONO, FL/FR, AUX0 and AUX0/AUX1.
Inventory parsing, native SPA format construction and route proofs retain the
same ordered physical labels. Capture converts one/two channels to the existing
mono DSP; playback remains two channels. Unknown/missing/unsupported maps fail
before helper startup with the map and a device-profile suggestion. If present,
the Pulse sample specification must agree with the map's channel count.

OutputTarget now carries its layout, so a changed map on the same name/serial
invalidates the pinned target. Native port identity, authenticated client PID,
exact links, readiness-before-PCM, bounded buffering and replacement cleanup
remain required. The exported Logilux Microphone remains canonical MONO.

Four semantic regressions first fail in capture parsing/PCM admission, playback
layout identity, auxiliary graph ports and early unsupported-map rejection.
Two further channel-count disagreement tests also fail before validation is
added. Native auxiliary capture fails with the reported unsupported-layout error,
and native auxiliary playback times out after 4.05 s before correction.

After correction, all five native capture and four native playback helper cases
pass on that isolated server. AUX mono measures 500 Hz magnitude 0.10000 with no
2000 Hz component; AUX stereo downmix measures 0.05000 / 0.02000. AUX playback
measures 0.08000 in the intended left/right channels with cross components below
the test's 0.003 threshold (printed as 0.00000). Source/sink replacement terminates
the helper. Ordinary mono/stereo, shared-source recording, backpressure, EOF,
truncated frames and missing targets also pass. The receipt reports zero
hardware devices, unchanged defaults and removal of owned servers/runtime.

The first build attempt used the runtime-only container and failed for missing
CMake before running tests; it is excluded. The first green native compilation
missed one explicit test target layout initializer; that compile failure was
corrected before the successful native run and is not counted as acceptance.
Logs remain in `.superpowers/sdd/2026-12-10-headset-audio-routing`.

## Remaining integration and delivery

Full validation passes 698 all-feature and 523 headless Rust tests, with 37
explicit external/harness entry points ignored in each. Strict Clippy/fmt pass.
The final parser/count validation build then passes all 29 private audio cases:
12 native helpers and 17 playback/service/voice lifecycle cases. This includes
virtual-source PCM, stable microphone Restart, rejected replacements, service
ownership, crash cleanup, blocked-control Stop and legacy recovery. The owned
server receipt again reports zero hardware devices and unchanged defaults.

Automatic headset
output association, service-side owner validation, misleading hardware-Apply
microphone wording, the fresh audio-scope review and 0.14.0 package/publication
acceptance remain unfinished. The onboard-EQ readback mismatch remains separate;
its verification is not weakened. No physical headset/camera, host audio route,
package, policy, service or VM is modified by this automated QA.

The source increment uses IPC14 because the transient output identity changes.
Profile/database schemas are unchanged, with no development compatibility
migration. Published 0.13.1 remains IPC13 and does not include this correction.
