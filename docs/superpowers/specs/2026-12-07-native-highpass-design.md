# Measured Rust microphone high-pass stage

This continues the authorized full Rust application and microphone work. The
user has repeatedly requested continued implementation; the established Rust
pipeline and execution method remain in use without another questionnaire.

## Intent

Add the first microphone component reconstructed against direct native output.
A saved enable switch and 20–400 Hz cutoff feed a first-order Rust high-pass
stage before the existing EQ/gate/compressor. Existing profiles default to the
stage being disabled. Whole-stream bypass remains byte-preserving.

## Approaches

Builder decision: put the filter in the existing VoiceStream. A second audio
node would add routing and lifecycle state without helping this per-sample
operation. The application remains Rust-only and ships no vendor library.

## Filter contract

- Support 44.1/48 kHz, one through eight interleaved channels, first order.
- The observed default is 60 Hz. Source-recovered float32 coefficient order,
  DF2T recurrence and strict double-precision state clamp at each 256-frame
  boundary are retained. Fresh instances start with zero history and a fixed
  enabled/bypassed mix; runtime parameter smoothing is not introduced.
- Validate the complete block before mutating state. Malformed frames and
  nonfinite PCM fail without poisoning history. Enabled processing normalizes
  finite input to [-1,1] before the recurrence; downstream EQ retains output
  bounds. Disabled processing preserves input bits.
- Recorded synthetic native fixtures prove exact default behavior at 48 kHz,
  stereo, 60 Hz, fresh initialization. Other cutoffs/channels are source-based
  implementations with separate mathematical/lifecycle tests, not additional
  captured vendor equivalence claims.

## Profile and service contract

VoiceConfig gains a defaulted HighPassConfig with enabled=false and cutoff_hz=60.
Disabling retains the saved cutoff. Invalid cutoff is rejected even when the
stage is disabled. Save/reopen/import/duplicate preserve the configuration.
IPC advances to version3 so older writers cannot erase the new field; version1
explicit shutdown remains supported for upgrades. Database version2 and profile
schema2 also reject older binaries after restart or portable import; legacy
schema1 remains readable. Omit only the exact disabled60Hz default during
serialization so accepted near-limit legacy profiles do not expand.

## Acceptance

Native fixtures, arbitrary chunk boundaries, channel independence, long tails,
invalid input/state preservation, bypass, legacy JSON and actual private-socket
profile persistence must pass. Synthetic PipeWire integration exercises the
new stage. Native UI is visually inspected, with no physical microphone
recording. This adds one component; full Blue VO!CE and spatial parity remain
open.
