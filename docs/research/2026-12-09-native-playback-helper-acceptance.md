# Native playback helper acceptance

**Date:** 2026-12-09. **Scope:** Initial development-helper checkpoint; application integration and
installed-artifact acceptance remain open. No physical audio was used.

`logilux-audio playback SPEC_JSON` is a separate, unprivileged Rust process.
It accepts bounded F32LE 48 kHz stereo input and creates its own native PipeWire
links. At this checkpoint the application still launched pw-cat; passing these helper
checks did not close the application compatibility gate.

Subsequent application integration is recorded in
[integration acceptance](2026-12-09-native-playback-integration-acceptance.md).
Statements below describe this initial checkpoint. The current protocol includes
package version and protocol revision in READY.

## Implemented boundaries

The helper pins the selected sink's name and serial, the server-authenticated
child PID, both node/port identities, FL/FR directions and actual link endpoints.
Before acknowledging READY it also verifies that the observed link IDs belong
to its own factory proxies. Pending setup produces silence without reading
application input. Setup may retry after a stale port, destroying only owned
proxies and waiting for a core barrier. After READY, identity changes terminate
the helper instead of reconnecting or choosing a fallback output.

One non-real-time loop serializes graph observation and rendering. Callback data
and hooks have stable allocations, and subscription generations reject late
info for replaced objects. Full property updates replace old properties rather
than retaining a removed PID. Short-lived unrelated clients are not subscribed;
selected subscription failures invalidate setup or terminate a running route.

Frame demand comes from RateMatch or the actual graph clock, with fractional
rate conversion. The old server's 131,072-byte buffer capacity is not its render
demand: the observed quantum was 256 frames. Reads remain bounded to 64 KiB,
retain at most seven incomplete bytes, preserve finite sample bits and reject
nonfinite/truncated input. Complete EOF drains under an 800 ms bound; EOF cannot
reopen admission. Setup has a four-second loop budget after native creation.
The future parent must enforce its existing overall startup/rollback deadline.

Source inspection resolved specific API behavior: simple-stream connection
precedes obtaining its core; `pw_proxy_destroy` already requests core destruction;
global port IDs are supplied without node-local port interpretation; and
WirePlumber owns port configuration. Configuring ports twice caused replacement
after initial readiness in an earlier run. The accepted helper omits that
duplicate configuration and validates identities instead of sleeping.

Primary references are PipeWire 0.3.48's
[stream implementation](https://github.com/PipeWire/pipewire/blob/0.3.48/src/pipewire/stream.c),
[proxy lifecycle](https://github.com/PipeWire/pipewire/blob/0.3.48/src/pipewire/proxy.c),
[link factory](https://github.com/PipeWire/pipewire/blob/0.3.48/src/modules/module-link-factory.c),
[info update semantics](https://github.com/PipeWire/pipewire/blob/0.3.48/src/pipewire/introspect.c),
[clock structures](https://github.com/PipeWire/pipewire/blob/0.3.48/spa/include/spa/node/io.h)
and WirePlumber 0.4.8's
[adapter configuration](https://github.com/PipeWire/wireplumber/blob/0.4.8/modules/module-si-audio-adapter.c).
Cached upstream blobs were checked against their Git object hashes. These are
Linux API references; G HUB decompilation is not evidence for Linux transport.

## Verification

Three opt-in cases pass on PipeWire 1.6.12 / WirePlumber 0.5.19 / libpulse 17.0
and on Ubuntu 22.04's PipeWire 0.3.48 / WirePlumber 0.4.8 / libpulse 15.99.0:

- Raw generated 500 Hz left / 2 kHz right tones arrive on the correct channels
  at 0.080 amplitude, with cross-channel energy below 0.003. Independent graph
  inspection confirms the actual helper PID and links after READY. Twelve
  short-lived clients do not break the route. Same-name target replacement
  terminates it with exit code 1 within one second and removes its stream.
- Complete stereo EOF exits successfully; a seven-byte partial frame exits 1.
  Additional short-lived clients during draining do not reopen processing.
- A nonexistent target never receives READY and fails within the outer five-
  second test deadline without fallback.

Both private-server receipts report unchanged defaults, zero hardware devices
and owned runtime cleanup. The Ubuntu binary was compiled against the baseline's
actual headers/libraries with pinned pipewire-sys/libspa-sys 0.9.2, not copied
from the modern host. Eleven helper unit tests cover clock arithmetic, capacity,
subscription failures, stale events and partial info updates. Argument rejection
is also tested before connecting audio or creating state. The earlier thirteen
[route/PCM checks](2026-12-09-playback-route-proof.md) remain applicable.

A headless run also exposed a playback-directory lock reacquisition failure.
A deterministic copied-descriptor test reproduced it: flock belongs to an open
file description, so an inherited descriptor can outlive the owner's close.
The owning process now explicitly unlocks on directory Drop; a forked copy may
not unlock its parent's lock. The copied old descriptor cannot retain or release
a later owner's lock. This follows the documented
[flock lifetime](https://github.com/mkerrisk/man-pages/blob/man-pages-5.13/man2/flock.2).
The specific concurrent process that retained a descriptor was not traced.

Full tests: 469 passed. Headless tests: 345 passed. Strict all-target/all-feature
Clippy and formatting pass. The existing six private playback and three service
cases also pass with the lock fix, including microphone continuity and cleanup;
these still exercise the application's pw-cat transport. Build dependencies include libpipewire development
headers and libclang. Dependency notices include the new Rust dependencies and
the upstream PipeWire MIT notice.

## Reproduction and limits

```sh
cargo test --locked --no-default-features --bin logilux-audio
python3 tests/private_audio.py --out target/native-helper -- cargo test --locked --no-default-features --test native_playback_helper -- --ignored --test-threads=1 --nocapture
```

The isolated Ubuntu setup is documented in
[audio-stack acceptance](2026-12-09-audio-stack-acceptance.md). Local evidence is
retained at target/native-helper-modern-all-final and
target/headphones-audio-matrix/ubuntu22/native-helper-all-final. Failed probes
remain retained separately; their failures are not counted as passes.

At this checkpoint the helper was not installed by package/portable installers
or launched by PlaybackJob. Parent READY handling, paired-version installation, actual complete
application playback/service checks on both stacks and affected microphone
compatibility are still required. Fractional 44.1/96 kHz arithmetic is unit-tested;
actual non-48 kHz and mono destinations are not accepted here. Target-loss timing
is not end-to-end UI Stop latency. Physical/acoustic acceptance and complete
vendor DSP equivalence remain separate and unproven.
