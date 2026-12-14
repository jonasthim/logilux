# Virtual microphone continuity across PipeWire quanta

The 0.14.1 release workflow's first run stopped in a generated-audio
case on Ubuntu 22.04 and PipeWire 0.3.48. The recorder measured a 750 Hz
tone at 0.11488 against the expected 0.12 and lower bound 0.115.
[Hosted run](https://github.com/jonasthim/logilux/actions/runs/48733620178/attempts/1)

Eighteen private repeats used the optimized helper extracted from the
0.14.1 package preview. It produced 54 captures across 1,024-, 2,048-,
and 4,096-frame graph quanta. All passed the original amplitude check.
Fourteen contained at least one quiet span of 32 frames or longer
starting after the first 12,000 frames. One 4,096-frame case captured a
256-frame gap inside the steady measurement window. The same signal
otherwise had the expected amplitude.

An instrumented build reproduced 0.11488 at 1,024 frames. Its queue
trace showed callbacks receiving fewer samples than requested after
the recorder was attached. The test feeder writes finite samples in
256-frame blocks, paced against the monotonic clock. Letting the queue
drain to zero made short scheduling delays audible as inserted silence.

The candidate retains up to 512 extra samples during active capture
priming. It preserves those samples across one short write. A larger
underrun emits a silent block while preserving queued samples and
rebuilding the reserve. Startup and recovery wait for the requested
buffer and available reserve within the existing limit. This can add
about 10.7 ms of buffered input at 48 kHz, and callback timing also
affects startup. Idle or paused operation keeps the existing 20 ms
freshness window. End-of-input drains the final complete samples,
including when they arrive before priming.

The deterministic reserve test failed on the original gate and passed
with the fix. An independent end-of-input case proves a short final
chunk drains. Eighteen private repeats with the fixed helper produced
54 captures. None had a quiet span of 32 frames or longer starting after
the first 12,000 frames. The smallest measured steady level was
0.119999996 on that test host. The generated-audio fixture now checks
the longest quiet span as well as mean amplitude. The measurements use
a private audio graph and generated signals. Physical recordings and
scheduler delays beyond the reserve remain separate validation items.

The combined microphone and playback candidate then passed the 34-case
private audio suite on Ubuntu 22.04 (PipeWire 0.3.48), Ubuntu 26.04 (1.6.2)
and Arch (1.6.12). All three stacks used the same six test executables and
the same candidate app/helper pair. The private sessions kept both defaults
unchanged and exposed zero physical devices. This matrix used locally built
binaries, with hosted package and public download checks still pending.

## Variable requests during recording

A later package run measured a quiet span of 257 frames in its steady source
capture. Five private repeats of the unchanged helper passed, so the cause
of that run's gap remains unverified.
[Hosted package log](https://github.com/jonasthim/logilux/actions/runs/48925269909).

A deterministic source test found another way to produce a gap. It queued
768 samples, rendered 256, then changed the next request to 257. The old
gate switched back to priming and returned silence despite having 512
samples left. The updated gate retains its primed state during live size
changes and still re-primes on a real underrun or an idle-to-live transition.
The regression verifies exact sample order through requests of 256, 257 and
255 frames.

All three native-source tests passed on a private PipeWire 1.6.12 server,
including attach/detach, end-of-input and large and changing buffer sizes.
A separate attach/detach run passed with the private graph forced to 44.1 kHz.
The existing amplitude and quiet-span assertions passed. The sessions kept
their defaults and exposed zero physical devices.
