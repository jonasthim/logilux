# Native capture helper acceptance

**Date:** 2026-12-09. **Scope:** Initial development-helper checkpoint. Subsequent
[VoiceJob integration](2026-12-09-native-voice-integration-acceptance.md) replaces
pw-cat capture; the older virtual-source export remains a separate delivery gate.
Statements below describe this initial checkpoint.

## Implemented behavior

`logilux-audio capture SPEC_JSON` creates an unprivileged native input stream.
It selects the source's native name and object serial from a bounded Pulse
inventory, rejects processed inputs and ambiguous identities, and distinguishes
Audio/Source from Audio/Sink monitor ports. Mono and FL/FR stereo layouts are
explicitly supported. Other layouts reject rather than silently selecting or
mixing a different source; broader layout acceptance remains open.

Capture has its own incoming-link proof. It pins the native source, owning
stream/client PID, channel direction, object serials and actual endpoints. Other
recorders may share the selected source: only links into this capture stream are
exclusive. Before READY, observed active links must also belong to the helper's
own factory proxies. A stale setup can retry under a core cleanup barrier; after
READY, source/port/client/link replacement terminates capture without fallback.

The versioned READY prefix precedes all raw audio. Rendering and graph checks run
on the same entered non-real-time loop thread. The capture gate withholds output
before proof, latches invalidation and rejects nonfinite or incomplete frames.
Mono samples retain their exact finite bits, including signed zero, subnormal
values and headroom. Stereo becomes normalized mono with a wide intermediate to
avoid overflow and unnecessary rounding. It does not clip finite samples.

Each forward call writes at most once to a nonblocking parent pipe. Pending
output, including partial words, is bounded to 64 KiB. Exhausted capacity fails
capture rather than accumulating indefinitely. Helper destruction retires its
owned links and subscriptions; parent-death handling remains in force.

SPA chunks use the documented modulo offset and clamped size before any mapped
read. Incorrect stride, partial frames, corrupt flags or a resulting payload
over 64 KiB reject. EMPTY chunks produce neutral audio without reading their
contents. The old header has the same chunk layout but lacks the newer EMPTY
constant; its formerly unused bit is handled without depending on an unavailable
binding constant or reading a newer structure field.

## Source evidence and observed failures

Actual private source inventories and native ports were collected on both
PipeWire 1.6.12 / WirePlumber 0.5.19 and Ubuntu22.04's PipeWire 0.3.48 /
WirePlumber 0.4.8. Both expose `monitor_source`, native node name/serial and
distinct MONO versus FL/FR source ports. Monitor output ports carry port.monitor.
Tests use reduced synthetic forms of these observed fields.

The existing older-stack application combined test already fails with zero
microphone frames because pw-cat rejects --raw. The new helper's first actual
test failed at its unsupported capture command before implementation. Route and
PCM tests failed for missing implementations, then passed. Chunk tests were
initially not linked into the binary and ran zero cases; they were linked and
observed failing for missing span handling before implementation.

The first older-header build rejected SPA_CHUNK_FLAG_EMPTY, which is absent in
0.3.48. The accepted implementation follows the actual shared chunk ABI. Primary
references are the
[0.3.48 buffer header](https://github.com/PipeWire/pipewire/blob/0.3.48/spa/include/spa/buffer/buffer.h),
[1.6.12 buffer header](https://github.com/PipeWire/pipewire/blob/1.6.12/spa/include/spa/buffer/buffer.h)
and the old client's
[capture-buffer handling](https://github.com/PipeWire/pipewire/blob/0.3.48/src/tools/pw-cat.c#L928).

The initial generated pipe-source test received only an initial tone fragment
followed by silence. Its unpaced writer overran the source's ring buffer;
pipewire-pulse logged repeated resynchronization with roughly 170 KiB queued
against a 98,304-byte threshold. A retained capture contains 256 nonzero samples
in 144,640 samples. Inspection of the
[pipe-source wrapper](https://github.com/PipeWire/pipewire/blob/1.6.12/src/modules/module-protocol-pulse/modules/module-pipe-source.c)
and [pipe-tunnel implementation](https://github.com/PipeWire/pipewire/blob/1.6.12/src/modules/module-pipe-tunnel.c)
explains its resynchronization/zero-fill behavior. Pacing the synthetic writer at
its declared 48 kHz clock makes the original spectral assertions pass. This was
a fixture correction; no production PCM threshold, routing proof or sample
validation was relaxed. Failed logs and the synthetic capture are retained.

The four cached upstream blobs match their Git hashes: buffer0.3.48
c4aa8a556051446c8f409ab3749785d66e9a03c3, buffer1.6.12
29ef9f5349771dab09e0aff50662400a1812f6ef, pipe-source
ff44f3c3824c9b0ce477827a9e8f32ef626113b1 and pipe-tunnel
fc7e28af5e3424a9ca09cb006d5bbecd5ebea985. No vendor implementation,
private user state or physical audio is committed.

## Verification

Eight pure route/PCM cases cover pending admission, source sharing, identity and
endpoint changes, finite sample bits, normalized mixing, partial writes, bounded
backpressure and latched rejection. Three binary unit cases cover chunk offset,
size, stride and neutral/corrupt flags. Full Rust tests: 483 passed; headless:
359 passed. Removing the PID comparison makes its regression accept a foreign
PID and fail; removing pending admission causes two forbidden writes and fails
its regression. Both sources were restored byte-for-byte, then all eight checks
passed. Strict all-target/all-feature Clippy and formatting pass. Existing
four packaging and three user-installer checks pass.

Four actual private capture cases pass against the older stack, compiled with
its own headers/libraries:

- The stereo monitor yields 0.04000 mono amplitude for each of the generated
  500 Hz and 2 kHz tones.
- A mono source yields 0.10000 at 500 Hz, with no 2 kHz tone. A stereo source
  yields normalized mono amplitudes of 0.05000 / 0.02000. Independent post-READY
  graph inspection checks the actual helper PID and channel links. Replacing
  each source under the same name terminates capture with exit1 within one
  second, while draining output so backpressure cannot mask source loss.
- With the parent pipe deliberately unread, bounded capture fails with the
  expected backpressure error and leaves no live stream.
- A nonexistent source emits neither READY nor PCM and fails within the outer
  five-second deadline.

The older receipt records unchanged private defaults, zero hardware devices and
owned server/runtime cleanup. A combined modern run passes all12 capture-helper, playback-helper and application
playback cases, including measured EQ updates and microphone continuity through
the unchanged application capture path. Its receipt also records unchanged
defaults and zero hardware devices. This does not close the older application
microphone failure. A subsequent four-case capture run also passes on both
stacks, with an additional recording process present during the mono/stereo
source checks. Source inventories and logs
stay under .analysis/audio-capture-20261209 and
target/headphones-audio-matrix/ubuntu22/{capture-source-inventory,native-capture-sharing-final}.

```sh
cargo test --locked --no-default-features --test capture_route_proof
python3 tests/private_audio.py --out target/native-capture -- cargo test --locked --no-default-features --test native_capture_helper -- --ignored --test-threads=1 --nocapture
```

## Remaining delivery work

Wire VoiceJob Start/Restart to the paired helper, consume the READY prefix before
PCM, and preserve the stable export and rollback to the old capture on rejected
Restart. The long-lived worker must own the child creator thread, with bounded
startup/Stop and confirmed reaping. Library callers need explicit helper
configuration. Adapt test-only producer/consumer clients and fault fixtures to
work on the older baseline without weakening production ownership.

Then pass the actual old/current microphone and combined playback suites,
installed-artifact/AppImage lifetime checks, final whole-branch review and
release gates. Non-48 kHz physical sources, broader channel layouts, acoustic
acceptance and complete vendor DSP equivalence are not established here. No
physical microphone, camera, host service or default was used or changed.
