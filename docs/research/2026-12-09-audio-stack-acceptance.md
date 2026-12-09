# Audio stack integration checks

This is an unfinished delivery gate for the0.9 candidate. Installing a package
and rendering its GUI on a distribution does not establish that its audio
clients, server and session manager support the live processing path. The current
older-stack transport failure remains open; no release or1.0 claim follows from
these checks.

## Native capture integrated; export gate remains

The [current voice integration](2026-12-09-native-voice-integration-acceptance.md)
passes all15 modern application cases. All6 older playback cases now pass,
including combined microphone PCM. A stronger older service test fails on idle
virtual-export processing, and separate cleanup acceptance also fails. The old
module ignores source_properties and lacks device.string; native source export
and exact legacy module recovery remain required. Earlier sections retain the
investigation chronology, not the current gate's cause.

## Earlier native playback checkpoint

The [native playback integration](2026-12-09-native-playback-integration-acceptance.md)
now passes modern playback6/service3/helper3/microphone5 cases. On the older stack,
playback measures correct stereo and5/6 playback cases pass, alongside service3
and helper3. The combined PCM case still fails: unchanged microphone capture
rejects pw-cat --raw and processes zero microphone frames. Earlier sections below
retain the investigation chronology. Complete older-stack audio acceptance and
installed-artifact checks remain open.

## Current host

PipeWire1.6.12, WirePlumber0.5.19 and linked libpulse17.0.0 pass the six private
playback cases, three private service cases and five microphone cases. The native
26-command microphone restart flow passes on private X11 and Weston Wayland,
including failure/retry and Stop during pending Restart; both receipts have
17 requests, errors empty, no physical operations and owned state removed.
Full443 Rust tests,319 headless tests, strict Clippy/fmt, four packaging contracts,
Actionlint and three Python configuration guards pass. Package metadata now
describes playback as well as microphone runtime dependencies. CI/release source
checks include the new pure configuration guards.

An initial run of playback tests alongside the full Rust stress suite reached
the cleanup deadline in the measured-PCM case. Its status was Failed with
Operation timed out, while Stop retained its one-second bound; server logs also
recorded underruns. Five other cases passed. A subsequent serial run passed all
six in18.19s, with Flat/edited/Flat amplitudes0.080/0.152/0.080 and the existing
failure deadlines unchanged. This is not a production fix or proof that a loaded
server can always acknowledge cleanup within that bound. The existing pending
recovery behavior remains necessary. Run timing-sensitive audio acceptance after
compiler/stress checks, and retain failures rather than silently retrying them.

Evidence: target/headphones-integration-{playback-serial,service2,voice2},
target/headphones-integration-mic-{x11,wayland}, and the corresponding full,
headless, packaging and Actionlint logs. The concurrent failed run is retained
under target/headphones-integration-playback2.

## Ubuntu22.04 native probe

An isolated image uses Ubuntu22.04.5, PipeWire0.3.48-1ubuntu3.2,
WirePlumber0.4.8-4 and libpulse0 15.99.1+dfsg1-1ubuntu2.2. The installed pactl
reports linked libpulse15.99.0. Headless native test executables were compiled
inside that baseline with Rust1.98.1, rather than copying newer-host executables.
The container has no audio/camera device mounts and uses no host audio session.

The original helper refused this different WirePlumber layout before spawning
servers. Its legacy configuration is now accepted only in an explicitly isolated
container with no mounted audio/camera devices. It copies inspected configuration
to an owned directory, removes monitor startup calls, preserves policy setup and
requires both loaded Lua guard markers before running the test command. Unknown
profiles, enable calls and syntax are rejected. Three pure tests exercise those
boundaries without starting audio. The private server graph must still contain
no hardware devices, and its defaults must remain unchanged.

Two additional observed helper differences were corrected from source:

- The old pulse server appends its runtime subdirectory to PULSE_RUNTIME_PATH.
  The helper now leaves that variable unset and uses its private XDG runtime plus
  explicit PULSE_SERVER. See [the0.3.48 implementation](https://github.com/PipeWire/pipewire/blob/0.3.48/src/modules/module-protocol-pulse/utils.c).
- The configuration Lua sandbox exposes print but does not expose the runtime
  script Log object. Legacy guard output uses print with line-buffered stdout;
  the old WirePlumber version is queried from its installed package because its
  CLI has no --version. See [the0.4.8 sandbox](https://github.com/PipeWire/wireplumber/blob/0.4.8/lib/wplua/sandbox.lua).

The smoke check starts the actual servers, observes both guard markers, verifies
no hardware graph and unchanged defaults, then runs /bin/true. It does not
establish working playback.

The first actual six-case playback run failed five startup cases because its
sink metadata omits device.string. The exact module arguments still contain the
private FIFO and the sink has matching owner_module and pulse.module.id. The
backend now accepts that observed shape while retaining the complete module
argument fingerprint, explicit module owner link and pinned export index/serial.
Conflicting paths, missing/wrong module links and contradictory metadata reject.
Two Rust regressions reproduce the prior failures and pass after the change.

The [old pipe-sink implementation](https://github.com/PipeWire/pipewire/blob/0.3.48/src/modules/module-protocol-pulse/modules/module-pipe-sink.c)
sets pulse.module.id explicitly; it also lacks the current sink-properties
forwarding and exposes the raw sink name as its description. After the ownership
correction, the measured playback case gets further and fails because this
pw-cat has no --raw option. Its help/source also lacks --properties. The
[old client](https://github.com/PipeWire/pipewire/blob/0.3.48/src/tools/pw-cat.c)
uses libsndfile file I/O, so simply removing unsupported flags does not establish
equivalent raw streaming or routing properties. Compatibility work must preserve
target identity, no fallback, bounded lifecycle and measured PCM; it remains open.

Evidence is under target/headphones-audio-matrix/ubuntu22: stack.txt,
metadata.json, harness-smoke3, playback and playback-after-ownership. Defaults are
unchanged even in the failed runs. Cached source blobs were checked against
their Git hashes:52ddf75fc9ac1e3e751118dfb4e7b0a06b82bed0(pulse utils),
6774d835f1ba8c0a3499eb8db5cbdcfb6126bd88(WP sandbox),
d6aecc5ba87f95c0538f83572217936d2a3e37bc(pipe sink), and
64739db798e55dc667c22c77eacee187ba15311f(pw-cat). Static source and smoke success
are not substitutes for the currently failing native transport case.

## Transport alternatives investigated

The [native transport investigation](2026-12-09-native-audio-transport-decision.md)
records actual pacat ownership metadata, a high-level binding/header build
failure, and a baseline-built low-level Rust prototype. The latter passes older
explicit-link/generated-stereo feasibility, target loss and same-name replacement.
Current-stack testing also exposed a stale numeric-port/channel mapping race;
one passing diagnostic run without a transport correction does not resolve it.
At this exploratory stage no application transport had been replaced. The
subsequent integration above replaces playback; microphone capture remains the
observed failure in the combined older-stack gate.

The subsequent [route-proof/PCM components](2026-12-09-playback-route-proof.md)
reject stale channel identities and withhold reads before readiness. Their
thirteen regressions and recorded-graph replay passed before helper/application
integration. They alone did not close the combined gate below.

## Reproduce the older-stack gate

Install Podman and the native test dependencies described in [CONTRIBUTING](../../CONTRIBUTING.md).
The image build needs network access; the test container does not. Run from the
repository root, using an existing populated Cargo registry cache:

```sh
podman --storage-driver=vfs build -t localhost/logilux-audio-ubuntu22-qa:20261209 -f tests/containers/audio-ubuntu22.Containerfile tests/containers
QA_AUDIO_OUT="$PWD/target/headphones-audio-matrix/ubuntu22"
QA_RUST_SYSROOT="$(rustc --print sysroot)"
QA_CARGO_REGISTRY="${CARGO_HOME:-$HOME/.cargo}/registry"
mkdir -p "$QA_AUDIO_OUT"
podman --storage-driver=vfs run --rm --network=none \
  -e LOGILUX_QA_ISOLATED_CONTAINER=1 \
  -v "$PWD:/source:ro" -v "$QA_RUST_SYSROOT:/rust:ro" \
  -v "$QA_CARGO_REGISTRY:/cargo/registry:ro" -v "$QA_AUDIO_OUT:/qa" \
  -e CARGO_HOME=/cargo -e CARGO_TARGET_DIR=/qa/build -e RUSTC=/rust/bin/rustc \
  -w /source localhost/logilux-audio-ubuntu22-qa:20261209 \
  python3 tests/private_audio.py --out /qa/playback-after-ownership -- \
  /rust/bin/cargo test --locked --offline --no-default-features --test playback_route \
  processed_stereo_updates_keep_export_and_microphone_then_stop_to_silence \
  -- --ignored --test-threads=1 --nocapture
```

The final command remains the known failing combined compatibility gate; it now
passes playback measurements and fails microphone frames. Do not
add device mounts, use the host runtime, weaken ownership assertions or mark
audio compatibility complete based only on package installation.
