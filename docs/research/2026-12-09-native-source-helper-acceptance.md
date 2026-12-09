# Native virtual microphone helper checkpoint

**Date:** 2026-12-09. **Scope:** Standalone paired Rust helper, private generated
audio only. VoiceJob still uses its legacy FIFO export at this checkpoint.
This does not close the application or release delivery gate.

Later [application integration](2026-12-09-native-voice-source-integration-acceptance.md)
connects this helper to VoiceJob and verifies legacy recovery. The standalone
checkpoint and its remaining-work section below describe the earlier stage.

## Owned source and bounded input

The helper now supports an internal source role alongside playback and capture.
It publishes a mono F32LE/48 kHz Audio/Source named Logilux Microphone, with a
generated private node name, zero session priority, no autoconnection and no
lingering object. Before acknowledging readiness or admitting producer PCM, it
verifies its native client security PID and unique node/client/MONO-port serials.
Changed or ambiguous identities fail closed. Recorder links belong to their
clients; the helper neither adopts nor destroys them.

Input admission runs on the same entered native loop as graph verification.
Each iteration makes at most one nonblocking read of 64 KiB, validates every
complete sample and retains at most three partial bytes. A bounded queue keeps
only the latest 20 ms of complete mono PCM. Consumer callbacks copy from that
queue without reading the producer or blocking; underruns produce silence.
Paused or absent recorders cannot block microphone processing or accumulate a
historical recording. Signed zero, finite headroom and subnormal words remain
bit-exact. Nonfinite samples, truncated EOF and invalidation latch closed.

The frame scheduler now takes the actual four- or eight-byte frame size while
retaining its 64 KiB processing bound and existing clock/rate-match semantics.
Capture and playback retain their previous route and readiness contracts.

## Evidence that changed the implementation

The first runtime test failed because source mode did not exist. Current
PipeWire then passed with always-process, but the older server exposed a valid
owned node/port without a clock: its node remained suspended with no recorder.
Draining only while the stream reported PAUSED fixed initial idle operation but
failed after detach at 160,768 accepted frames. The older stream could retain
STREAMING state without further callbacks. Independent input admission and the
bounded current-audio queue fix both observed conditions.

This follows actual behavior rather than assuming that a property or stream
state guarantees scheduling. The inspected older
[node implementation](https://github.com/PipeWire/pipewire/blob/0.3.48/src/pipewire/impl-node.c)
and [graph scheduling](https://github.com/PipeWire/pipewire/blob/0.3.48/src/pipewire/context.c)
are cached and Git-blob verified as
1b5b245cd07b0512ab035f4e49ba7e4e617c61d8 and
11c3f3fd2b4a5044704d9ceb00df7622d13f8c1e. No server, session-manager or system
configuration was changed to obtain a pass.

## Verification

Both PipeWire 1.6.12/WirePlumber 0.5.19/libpulse 17.0.0 and actual Ubuntu22.04
PipeWire 0.3.48/WirePlumber 0.4.8/libpulse 15.99.0 pass the two source cases:

- Accept more than two seconds of generated input with no recorder; attach and
  record, detach for another two seconds, then attach and record again. The same
  source node ID and serial persist. Both recordings measure the expected
  750 Hz amplitude of 0.12000 within the original 0.005 tolerance.
- Complete idle EOF exits successfully; partial-word EOF and NaN fail. All are
  bounded, and source disappearance is checked. Killing the source helper also
  removes its advertised node within the existing one-second assertion.

Six pure source cases cover native ownership and all pinned serials, recorder
attachment, exact sample words and partial reads, permanent invalidation,
buffer/name limits and the latest-20-ms queue. The scheduler has a new mono
capacity case. Deliberately disabling PID validation, finite-sample validation
or the 20-ms queue bound fails the corresponding test; exact source bytes were
restored and the six cases pass again.

Full Rust tests pass at 494; headless tests at 370. Strict all-target/all-feature
Clippy and formatting pass. Initial source receipts are at
target/native-source-ring-modern and
target/headphones-audio-matrix/ubuntu22/native-source-ring. They record unchanged
defaults and zero hardware devices; owned servers and temporary state are
removed. This is synthetic transport acceptance, not acoustic or physical
hardware acceptance.

A final joint helper run also passes all nine cases on each stack: capture4,
playback3 and source2. Capture mono/stereo/monitor delivery, replacement and
backpressure remain correct; playback still measures 0.08000 in each intended
channel with zero cross-channel signal and retains its EOF/target-loss bounds.
Receipts: target/native-source-modern-regressions and
target/headphones-audio-matrix/ubuntu22/native-source-all-helper-regressions.

## Remaining integration

VoiceJob must feed processed PCM to this owned source, keep one source identity
through raw-capture replacement, reap both helpers and remove the source on
Stop or daemon death. The existing older application frame-progress and recovery
failures in [voice integration](2026-12-09-native-voice-integration-acceptance.md)
remain open until those application tests pass. Exact legacy module-argument
recovery must preserve uncertain markers and unrelated exports. Installed
artifacts, native UI acceptance, the planned whole-branch review and complete
vendor DSP equivalence also remain separate gates. The 1.0 scope is unchanged.
