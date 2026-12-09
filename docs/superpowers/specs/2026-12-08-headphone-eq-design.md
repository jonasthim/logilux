# Headphone playback EQ design

Standing user request: complete the existing Rust app, keep documentation current,
place software EQ under Headphones, support dragging bands and inline presets.
The autonomous loop opts out of design questionnaires. This design records the
implementation choices; it is not evidence that playback processing is shipped.

## Intent and existing behavior

The ten-band DeviceSettings.eq is saved but not connected to playback. A hover-only
graph and numeric inputs live on a separate SoftwareEq route; Flat/Bass lift/Voice
clarity presets live elsewhere. Existing dsp::Equalizer supports stereo. Microphone
processing is an independent explicit Start/Stop route and must remain running
through unrelated playback changes. The physical PROX2's saved flat onboard gains
still read7/4/0/3/6, so do not equate playback processing with repaired onboard EQ.

## Approaches and choice

1. Reuse the Rust equalizer with a PipeWire-Pulse module-pipe-sink FIFO input and
   pw-cat playback pinned to the chosen output. Chosen: retains our tested
   DSP, existing audio prerequisites and explicit microphone-style lifecycle.
2. PipeWire filter-chain builtin EQ: less PCM plumbing but another DSP implementation
   and platform configuration contract to validate.
3. A LADSPA plugin or native PipeWire client: additional binary/dependency/ABI surface
   for an existing feature; not needed to make this workflow functional.

A synthetic-only feasibility probe already confirmed module-pipe-sink delivers
48kHz F32 stereo to an owned FIFO. It removed its module/process/FIFO and verified
both real defaults unchanged. This establishes only the export mechanism.

Delivery update, 2026-12-09: the initial pw-cat choice failed on stock Ubuntu22.04.
The [native Rust replacement](../../research/2026-12-09-native-audio-transport-decision.md)
is now implemented with authenticated ownership and serial/channel/link proofs.
It also replaces microphone capture and publication. Current and older
application audio and [local package/UI acceptance](../../research/2026-12-09-headphones-delivery-acceptance.md)
pass. The initial prototype race and failed transport measurements remain
historical evidence; final CI and published bytes are still delivery gates.

## User flow

Headphones contains two clearly labelled modes: Onboard EQ and Playback EQ. The
separate SoftwareEq page becomes an internal alias to Headphones → Playback EQ.
Presets and draggable fixed-frequency handles sit beside the numeric inputs.
Flat/Bass lift/Voice clarity operate on the same saved ten gains. Frequencies
remain fixed, gains stay within±12dB. Numeric/keyboard editing remains available.

Choose an output, Save, then Start playback EQ. Select Logilux Headphones
as the output in the calling/music app or system settings. Never change real
system defaults or reroute existing application streams implicitly. Saved edits
use an explicit Update EQ action; show the running saved profile/revision versus
unapplied edits. Stop EQ is available from the active page and persistent header.
No capture, new audio formats, recording, surround processing or extra presets.

## Rust processing and owned route

New focused playback module owns an0600 FIFO under the existing0700 private state,
its module-pipe-sink export, one playback child and one worker. Input is48kHz stereo
F32LE, bounded blocks and a≤7-byte partial-frame tail. Invalid/nonfinite PCM rejects
before mutating DSP state. Reuse dsp::Equalizer(48000,2,gains), with normalized
non-Flat output; Flat preserves finite PCM bits/headroom and a short smooth transition when applying a new validated saved config.

AudioSink metadata must supply a current PipeWire object.serial for the selected
output. Pin to that exact object, reject Logilux exported sinks/feedback,
and disable reconnect/fallback behavior. Confirm supported stream properties from
primary PipeWire documentation; do not assume target names prevent fallback.
Disconnected/replaced target ends the route with a retryable error. A same-name
replacement does not silently become the output. No automatic start/reconnect. Ordinary explicitly selected virtual outputs may be
supported; all Logilux playback exports are excluded to prevent feedback.

FIFO and playback I/O are nonblocking with periodic cancellation; after Stop is
dispatched, the playback worker must complete cleanup within1s under scripted
blocked-I/O tests. Overall serialized service RPC/Stop latency is an existing
separate1.0 audit; do not claim a1s end-to-end UI bound from worker-only evidence. Playback child uses
parent-death behavior and owned process-group kill/reap. Startup has an overall5s deadline shared by all factory stages (individual
pactl subprocess deadlines must be clamped to the remaining time), checks target/module/child readiness and reports errors without leaving an export.
A replace/update failure preserves the running route when safe. Keep one stable
virtual sink during successful gain updates so app output selection stays bound.

Orphan recovery unloads only modules whose private FIFO belongs to this state
instance. Graceful Stop, unwind, profile deletion and disconnect clean up the owned child,
FIFO and export; one app instance cannot unload another's route. After uncatchable
SIGKILL, parent-death handling must stop playback immediately; the FIFO/export
may remain silent until the next daemon start, which recovers only that state
instance's orphan. This follows the current microphone recovery contract and
does not add a separate supervisor. Test this exact boundary; do not claim
immediate filesystem/module cleanup after SIGKILL. Preserve active microphone
resources and default source/sink throughout. Registration is virtual truthfully;
KDE's Show virtual devices and ALSA-only backend limitations need setup guidance.

## Protocol/service and scope

Add a playback status in Snapshot and explicit Start/Update/Stop playback requests.
Start/Update carry profileID/deviceID/expected saved revision; stale revisions fail
before creating or changing an audio route. Controller reads saved eq values.
Profile deletion stops its route; ordinary profile selection does not auto-start
or silently replace processing. GUI polling cannot reassert overwritten drafts.

Candidate IPC9/schema5 and0.9.0. Update all private IPC fixtures together only after
0.8.4 downloaded acceptance. Preview's planned IPC8/version0.9.0 must be renumbered
when resumed; its branch/codec stash and ledger remain preserved. Use a named branch
in this checkout, no extra worktree. No pre-1.0 migration machinery.

Hardware Apply revision confirmation and persistent partial results are a separate
focused follow-up. At minimum the Headphones UI must distinguish prior hardware
read proof from an applied setting, keep onboard mismatch visible, and never label
software EQ as hardware-applied. Do not retry physical hardware setters in QA.

## Evidence required

- PCM processor stereo independence, coefficient effect at several frequencies,
  irregular byte boundaries, finite extremes, invalid-block atomicity and updates.
- Scripted lifecycle: failed start, stale profile, missing/replaced output, blocked
  input/output, Stop races, repeated Stop, crash/orphan cleanup and mic isolation.
- Opt-in integration uses only owned synthetic sinks and generated tones. Observe
  the actual processed consumer output; test Flat and several gain changes within
  measured tolerances, stable export identity through Update, silence after Stop,
  and unchanged actual audio defaults. No physical input/output in automated QA.
- Native X11 and Wayland flows drag a real handle at1280 and940, select presets,
  save exact gains, exercise Start/Update/Stop/failure and verify allowed RPC counts.
- Full/headless/fmt/Clippy, package checks, one fresh final branch review and its
  regression-tested fix pass, current docs/screenshots, CI, merge/cleanup/release
  and all nine downloaded artifact checks. No vendor-equivalence claim.

Builder check: only material question was immediate orphan removal after SIGKILL.
Settled above as next-start recovery; graceful/worker cleanup stays bounded.
Cost: a silent virtual sink/FIFO may persist until restart after an uncatchable crash.
