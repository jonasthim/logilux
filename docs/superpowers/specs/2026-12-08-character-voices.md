# Character voices in the existing microphone chain

The user explicitly requested character voices during the autonomous 1.0 quality
loop. Add this requested microphone capability, without unrelated product features.
Keep the current Rust desktop, profile Save and explicit Start/Stop/Restart flow.

## Product behavior

Microphone offers Off, Giant, Chipmunk, Robot and Radio. Off is the default and
adds no processing, buffering or serialized setting. Giant shifts pitch down
7 semitones; Chipmunk shifts up 7 semitones without changing stream duration.
Robot applies intelligible metallic ring modulation at 70 Hz. Radio narrows the
voice band and adds gentle saturation. These are original Logilux character
presets, not vendor or person-identity equivalence claims. No cloud dependency.

Selecting a preset changes only the draft. Save persists it; a running microphone
requires the existing explicit restart to hear new settings. Global processing
bypass also bypasses character effects. Stop remains accessible. The app does not
record a physical microphone or change default routes for verification.

## DSP contract

Mono 48 kHz float PCM, same input/output sample counts, deterministic across
arbitrary chunk boundaries. Reject non-finite input before mutating state. Off
is bit-preserving. Enabled effects produce finite output bounded to[-1,1].
Pitch uses pinned MIT pitch_shift 2.1.0 (pure Rust phase vocoder), with 128-sample
blocks and an adapter for arbitrary reads. Allocate its state at construction,
not per sample. Measure and document actual added latency, frequency shift, tail
and CPU behavior; do not infer quality from control labels. Character processing
follows existing cleanup, with bounded output. Preserve existing captured HP/
limiter fixture equality when character effects are Off.

The throwaway candidate trial processed 2s of 220 Hz PCM in 17–18 ms on this host;
-7/+7 output crossings146/329 Hz agree with the intended ratios. This is a feasibility
measurement, not speech-quality or hardware acceptance. Test the shipped adapter
and full virtual route independently. Research: https://docs.rs/pitch_shift/2.1.0/

## Persistence and boundaries

Add a typed default-Off character setting to VoiceConfig. Advance schema/database
and IPC only as needed to prevent older binaries silently losing the setting;
reuse existing generic version guards, without compatibility migration machinery.
Actual Save/reopen/export/import and socket round trips must retain the setting.
Invalid values reject without overwriting existing state. Existing unmodified
profiles keep their compact default representation and near-limit round trips.

Clear the two recorded save-boundary review minors in this iteration: ambiguous
duplicate profile IDs cannot confirm a save; unexpected successful response types
must release a waiting save as failure and preserve edits. These are existing-path
quality fixes, not additional product features.

## Delivery

Follow the established inline branch/test/review workflow. The save-integrity
branch is frozen at 67a2ac6 awaiting final CI; this branch starts there, and its
PR targets main after that earlier merge. Update docs, synthetic screenshots,
license notices, parity and authored0.8.0 prerelease notes together. Test private
PipeWire synthetic sources and virtual output, native UI at 1280x800/940x640,
full/headless/optimized tests and clean packages before authorized publication.
1.0 remains gated by docs/1.0-readiness.md; this increment alone is not1.0.
