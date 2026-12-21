# Contributing to Logilux

Device reports, reproducible bugs, original Rust patches and test fixtures all help. For a device report, start with the feature you need and the exact model and connection you use. The [feature ledger](docs/parity.md) records which operations have been tested.

## Command-line service checks

Run `cargo test --locked --test cli --test service_upgrade` to verify
command help, argument validation and service handoff. The upgrade fixture
provides a private socket and records the requests. Help and rejected
command forms must complete without sending any request to that socket.

## Run a development build

Use Rust 1.95 or newer on Linux. On Ubuntu 24.04, these commands install the system build dependencies and compile the app.

```sh
sudo apt-get update
sudo apt-get install build-essential cmake nasm pkg-config libudev-dev libpipewire-0.3-dev libclang-dev libgl-dev libwayland-dev \
  libxkbcommon-dev libxkbcommon-x11-0 libx11-xcb1 libxcb-render0-dev \
  libxcb-shape0-dev libxcb-xfixes0-dev
cargo build --locked --all-features
```

CMake and NASM build the pinned vendored libjpeg-turbo decoder with SIMD. Default
builds link it statically; official CI sets `TURBOJPEG_SOURCE=vendor` and
`TURBOJPEG_STATIC=1` explicitly. Installed packages require no additional JPEG
runtime library. Camera decoding remains inside the isolated capture helper.

In a desktop session, use a temporary private directory to keep development profiles and the service socket separate from your installed copy. Run both commands as your normal user. The second command stops the background service after you close the window.

```sh
dev_state=$(mktemp -d)
./target/debug/logilux gui --state-dir "$dev_state"
./target/debug/logilux stop --state-dir "$dev_state"
```

The build produces `logilux` and the matching `logilux-audio` in the same output
directory. Keep them together when installing or moving the build. Library
embedders can pass an explicit helper path to `PlaybackJob::start_with_helper`, `VoiceJob::start_with_helper`
and `Service::bind_with_audio_helper`; the desktop resolves its actual executable's
sibling, without searching PATH. Camera capture uses the internal helper in the
app binary. Embedders use `Service::bind_with_helpers` to supply both the audio
helper and matching Logilux app paths. `Service::bind_with_camera_backend` accepts
an alternate Rust inventory/factory pair; inventory must be fresh on each Start,
and the factory transfers an exclusively owned child with control/frame channels.
Generated tests use this interface without adding production fixture flags.
`Service::bind_with_camera_control_backend` supplies a fresh inventory and owned
factory for both bounded control reads and writes.

Opening the GUI starts the service. Capturing microphone audio requires choosing an input and pressing **Start microphone**. Camera video requires **Start preview** on Image; merely reading controls does not capture video. Saving a profile and applying its settings to hardware are separate actions.

Live camera image edits require a selected profile and take effect before Save.
Save keeps matching previewed settings; Discard restores tracked values. Both
control reads and writes run through an owned bounded internal helper. Use
the app and service from the same build when testing camera controls.

## Test a change

The unreleased AppImage ownership work has a private runtime builder. For local
rootless Podman (or omit the variable to use Docker):

```sh
CONTAINER_ENGINE=podman scripts/build-appimage-runtime.sh target/runtime-dev
```

It verifies pinned original source, builds in a disposable container and writes
`runtime` plus `runtime-build.json`; it installs no host dependencies. The release
fetch path invokes this builder and records the verified custom runtime.
Actual-image and small launcher
fixture checks live in [the runtime acceptance harness](tests/appimage_runtime.py)
and [fixture builder](tests/build_appimage_runtime_fixture.py). Run acceptance as
an ordinary user. See [verified cases and remaining gates](docs/research/2026-12-10-appimage-extraction-acceptance.md).

Run the tests for the path you changed. CI uses the following commands.
High-pass and default limiter fixtures require captured bit equality.
The [gate/compressor fixtures](tests/fixtures/gating/README.md) document
their bounded Warm difference. The [microphone EQ fixtures](tests/fixtures/voice-eq/README.md)
document impulse tolerances and how the combined test aligns the native
wrapper and Rust adapter. All of these tests use generated PCM.

```sh
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
cargo test --locked --workspace --all-features
cargo test --release --locked --test highpass --test native_limiter --test native_gating --test bluevoice
```

Run `cargo test --locked --test service` for the private socket integration
tests. The large-reply test injects one interrupted read and uses `read_exact`
to resume receiving the reply. It keeps the first byte for response
validation and checks that another client can read its reply while the large
response is pending. The deep-directory test starts the real CLI and
service from a scratch state directory with a socket path longer than Linux's
108-byte address field. It checks socket mode `0600`, verifies the same profile
after Stop and restart, and cleans up the restarted service. Startup also
checks existing listeners without waiting on their connection queues.

The desktop CI jobs share one executable artifact from the Rust build. Each
job retries a failed download once after clearing the partial files.
Verification checks the commit and both executable checksums before running
the fixtures. A second download failure or a verification failure fails the
job.

The private Wayland clipboard check holds an automatic generated-camera read
and clicks **Import profile** while that read is still pending. It identifies
the button by its visible label and accent, then verifies that the import
reaches the service exactly once after the read finishes.

Camera packet and generated-image decoder checks run without opening hardware:

```sh
cargo test --locked --no-default-features --test camera_frame --test camera_decode --test camera_capture --test camera_helper --test camera_preview --test camera_preview_client
cargo test --locked --no-default-features --lib camera::
cargo test --locked --no-default-features --lib service::tests::preview_rpc
```

These are component/lifecycle checks, owned generated-child tests and a C ABI
comparison against installed userspace Linux headers. The helper suite runs
normally; its ignored `helper_child` entry is invoked only by its parent tests
with private descriptors. Do not run that entry directly. Resource limits apply
only inside those children, never the test runner. Physical capture and
desktop preview acceptance remain separate. The session suite also owns its
ignored producer entry and exercises actual abstract sockets/child reaping;
the service test uses a private socket and an owned sleeping child while a
separate ordinary backend request is demonstrably blocked. See the [capture core evidence](docs/research/2026-12-09-camera-capture-core-acceptance.md),
[helper acceptance](docs/research/2026-12-09-camera-helper-acceptance.md) and
[service acceptance](docs/research/2026-12-09-camera-preview-service-acceptance.md).

After building the release GUI, exercise preview with generated moving RGB on
private displays (requires the native QA dependencies listed below, including
Openbox and Weston). These commands open no physical camera and change no user
audio routing or profiles:

```sh
cargo build --release --locked --all-features
python3 tests/webcam_preview_acceptance.py --backend x11
python3 tests/webcam_preview_acceptance.py --backend wayland
```

Both backends cover core preview, compact controls, recovery, reconnect, late
replies, preview without a profile or readable controls, and window visibility.
Wayland also verifies capture release when its private compositor stops issuing
redraws. `--cases core recovery` selects cases during development. Results, logs
and synthetic images stay under `target/webcam-preview-ui-*`.
Use `--out-root target/packaged-preview` to keep packaged-binary evidence separate.
The camera owner-death fixture explicitly survives an unrelated HUP/CONT before
testing the production pre-exec guard; exact SIGKILL and reaping remain required.
See [the signal control and negative guard test](docs/research/2026-12-10-camera-owner-signal-acceptance.md).

Each case/backend owns its command file and records the full consumed command
count. Native sessions set a private0700 TMPDIR, including for AppImage fallback
extraction; inherited shared extraction caches must not overlap independent QA.
The unread-controls case waits for the bounded failed automatic retries before
expecting a manual header Retry, keeping those two paths distinct.
The late-cancel case captures its Starting state, reuses the observed header
button promptly, and proves Off before navigation; OCR of the saved image happens
after cancellation so it cannot consume the real startup deadline.
Core compares actual rendered generated-color regions and changing pixels at
1280×800 and 940×640. Exact session/open/cleanup/Stop counts and zero unrelated
writes are asserted. Compact-controls explicitly saves a synthetic Zoom edit,
checking a full slider drag, moving pixels and visible Stop at minimum size.
Visibility uses a private desktop shell and actual close
and minimize input. The Python fixture is separate from the Rust service/helper
lifecycle tests; neither substitutes for physical camera acceptance. See the
[UI acceptance](docs/research/2026-12-10-camera-preview-ui-acceptance.md).

The reversible-control tests also need no camera:

```sh
cargo test --locked --no-default-features --test camera_control --test camera_control_helper --test camera_control_service
cargo test --locked --lib camera::control::tests
cargo test --locked --test camera_control_service --test camera_control_helper
cargo test --locked --all-features --lib desktop::camera_live
python3 tests/camera_live_acceptance.py --backend x11
python3 tests/camera_live_acceptance.py --backend wayland
```

Each desktop backend runs 12 generated-video flows, including mode-only Discard
and a reconnect with a missed notification. Control reads and writes share the
same retained-executable, absolute-deadline and cleanup ownership tests. Never run
the owned ignored child entry points directly. Keep a separate all-feature app/
helper pair for GUI QA when headless builds share the Cargo target directory.
[Evidence and limits](docs/research/2026-12-10-camera-live-controls-acceptance.md).

Native transport route/PCM components can be checked without an audio server:

```sh
cargo test --locked --no-default-features --test playback_links --test playback_pcm_gate --test capture_route_proof
```

The [capture helper](docs/research/2026-12-09-native-capture-helper-acceptance.md)
checks incoming ownership and bounded mono PCM. Development 0.14.0 also covers
AUX0/AUX0-AUX1 capture and AUX0-AUX1 playback using generated private endpoints;
physical labels stay explicit through inventory, SPA formats and graph proofs.
See the [routing evidence and remaining gates](docs/research/2026-12-10-headset-audio-routing-acceptance.md). The
[native source helper](docs/research/2026-12-09-native-source-helper-acceptance.md)
adds independent producer admission and a bounded current-audio queue. VoiceJob
now uses both helpers; [application acceptance](docs/research/2026-12-09-native-voice-source-integration-acceptance.md)
covers both audio stacks, stable Restart, helper failures and exact legacy
recovery. Pure components can also be checked with:

```sh
cargo test --locked --no-default-features --lib source::tests
cargo test --locked --no-default-features --lib voice::
```

The recorded-graph replay is opt-in and needs a supplied private generated-tone
capture; see the [component acceptance](docs/research/2026-12-09-playback-route-proof.md).
These guards are integrated into the native helper used by application playback. See [helper acceptance](docs/research/2026-12-09-native-playback-helper-acceptance.md).

For routing changes, install `pipewire`, `pw-loopback`, `pipewire-pulse`, `wireplumber`, `pactl`,
`pacat`, `parec` and `dbus-daemon`. Run opt-in tests against owned servers with hardware
monitors disabled, rather than your desktop's audio session:

```sh
python3 tests/private_audio.py --out target/private-native-capture -- cargo test --locked --no-default-features --test native_capture_helper -- --ignored --test-threads=1 --nocapture
python3 tests/private_audio.py --out target/private-native-source -- cargo test --locked --no-default-features --test native_source_helper -- --ignored --test-threads=1 --nocapture
python3 tests/private_audio.py --out target/private-native-helper -- cargo test --locked --no-default-features --test native_playback_helper -- --ignored --test-threads=1 --nocapture
python3 tests/private_audio.py --out target/private-voice -- cargo test --locked --test voice_route -- --ignored --test-threads=1 --skip service_applies_saved_microphone_profiles_on_the_original_input
python3 tests/private_audio.py --out target/private-playback-server -- cargo test --locked --no-default-features --lib playback::server::tests::private_pipe_sink -- --ignored --test-threads=1
python3 tests/private_audio.py --out target/private-playback-factory -- cargo test --locked --no-default-features --lib playback::route::tests::private_factory -- --ignored --test-threads=1
python3 tests/private_audio.py --out target/private-playback -- \
  cargo test --locked --no-default-features --test playback_route -- \
  --ignored --test-threads=1 --nocapture \
  --skip direct_eq_stops_on_output_replacement_and_allows_explicit_retry
python3 tests/private_audio.py --out target/private-playback-service -- \
  cargo test --release --locked --no-default-features --test playback_service -- \
  --ignored --test-threads=1 --skip direct_eq_stop_verifies_a_graph_left_by_a_crashed_helper \
  --skip direct_stereo_eq_recovers_the_last_applied_curve_after_policy_restart \
  --skip service_runs_stereo_eq_on_the_selected_pipewire_sink_without_a_virtual_output \
  --skip saved_surround_formats_use_existing_multichannel_streams_and_update_live \
  --skip automatic_surround_exports_when_only_previous_policy_is_loaded \
  --skip embedded_audio_service_entry
```

The playback service suite measures continuous surround audio at a forced
server quantum. The optimized Rust build keeps up with the PCM stream.

The surround service fixtures verify saved per-speaker levels and measured
room balances at initial playback and after live updates on both the
physical-output graph and the multichannel export. Use the optimized matching LADSPA module for the direct
test, and keep both runs inside the private audio harness.

```sh
cargo build --release --locked --package logilux-pipewire-dsp
LADSPA_PATH="$(realpath target/release)" python3 tests/private_audio.py \
  --out target/private-surround-levels --wireplumber-eq-leases -- \
  cargo test --release --locked --no-default-features --test playback_service \
  saved_surround_formats_use_existing_multichannel_streams_and_update_live -- --ignored --exact
```

Verify the earlier surround policy cannot authorize the new renderer in a
private session. The fixture models the preceding policy's marker and plugin
labels and exercises automatic fallback with both multichannel layouts.

```sh
LADSPA_PATH="$(realpath target/release)" python3 tests/private_audio.py \
  --out target/private-previous-surround --wireplumber-eq-leases --legacy-surround-policy -- \
  cargo test --release --locked --no-default-features --test playback_service \
  automatic_surround_exports_when_only_previous_policy_is_loaded -- --ignored --exact
```


The desktop fixture `tests/playback_surround_levels_ui.jsonl` covers the
5.1 and 7.1 speaker editor, Save, Update, and a stopped-format change on
both native backends.

Exercise direct microphone startup and restart at different source and graph
rates with the matching LADSPA module in a second private audio session.
The service test includes generated mono and stereo inputs at 16, 22.05,
24, 88.2, 176.4 and 192 kHz. The Arch package workflow runs the character
voices on the original ALSA PipeWire input with 88.2, 176.4 and 192 kHz
graphs in addition to the earlier rates.
The separate fixtures check which fallback reason survives Stop when the
policy is missing or the graph runs at an unsupported rate such as 12 kHz.
Use your build output directory for `audio_build` if it differs from `target/debug`.

```sh
cargo build --locked --package logilux-pipewire-dsp
audio_build=$(realpath target/debug)
LADSPA_PATH="$audio_build" python3 tests/private_audio.py \
  --out target/private-voice-direct --wireplumber-eq-leases -- \
  cargo test --locked --test voice_route \
  service_applies_saved_microphone_profiles_on_the_original_input -- --ignored --exact
```

[Direct microphone source and graph rate checks](docs/research/2026-12-15-microphone-source-rates.md).

The Arch package checks also restart an owned WirePlumber process during
an active recording and verify that the last applied effects return. To run
the same scenario with a built application and helper, enable
`--expect-wireplumber-restart` on the private audio runner.

```sh
cargo build --locked --bins
LADSPA_PATH="$audio_build" python3 tests/private_audio.py \
  --out target/private-microphone-graph --wireplumber-eq-leases \
  --expect-wireplumber-restart -- python3 tests/microphone_graph_recovery.py "$audio_build/logilux"
```

The Ubuntu 26.04 package check asserts that Stop clears the microphone status
and meter before switching the generated graph from 96 to 48 kHz. If the check
fails, its log includes the private PipeWire and WirePlumber output alongside
the test traceback. The Arch in-place audio gate also disables the first
retirement listener and verifies that the helper reads the stored receipt.
The same test checks that absent and mismatched receipts time out.

The direct microphone desktop fixture checks that the meter follows live
status and that the faster requests stop outside the page and after Stop. A
meter request advances the fixture's generated sample, and subsequent full
refreshes see the same value. A desktop unit test checks that the meter reply
updates the live display data without completing an unrelated request.

```sh
QA_MODE=in_place_microphone LOGILUX_UI_OUT="$PWD/target/in-place-microphone-x11" \
  python3 tests/native_ui.py < tests/in_place_microphone_ui.jsonl
QA_MODE=in_place_microphone LOGILUX_UI_BACKEND=wayland LOGILUX_UI_OUT="$PWD/target/in-place-microphone-wayland" \
  python3 tests/native_ui.py < tests/in_place_microphone_ui.jsonl
```

Use the same module and policy for direct Playback EQ. These two fixtures
check output replacement and cleanup after interruption of the EQ helper.

```sh
LADSPA_PATH="$audio_build" python3 tests/private_audio.py \
  --out target/private-playback-direct --wireplumber-eq-leases -- \
  cargo test --locked --test playback_route \
  direct_eq_stops_on_output_replacement_and_allows_explicit_retry -- --ignored --exact
LADSPA_PATH="$audio_build" python3 tests/private_audio.py \
  --out target/private-playback-detach --wireplumber-eq-leases -- \
  cargo test --locked --test playback_service \
  direct_eq_stop_verifies_a_graph_left_by_a_crashed_helper -- --ignored --exact
```

The native-source suite also changes only its owned server's quantum to1024,
2048 and4096 frames and verifies recorded amplitude. Package CI runs all six
integration targets in the guarded Ubuntu 22.04 container, after compilation and
without device mounts/network, so these opt-in cases remain enforced.

The helper creates a private runtime, session bus and PipeWire/Pulse/WirePlumber
processes, checks the initial graph for hardware, and passes its environment only
to the test child. It fails on unknown WirePlumber hardware-profile configuration
or changed private audio defaults. Logs and a versioned receipt stay under the
chosen output directory; owned servers and temporary state are removed on exit.
The private configuration, session-result and profiler-group tests run in CI
with `python3 -m unittest discover -s tests -p test_private_audio.py`. Unknown
hardware profiles/legacy enable calls are rejected. The clock parser rejects
unrelated graph groups, unfinished cycles and invalid or missing timing data. The helper leaves PULSE_RUNTIME_PATH
unset so older pulse servers do not append a second runtime subdirectory.

To exercise late policy loading, build the matching desktop app, audio
helper and LADSPA module. Start a private session without the bundled audio
component. The fixture loads one copy after recording starts, then checks
that duplicate policy markers are rejected.

```sh
cargo build --locked --all-features -p logilux -p logilux-pipewire-dsp
audio_build=$(realpath target/debug)
LADSPA_PATH="$audio_build" python3 tests/private_audio.py \
  --out target/private-policy-activation -- \
  python3 tests/microphone_policy_late_activation.py "$audio_build/logilux-audio"
```

[Policy ownership verification](docs/research/2026-12-15-wireplumber-policy-ownership.md).

For Ubuntu 22.04, use the
[isolated audio image](tests/containers/audio-ubuntu22.Containerfile). Legacy Lua
setup requires `LOGILUX_QA_ISOLATED_CONTAINER=1`, a container marker and no mounted
audio/camera devices. Run containers with network disabled and no device mounts.
Loaded Lua guard markers must be observed before the test command runs. Version
metadata falls back to the installed package when old WirePlumber lacks --version.
The [stack acceptance](docs/research/2026-12-09-audio-stack-acceptance.md) includes
reproduction commands and the historical transport failure. The later
[native source integration](docs/research/2026-12-09-native-voice-source-integration-acceptance.md)
and [local delivery checks](docs/research/2026-12-09-headphones-delivery-acceptance.md)
resolve that gate. Final CI/published-asset acceptance remains separate. Run timing-sensitive
native audio suites after compiler/stress checks, rather than concurrently with them.
The server/factory checks verify export ownership and actual child linking.
The six playback integration cases measure generated stereo output and updates,
check microphone continuity/no fallback, and exercise blocked-server, startup and
process-crash cleanup. Fault signals target only the verified private server or
owned helper; tool overrides apply only to the helper's environment. They never
capture or play physical audio. The service cases exercise the real socket,
database, saved revisions, microphone isolation and daemon restart recovery.
Headphones controls have separate [native UI acceptance](docs/research/2026-12-09-headphones-ui-acceptance.md).
See the [backend acceptance](docs/research/2026-12-08-headphone-eq-acceptance.md)
and [service acceptance](docs/research/2026-12-09-playback-service-acceptance.md) for actual audio boundaries.

### Test a service upgrade

To run the upgrade check against a previous public build, set
`candidate_version` to the version under test and `audio_build` to the build
output directory containing the app, helper and LADSPA module.

```sh
python3 scripts/stage-release-baseline.py jonasthim/logilux "$candidate_version" target/release-upgrade-baseline
LADSPA_PATH="$audio_build" python3 tests/private_audio.py \
  --out target/private-release-upgrade --wireplumber-eq-leases -- \
  python3 tests/microphone_release_handoff.py target/release-upgrade-baseline/logilux \
  "$audio_build/logilux" --check-idle-upgrade
```

The fixture checks the default profile values against the earlier build.
During idle replacement it launches eight clients together and checks that
they read the same saved profile from the same successor process. Use
`--expected-profile-schema NEW` to allow a specific schema number change.
The fixture replaces the older app and audio helper at the same private
installation path while the recorder runs. It verifies the old daemon's
deleted executable, continued processing until explicit Stop, and takeover by
the new executable while keeping the recorder, routes and other saved values.
See the [package upgrade verification](docs/research/2026-12-15-release-upgrade-ci.md).

## Keep documentation current

Every behavior, UI, requirement and packaging change must update its docs in the
same PR. Follow [AGENTS.md](AGENTS.md): update the README workflow, feature ledger,
desktop design and screenshots as applicable. Include verification and remaining
limits. Document new releases in a new versioned note; published notes remain a
record of that release. A docs-only follow-up is not the normal completion path.

Release packaging, reviewed release requests and manual workflow publication are described in the [release guide](docs/releases/README.md).
The release workflow reports each distro and the AppImage administrator test
as separate jobs. The guide shows how to rerun one package target locally.
Rust CI pins Node.js 24 versions of the cache and artifact actions. The build
job installs the compiler, CMake, NASM and development headers. The desktop,
device, audio, settings, hardware and camera jobs install the runtime
libraries and fixture tools, then verify the source revision and both executable checksums
after downloading the build artifact. Hosted APT setup has a 15-minute step
limit, 30-second HTTP/HTTPS acquisition timeouts and bounded retries. Failed
downloads refresh the signed Ubuntu indexes before retrying. Package
installation itself runs once after successful acquisition. Audio and profile
editing, device settings and application profiles, and the hardware groups
run in parallel. The hardware matrix isolates racing,
headset and receiver fixtures on X11 and Wayland. The `linux` check requires
every job and matrix combination to pass.
The [native fixture harness](tests/native_ui.py) uses synthetic devices and private
IPC for screenshots, without accessing physical devices or personal profiles.
If a device disappears while an automatic read is queued, the fixture returns
the same disconnection error as the service. Preview recovery still checks that
unplugging closes the stream and shows the disconnected state.
Run `cargo test --locked --all-features --lib desktop::worker::tests` for
the worker's device-event checks. One test holds an automatic read, queues
camera Apply and delivers a device event. It checks that the queued request
is rejected before dispatch and that a fresh request can run after inventory
refresh.
For a manual camera or assignment read, set `expect_read` on the fixture click.
The harness waits for the matching request and can retry a missed click. Keep
the scenario's exact request counts so duplicate reads still fail the test.

When an IPC reply is deliberately held, locate buttons before the hold with
`locate_text` and use `click_last_text_target` while the reply is pending.
To verify pending text, use `capture` before `release` and
`assert_capture_text` afterward. Keep the request and write assertions so
a slow text recognition run cannot consume the app's reply deadline. The wheel
profile fixture holds a separate automatic camera read for each draft action
and verifies the screenshot captured before each release.

For Headphones, build the desktop binary and run the checked-in
scenario after installing those QA tools:

```sh
cargo build --locked --all-features
LOGILUX_UI_BINARY="$PWD/target/debug/logilux" LOGILUX_UI_OUT="$PWD/target/playback-graph-x11" python3 tests/native_ui.py < tests/playback_graph_ui.jsonl
LOGILUX_UI_BINARY="$PWD/target/debug/logilux" LOGILUX_UI_BACKEND=wayland LOGILUX_UI_OUT="$PWD/target/playback-graph-wayland" python3 tests/native_ui.py < tests/playback_graph_ui.jsonl
LOGILUX_UI_BINARY="$PWD/target/debug/logilux" LOGILUX_UI_OUT="$PWD/target/playback-modes-x11" python3 tests/native_ui.py < tests/playback_modes_ui.jsonl
LOGILUX_UI_BINARY="$PWD/target/debug/logilux" LOGILUX_UI_BACKEND=wayland LOGILUX_UI_OUT="$PWD/target/playback-modes-wayland" python3 tests/native_ui.py < tests/playback_modes_ui.jsonl
```

Wayland additionally requires Weston and wl-clipboard. Set
`LOGILUX_WESTON_BINARY` when Weston is installed outside PATH. The scenario checks
native drags, paced numeric typing, exact presets/saved gains, saved/running
revisions, explicit Start/Update/Stop, failures/retries and Stop during startup.
Its service is synthetic IPC; actual worker/service audio is tested separately
with tests/private_audio.py. The mode scenario switches Playback/Onboard without
mutations. Neither changes host audio or writes physical devices.

The developer in-place audio check requires a PipeWire build with internal
filter-graph support. The private server starts with hardware monitors off.

```sh
cargo test --locked -p logilux-pipewire-dsp
cargo build --release --locked -p logilux-pipewire-dsp
cargo run --release --locked -p logilux-pipewire-dsp --example verification_graphs -- \
  "$PWD/target/release/liblogilux_pipewire_dsp.so" > target/in-place-graphs.jsonl
LADSPA_PATH="$PWD/target/release" python3 tests/private_audio.py --out target/in-place-audio -- \
  python3 "$PWD/tests/in_place_audio.py" "$PWD/target/in-place-graphs.jsonl"
```

To verify that WirePlumber can add and remove Logilux processing during an
active audio stream while preserving an independent effect, reuse those
graphs in a private WirePlumber 0.5.19 session. This also measures live EQ
updates at the selected sink and checks that a second sink stays unchanged.
The native audio helper verifies the sink and graph before writing and checks
the control readback. The fixture also tests rejected requests against a
different graph and a replaced sink. The lease fixture installs the same
separate WirePlumber component as the native packages, using private data
and configuration directories. It checks Start, Stop, duplicate Start,
forced helper termination and removal of the selected sink.
The fixture feeds each playback sink continuously until shutdown so the
selected stream stays available through clock changes on slower runners.
The direct-lease clock check uses `pw-profiler -J -n 10` from the modern
PipeWire tools. It requires two distinct completed cycles on the original
sink's graph at each selected rate and records their driver IDs and cycles.
PipeWire 1.6.2 and 1.6.12 provide the required JSON option. The independent
filter-rule lease fixture itself requires the conditional rules support used
by the current Arch package CI stack. The
synthetic microphone writes 32 ms chunks at its declared 48 kHz rate, with a
small initial buffer. This avoids flooding the PipeWire FIFO source before
measuring the existing signal tolerances.

```sh
cargo build --release --locked --no-default-features --example pipewire_policy_client
cargo build --release --locked --no-default-features --bin logilux-audio
python3 tests/in_place_audio.py target/in-place-graphs.jsonl \
  --write-policy target/in-place-policy.json --eq-leases
LADSPA_PATH="$PWD/target/release" python3 tests/private_audio.py \
  --out target/in-place-policy --wireplumber-filter-rules target/in-place-policy.json \
  --wireplumber-eq-leases -- \
  python3 "$PWD/tests/in_place_audio.py" "$PWD/target/in-place-graphs.jsonl" \
  --policy-client "$PWD/target/release/examples/pipewire_policy_client" \
  --eq-helper "$PWD/target/release/logilux-audio" --eq-leases
```

Run the same policy with the actual profile store and service socket to
verify that Start and saved-curve updates work on an idle stereo sink:

```sh
LADSPA_PATH="$PWD/target/release" python3 tests/private_audio.py \
  --out target/in-place-service --wireplumber-eq-leases -- \
  cargo test --locked --no-default-features --test playback_service \
  service_runs_stereo_eq_on_the_selected_pipewire_sink_without_a_virtual_output -- --ignored
```

Verify recovery with playing, idle and suspended outputs while replacing WirePlumber in
private PipeWire sessions. Restrict each private session to one available CPU
to exercise the graph renegotiation timing observed during Arch validation.
The receipt records the affinity and the fixture checks resumed playback,
old graph retirement, retention of an independent effect and a new EQ lease.
The QA inspector binds the selected node and reads registry identities and
effect parameters directly. The harness waits for the previous manager's
metadata to retire before starting its replacement. A private pipe sink
measures fresh PCM in each case to verify the independent effect, EQ gain,
retirement and replacement gain, including when dormant controls are hidden.

```sh
cargo build --release --locked --no-default-features --example pipewire_policy_client
LADSPA_PATH="$PWD/target/release" python3 tests/private_audio.py \
  --out target/in-place-recovery --wireplumber-eq-leases --expect-wireplumber-restart --single-cpu -- \
  python3 tests/wireplumber_eq_recovery.py "$PWD/target/release/logilux-audio" \
  --inspector "$PWD/target/release/examples/pipewire_policy_client"
LADSPA_PATH="$PWD/target/release" python3 tests/private_audio.py \
  --out target/in-place-recovery-idle --wireplumber-eq-leases --expect-wireplumber-restart --single-cpu -- \
  python3 tests/wireplumber_eq_recovery.py "$PWD/target/release/logilux-audio" \
  --inspector "$PWD/target/release/examples/pipewire_policy_client" --idle
LADSPA_PATH="$PWD/target/release" python3 tests/private_audio.py \
  --out target/in-place-recovery-suspended --wireplumber-eq-leases --expect-wireplumber-restart --single-cpu -- \
  python3 tests/wireplumber_eq_recovery.py "$PWD/target/release/logilux-audio" \
  --inspector "$PWD/target/release/examples/pipewire_policy_client" --suspended
```

The direct surround release checks replace WirePlumber separately for each
saved layout. They verify the original stream and its applied gain when the
policy returns. Use a fresh private session for each layout.

```sh
(
  set -e
  cargo build --locked --release -p logilux-pipewire-dsp
  for layout in 51 71; do
    LADSPA_PATH="$PWD/target/release" python3 tests/private_audio.py \
      --out "target/in-place-surround-$layout" --wireplumber-eq-leases --expect-wireplumber-restart -- \
      cargo test --locked --no-default-features --test playback_service -- --ignored --exact \
      "direct_surround_${layout}_recovers_the_last_applied_curve_after_policy_restart"
  done
)
```

For microphone effects, the private fixture keeps one recording stream
connected during Start, a Blue VO!CE gain change, a switch to the Robot
character voice, helper failure and WirePlumber restart. It measures the
captured signal and checks device identity and session defaults.

```sh
LADSPA_PATH="$PWD/target/release" python3 tests/private_audio.py \
  --out target/in-place-microphone --wireplumber-eq-leases --expect-wireplumber-restart -- \
  python3 tests/microphone_leases.py "$PWD/target/release/logilux-audio"
```

Pass `--aux` after the helper path to exercise the one-channel AUX0 profile
reported by the PRO X 2 receiver. To use the PipeWire ALSA PCM with tones
generated at the graph clock, omit `--expect-wireplumber-restart` and pass
`--alsa --aux --graph-rate 192000` after the helper path.
[ALSA measurement evidence](docs/research/2026-12-15-microphone-source-rates.md#alsa-measurement-stimulus).

#### Microphone endpoint recovery

The release audio checks also exercise a failed direct microphone startup
with two private PipeWire servers. Run the same case with matching application
and helper builds and the staged LADSPA module.

```sh
LADSPA_PATH="$PWD/target/release" python3 tests/private_audio.py \
  --out target/microphone-endpoint --timeout 85 --wireplumber-eq-leases -- \
  python3 tests/microphone_endpoint_recovery.py "$PWD/target/release/logilux" \
  "$PWD/target/release/logilux-audio"
```

For the native profile-switch interaction check, install the QA tools and run:

```sh
sudo apt-get install python3-xlib imagemagick tesseract-ocr tesseract-ocr-eng libxtst6 xvfb libgl1-mesa-dri
cargo build --release --locked --all-features
python3 tests/profile_switch_ui.py
LOGILUX_UI_OUT="$PWD/target/profile-switch-ui" python3 tests/native_ui.py < target/profile-switch-ui/commands.jsonl
```

This checks private synthetic profiles and writes screenshots under `target/`.
It holds a background device read while testing both save and discard from the
switch dialog. The camera close fixture in `tests/camera_live_acceptance.py`
also holds a read and verifies camera restoration before the window closes.

The profile save fixture holds an automatic camera read while saving an EQ
draft. It uses the dock button, Ctrl+S and the disconnected-device card, and
checks the requested curve and revision after each write. Install Weston for
the Wayland run.

```sh
LOGILUX_UI_BINARY="$PWD/target/release/logilux" LOGILUX_UI_OUT="$PWD/target/profile-save-background-x11" \
  python3 tests/native_ui.py < tests/profile_save_background_ui.jsonl
LOGILUX_UI_BACKEND=wayland LOGILUX_UI_BINARY="$PWD/target/release/logilux" \
  LOGILUX_UI_OUT="$PWD/target/profile-save-background-wayland" \
  python3 tests/native_ui.py < tests/profile_save_background_ui.jsonl
```

For the macro editor, use `tests/macro_save_background_ui.jsonl` with the same
commands and dedicated output directories. It checks the stored repeat mode
and replays the save inputs while the read is held to check deduplication.

The macro recording fixture sends synthetic keyboard events to a private
window. It checks cancel, a modifier chord, timed steps and the exact saved
sequence. Repeat with `LOGILUX_UI_BACKEND=wayland` for Weston.

```sh
cargo test --locked --all-features macro_recording
cargo build --locked --all-features --bins
LOGILUX_UI_BINARY="$PWD/target/debug/logilux" python3 tests/native_ui.py < tests/macro_recording_ui.jsonl
```

### Kernel-level macro playback

The manual playback test uses QEMU/KVM with an installed x86_64 Linux kernel
that supports uinput and evdev. Either can be built in or packaged as a
module. The test needs readable kernel and module files, a system Python,
`modprobe`, `cpio`, a C compiler with static libc and, for Zstandard modules,
`zstd`. The app and its sibling audio helper run from a temporary
initramfs. The guest has no host input devices, disks or network attached.

From the same source revision as the installed files under test, pass the
Logilux executable, its expected version and the service protocol version.
The audio helper must be beside the executable. For an AppImage, extract
`usr/bin/logilux*` before running the fixture.

```sh
python3 tests/macro_uinput_acceptance.py \
  --binary "$logilux_path" --version "$logilux_version" --ipc "$logilux_protocol"
```

Use `--kernel-release` to boot another installed kernel. To test packages
without installing them, extract the kernel and its matching modules into a
private directory. Ensure its `lib/modules` points to the package's module
tree, run `depmod -b "$guest_kernel_root" "$guest_kernel_release"`, and pass
`--kernel-root "$guest_kernel_root" --kernel-release "$guest_kernel_release"`.
Set `TMPDIR` to a
writable directory with more space if `/tmp` is full or quota-limited. The
fixture verifies raw key events, key release on Stop, permission recovery,
reuse of the output and removal on shutdown.
Add `--profile-lua-input` to exercise a saved profile's Lua keyboard and mouse
output in the guest, including signed relative movement, wheel events and
retirement of the script's two virtual devices when switching profiles.
Add `--profile-gaming-keys` to boot the emulated HID++ gaming keyboard and
exercise numbered callbacks, script M-bank selection and M-key indicator
commands, profile routing release, lost acknowledgements and recovery after an
abrupt daemon exit. Add `--profile-mouse-buttons` to
exercise simultaneous keyboard and mouse callbacks, primary-button opt-in,
independent route recovery and receiver-slot replacement. These modes use the
guest's own kernel devices.

Add `--xorg-module-dir /usr/lib/xorg/modules` to repeat the run with a
focused X11 client inside the guest. The directory needs the Xorg dummy
video and evdev input drivers. The host also needs Xorg, `xkbcomp`,
`setxkbmap`, XKeyboardConfig data, `udevadm`, `libxkbcommon` and its X11
library, and Xlib and XTest development headers. The guest uses a software
display and opens the virtual input device explicitly. The focused client
checks German layout key events and refusal before typing when a character is
unmapped or the virtual keyboard uses a different keystroke.

The keyboard portal tests use `dbus-daemon` to start private session buses.
Run them with the same command used in Linux CI.

```sh
cargo test --locked --all-features --lib input::keyboard_portal::transport_tests -- --ignored
```

To verify a device trigger through the keyboard portal, build the release
binary and its `logilux-audio` helper as above. Use the `logilux` library test
executable printed by the first command. You can strip a copy in a scratch
directory to reduce the guest image size.

```sh
cargo test --locked --all-features --lib --no-run
python3 tests/macro_uinput_acceptance.py --binary "$logilux_binary" \
  --version "$logilux_version" --ipc "$logilux_protocol" \
  --hidpp-text-portal-test "$logilux_library_test"
```

This mode uses an emulated HID++ mouse and private D-Bus portal in the QEMU
guest. Repeat with `--hidpp-macro-service` to include a key-only assignment on
the same device and verify it survives revoking text access.

Use `--weston-runtime /` in a separate run to test native Wayland delivery
and automatic keyboard discovery. The host needs Weston with the DRM backend
and kiosk shell, `seatd`, systemd udev, libinput data, `wayland-scanner`, XDG
Shell protocol data and Wayland client development headers. The guest kernel
needs `vkms` for its virtual KMS output. The fixture stages and loads the
selected kernel's module dependencies inside the guest in order.
An extracted Weston package directory
containing `usr/bin/weston` can replace `/`. Use `--xdg-shell-protocol` if the
`xdg-shell.xml` file is outside the standard protocol data directory.
[Kernel and desktop playback results](docs/research/2026-12-12-macro-uinput-acceptance.md).

### Kernel-level G-SHIFT write replay

The format-7 fixture uses the same disposable QEMU guest as the macro test.
An emulated wired mouse exposes a hidraw node in the guest. The fixture
checks its unique test identity before sending commands. The Rust test runs
as an ordinary guest user and verifies the edit and restore byte for byte.

From the checkout, set `app` to the candidate executable beside its audio
helper. Set `logilux_version` and `logilux_protocol` to that candidate's
version and IPC values. Build the test and strip debug symbols from a separate
copy to limit the size of the initramfs. The guest exercises both the
low-level write transaction, combined sensitivity and button edits, guarded onboard profile selection and the ordinary service with the emulated mouse. The replay also exercises the guarded format-2 and format-3 G502 profiles and format-4 G203/G102 LIGHTSYNC and original PRO X SUPERLIGHT sectors, including restoration through the unprivileged service. The G502 LIGHTSPEED replay additionally exercises all four active input ownership guards and permits verified disabled-slot changes during those reservations.

```sh
qa_dir=$(mktemp -d)
cargo test --locked --no-default-features --lib --no-run --message-format json \
  > "$qa_dir/build.jsonl"
test_binary=$(jq -r 'select(.reason == "compiler-artifact" and .target.name == "logilux" and .executable != null) | .executable' "$qa_dir/build.jsonl")
objcopy --strip-debug "$test_binary" "$qa_dir/onboard-shift-write-test"
python3 tests/macro_uinput_acceptance.py --binary "$app" --version "$logilux_version" \
  --ipc "$logilux_protocol" \
  --onboard-shift-write-binary "$qa_dir/onboard-shift-write-test"
```

[Flash transaction evidence](docs/research/2026-12-11-onboard-profile-backup.md#replay-a-format-7-sector-write).

### Kernel-level modern receiver inventory

With the built Logilux executable beside its audio helper and a readable
installed kernel with generic HID, hidraw and UHID, run the disposable
receiver fixture as follows. Use the candidate's version and IPC values.

```sh
python3 tests/macro_uinput_acceptance.py --binary "$logilux_binary" \
  --version "$logilux_version" --ipc "$logilux_protocol" --modern-pairing
```

The fixture checks the CLI and normal daemon request path, including a
sparse set of responding endpoints, a responding and a sleeping slot beyond
address 6 reported by arrival notifications, an ordinary departure of an
announced slot, an explicit removal after the initial ping, and an incorrect
slot echo. It verifies the removed child is absent from both observed
pairings and the refreshed Gear inventory. The G305 modern pairing window
also reports a sleeping newly paired device through an arrival and ordinary
disconnection notification, without a responding child ping.
The responding extra child is read directly through the ordinary HID++ claim
listener, and a later unit-identity change rejects the read. The guest starts
its own unprivileged listener using the same fixture as HID++ assignment QA.
It verifies removal approval,
rejection of the invalidated approval, exact identity reads, one slot removal
request, the post-command observation and rejection of token reuse. It uses
emulated USB HID reports and does not access host devices. The modern fixture
runs both an uncatalogued receiver and a USB ID with a register-based route.

The companion register-based fixture is reproducible with:

```sh
python3 tests/macro_uinput_acceptance.py --binary "$logilux_binary" \
  --version "$logilux_version" --ipc "$logilux_protocol" --legacy-pairing
```

This receiver rejects the HID++2 ping. The guest verifies the fallback
inventory, stale-identity rejection, single register removal, and readback of
remaining pairings. It binds a private USB-interface sysfs tree inside the
RAM-only guest to its emulated kernel HID device.

### Kernel-level HID++ assignments

Use `--hidpp-assignment-read` in a separate run to verify HID++ assignment
reads through the guest kernel. The installed kernel needs generic HID,
hidraw and UHID. The fixture emulates a G502 X inside the guest, checks two
independent readers and exercises Logilux's public daemon request path.
With IPC 23 or newer it also checks that Save leaves the device unchanged,
rejects a stale apply revision, applies the saved target and reads back the
restored default through the same guest hidraw device.
IPC 24 adds checks for active profile selection, preservation of a competing
write, and restoration from a record left by a killed daemon. With
`--hidpp-macro-service`, the guest also exercises two wireless native mappings
on one receiver. Both saved identities are resolved with an empty registry.
The sibling restores while a replacement occupies the first slot. After a
daemon restart, the original unit restores when it returns to that slot.
Build the Rust observer separately with
`cargo build --locked --no-default-features --example hidpp_assignment_events`.
Pass `--hidpp-events-binary target/debug/examples/hidpp_assignment_events` on
the same guest command to verify press and release transitions, cleanup on
removal, and temporary diversion and restoration. Only the emulated mouse
receives the configuration writes. The fixture also replaces that mouse with
an identical model at the same hidraw path and verifies that restoration is
refused on the replacement. For the daemon dispatch test, build the
candidate `logilux` and `logilux-audio` executables and pass
`--hidpp-assignment-read --hidpp-macro-service` with that binary.
The test presses and releases an emulated device button, reads generated
keys from the guest kernel and checks Stop, deletion while held, disconnect,
a failed restore acknowledgement followed by retry, and post-crash restoration.
It also verifies that a failed deletion releases keys from the same macro
when it is playing manually.
The observer case also attempts two simultaneous reservations for one control.
The daemon dispatch run uses a second fixture with two receiver slots. It holds
the command lock during probing and releases, replaces the armed unit in the same slot,
and verifies independent restore records across restart before bringing back
the original unit. With two separate interfaces, a held command lock on the
first pending button still allows the second to recover in the same retry.
[Hidraw assignment verification](docs/research/2026-12-12-hidpp-hidraw-acceptance.md).

The saved mapping desktop fixture checks that **Save profile** and **Remove
mapping** leave the device alone and that explicit Apply uses the saved
revision. It runs in desktop CI on both backends. For a local X11 run:

```sh
QA_MODE=saved_button_mappings LOGILUX_UI_OUT="$PWD/target/saved-button-mappings-x11" python3 tests/native_ui.py < tests/saved_button_mappings_ui.jsonl
```

The Assignments desktop fixture uses a private service and a generated
button inventory. It verifies the revision-scoped arm request, the title-bar
Stop action and retrying a failed restoration. Run it on both backends.

```sh
QA_MODE=button_macro LOGILUX_UI_OUT="$PWD/target/button-macro-x11" python3 tests/native_ui.py < tests/button_macro_ui.jsonl
QA_MODE=button_macro LOGILUX_UI_BACKEND=wayland LOGILUX_UI_OUT="$PWD/target/button-macro-wayland" python3 tests/native_ui.py < tests/button_macro_ui.jsonl
```

Use `tests/profile_button_bindings_ui.jsonl` with the same fixture to check
adding, saving, discarding and removing profile button macros on both desktops.
It checks the saved profile and opt-in and counts device commands. The
`--hidpp-macro-service` guest also exercises selected and persistent
profiles, live playback from multiple saved controls, Stop and receiver recovery
after a crash. Read the candidate IPC version from `src/protocol.rs` and pass
it to `tests/macro_uinput_acceptance.py --ipc`.
Add `--hidpp-profile-x11` to open real X11 windows in a guest and exercise
foreground and persistent-profile selection while the daemon reads emulated
HID++ input. The host needs Xvfb, xkbcomp, X11 keyboard and misc font data,
and Xlib development headers. Use `--hidpp-profile-kwin` instead to drive a
private KWin Wayland session. The KWin fixture stages the Arch/CachyOS KWin,
Qt 6, D-Bus and Mesa paths, plus Wayland development headers,
`wayland-scanner` and the XDG Shell XML. If the XML is installed elsewhere,
pass its path with `--xdg-shell-protocol`. Only the emulated mouse receives
button writes.

### HID++ profile application

The HID++ profile-application checks cover connection reuse, the complete
transaction deadline and readback using synthetic devices and scripted
transport replies:

```sh
cargo test --locked --no-default-features --lib devices::
cargo test --locked --no-default-features --test hidpp --test hidpp_controls --test device_registry
```

The Catalogue fixtures cover the scrolling area and search on both backends,
and the tall and minimum-height windows on X11. Run them with the same native
desktop dependencies as the profile checks, plus Openbox for the X11
window-resize check. On Ubuntu, install it with `sudo apt-get install openbox`.

```bash
LOGILUX_UI_OUT="$PWD/target/catalogue-scroll-x11" python3 tests/native_ui.py < tests/catalogue_scroll_ui.jsonl
LOGILUX_UI_BACKEND=wayland LOGILUX_UI_OUT="$PWD/target/catalogue-scroll-wayland" python3 tests/native_ui.py < tests/catalogue_scroll_ui.jsonl
LOGILUX_UI_DESKTOP=1 LOGILUX_UI_OUT="$PWD/target/catalogue-tall-x11" python3 tests/native_ui.py < tests/catalogue_tall_ui.jsonl
```

Shared USB model identification uses generated HID and USB parent nodes.
The desktop case checks the identity label and searches the shared ID from
the device overview. Run the desktop case again with
`LOGILUX_UI_BACKEND=wayland` for the Wayland check.

```bash
cargo test --locked --no-default-features --test discovery
QA_MODE=shared_usb_identity python3 tests/native_ui.py < tests/shared_usb_identity_ui.jsonl
```

USB audio discovery uses generated ALSA class links, card directories and
PCM nodes. The desktop case exercises the existing microphone path for a
Yeti with no HID interface. Run the desktop case again with
`LOGILUX_UI_BACKEND=wayland` for the Wayland check.

```bash
cargo test --locked --no-default-features --lib devices::sound
QA_MODE=usb_audio_discovery python3 tests/native_ui.py < tests/usb_audio_discovery_ui.jsonl
```

Wheel readback uses generated USB and HID paths with driver attributes.
The desktop case shows the PlayStation G923 pedal mode and the RS50 range.
Repeat with `LOGILUX_UI_BACKEND=wayland` for the Wayland check.

```bash
cargo test --locked --no-default-features --lib devices::wheel
QA_MODE=wheel_driver_coverage python3 tests/native_ui.py < tests/wheel_driver_coverage_ui.jsonl
```

The adjustment fixtures cover steering range, pedal modes, centering spring,
explicit Apply and a read-only wheel. They hold a generated camera read while
the wheel controls accept a click. A driver adjustment is sent once after
release, even when Apply is clicked twice. The fixture also copies and
clears the profile range while the read is still held. The service tests use generated sysfs attributes.
Repeat the desktop cases with `LOGILUX_UI_BACKEND=wayland` for Wayland.

```bash
cargo test --locked --no-default-features --lib devices::wheel
cargo build --locked --bin logilux
QA_MODE=wheel_range LOGILUX_UI_BINARY="$PWD/target/debug/logilux" python3 tests/native_ui.py < tests/wheel_range_ui.jsonl
QA_MODE=wheel_pedals LOGILUX_UI_BINARY="$PWD/target/debug/logilux" python3 tests/native_ui.py < tests/wheel_pedals_ui.jsonl
QA_MODE=wheel_centering LOGILUX_UI_BINARY="$PWD/target/debug/logilux" python3 tests/native_ui.py < tests/wheel_centering_ui.jsonl
cargo test --locked --lib saved_wheel_range_applies_manually
QA_MODE=wheel_range_profile LOGILUX_UI_BINARY="$PWD/target/debug/logilux" python3 tests/native_ui.py < tests/wheel_range_profile_ui.jsonl
```

The Lighting fixtures use two synthetic zones. Run with `QA_LIGHTING_WAVE=1`
to verify reduced Cycle saturation across two compatible zones, then save
Wave with the same saturation and a selected direction. Wire tests also
verify mixed legacy and saturation-capable Cycle zones. The second desktop
fixture checks that an unavailable
saved Wave stays visible. Repeat both desktop commands with
`LOGILUX_UI_BACKEND=wayland` for Wayland.

```bash
cargo test --locked --test hidpp_controls
QA_MODE=lighting_effects QA_LIGHTING_WAVE=1 python3 tests/native_ui.py < tests/lighting_wave_ui.jsonl
QA_MODE=lighting_effects QA_LIGHTING_WAVE=1 QA_LIGHTING_MIXED_CYCLE=1 python3 tests/native_ui.py < tests/lighting_mixed_cycle_ui.jsonl
QA_MODE=lighting_effects python3 tests/native_ui.py < tests/lighting_effects_ui.jsonl
```

Run the onboard profile reader and desktop export against generated HID++
sectors and a private service. The UI case checks the clipboard JSON and
retires the result after a read failure or reconnect.

```bash
cargo test --locked --lib devices::onboard
QA_MODE=onboard_profiles python3 tests/native_ui.py < tests/onboard_profiles_ui.jsonl
QA_MODE=onboard_profiles LOGILUX_UI_BACKEND=wayland python3 tests/native_ui.py < tests/onboard_profiles_ui.jsonl
```

Use `QA_SHIFT_LAYOUT=1` with `QA_MODE=onboard_profiles` and
`tests/onboard_shift_ui.jsonl` to check stored G-SHIFT trigger slots, alternate
records and the copied backup with synthetic sectors.

Run the draft fixture on X11 and Wayland. The Wayland command uses format 7
to check both button tables at their newer sector offsets. The fixture moves
the trigger to another normal slot, switches layers using Tab and Enter,
changes an alternate action, and compares
the complete exported backup with an independently recalculated checksum. It
confirms both manual reads reached the private service and checks that Discard
and re-reading each clear the draft.

```bash
QA_MODE=onboard_profiles QA_SHIFT_LAYOUT=1 python3 tests/native_ui.py < tests/onboard_shift_draft_ui.jsonl
QA_MODE=onboard_profiles QA_SHIFT_LAYOUT=1 QA_SHIFT_FORMAT=7 LOGILUX_UI_BACKEND=wayland python3 tests/native_ui.py < tests/onboard_shift_draft_ui.jsonl
```


Run the receiver microphone controls against the scripted ALSA interface and
private desktop fixtures. The ABI test uses the installed Linux C headers.

```bash
cargo test --locked --lib headset_mic
LOGILUX_UI_OUT="$PWD/target/headset-mic-x11" python3 tests/native_ui.py < tests/headset_mic_ui.jsonl
LOGILUX_UI_BACKEND=wayland LOGILUX_UI_OUT="$PWD/target/headset-mic-wayland" python3 tests/native_ui.py < tests/headset_mic_ui.jsonl
```

Run the automatic microphone selection tests against fake USB and source
metadata and the two private desktop fixtures. The desktop checks wait for the
input list to reflect each synthetic inventory change before selecting a source.

```bash
cargo test --locked --lib capture_association_tests
LOGILUX_UI_OUT="$PWD/target/associated-microphone-x11" python3 tests/native_ui.py < tests/associated_microphone_ui.jsonl
LOGILUX_UI_BACKEND=wayland LOGILUX_UI_OUT="$PWD/target/associated-microphone-wayland" python3 tests/native_ui.py < tests/associated_microphone_ui.jsonl
QA_MODE=microphone_device_scope LOGILUX_UI_OUT="$PWD/target/microphone-device-scope-x11" python3 tests/native_ui.py < tests/microphone_device_scope_ui.jsonl
QA_MODE=microphone_device_scope LOGILUX_UI_BACKEND=wayland LOGILUX_UI_OUT="$PWD/target/microphone-device-scope-wayland" python3 tests/native_ui.py < tests/microphone_device_scope_ui.jsonl
```

### Microphone release handoff

To check an upgrade between two built or extracted releases, set `OLD` and
`NEW` to their package roots. The microphone fixture discovers the build and
IPC version from each service. It verifies a busy upgrade, the saved profile,
and audio continuity on the same generated input and capture stream.
The fixture expects a snapshot after Stop through protocol 34 and a stopped
microphone status from protocol 35 onward.

```bash
LADSPA_PATH="$NEW/usr/lib/ladspa" python3 tests/private_audio.py \
  --out /var/tmp/logilux-microphone-handoff \
  --packaged-wireplumber-eq-leases "$OLD/usr/share/wireplumber" -- \
  python3 tests/microphone_release_handoff.py \
    "$OLD/usr/bin/logilux" "$NEW/usr/bin/logilux"
```

Use `--profile-schemas 8 11` after the two executable paths when testing
0.27.0 to 0.43.0. This permits exactly that schema identifier change and
compares every other field. For the direct route, choose the current policy
with `--packaged-wireplumber-eq-leases "$NEW/usr/share/wireplumber"`. Use the
old policy and add `--expect-virtual-fallback` after the executable paths
to verify that the regular recording stays dry and the virtual microphone
receives the processed signal. Both paths verify endpoints and defaults.

Run the foreground selection integration check with Xvfb, Openbox and
`python3-xlib` installed. It starts an isolated X11 window manager and a
private Logilux daemon using the built app and its adjacent audio helper.

```bash
python3 tests/application_profiles.py --out target/application-profiles
```

For KDE Plasma 6 Wayland, install KWin, Konsole, `qdbus6` and the D-Bus tools.
The fixture starts a private bus and virtual compositor. It leaves an
unrelated KWin script loaded, checks the daemon's Wayland subscription
and verifies fallback and recovery while the compositor is stopped.

```bash
python3 tests/application_profiles_kwin.py --out target/application-profiles-kwin
```

The focus fixtures include generated Steam environment variables, with two X11
windows sharing an executable and a separate Steam-linked native Wayland
window in KWin. Both restart the private daemon with saved links and check
that monitoring starts before sending an IPC request to the restarted
process. The X11 fixture also opts in a synthetic disconnected mouse and
checks that the real daemon schedules a device change only while its linked
window is focused. To test the state machine with a recording backend:

```sh
cargo test --locked --no-default-features --lib profile_device_settings
cargo test --locked --no-default-features --lib foreground_profile_applies_only
```

The linked playback check uses the private PipeWire server and a generated
tone to verify the running curve and unchanged virtual sink:

```sh
cargo build --locked --no-default-features --bin logilux-audio
LOGILUX_QA_PLAYBACK_HELPER="$PWD/target/debug/logilux-audio" \
  python3 tests/private_audio.py --out target/profile-playback-audio -- \
  cargo --config profile.test.package.logilux.opt-level=3 test --locked --no-default-features \
  --lib -- --exact service::tests::linked_playback_switches_live_audio_without_recreating_route_and_restores --ignored
```

For the microphone route, substitute
`service::tests::linked_microphone_changes_processing_without_replacing_capture_or_source`
as the exact test name. This measures a generated voice-band tone and
verifies that both native helpers and the virtual source stay connected.
If the level fails to converge, the test log shows the expected RMS and
the most recent full 125 ms capture windows after the profile selection.
Each window records RMS, peak and the longest quiet run. Compare those
with the service's reported peak to distinguish silent spans from a
continuous signal at the wrong gain.
[Release fixture evidence](docs/research/2026-12-15-linked-microphone-release-diagnostics.md).

To check the desktop picker with installed-app fixtures, run:

```sh
QA_MODE=steam_library LOGILUX_UI_OUT="$PWD/target/steam-library-ui" \
  python3 tests/native_ui.py < tests/steam_library_ui.jsonl
```

The picker fixture uses a private home and generated Steam manifests. It
searches by App ID, checks that Cancel and choosing an item leave the
saved profile alone, then verifies a single explicit save.

Recovery/report clipboard acceptance
also reads the actual selection on that isolated X11 server:

```sh
python3 tests/recovery_loop_ui.py
LOGILUX_UI_OUT="$PWD/target/recovery-loop-ui" python3 tests/native_ui.py < target/recovery-loop-ui/commands.jsonl
```

This is a41-command synthetic flow; it does not read or write your desktop
clipboard. To run it through an isolated native Wayland client, also install
`weston`, `wl-clipboard` and `libegl1`, then run:

```sh
python3 tests/test_native_session.py
LOGILUX_UI_BACKEND=wayland LOGILUX_UI_OUT="$PWD/target/wayland-recovery-ui" python3 tests/native_ui.py < target/recovery-loop-ui/commands.jsonl
python3 tests/wayland_clipboard_ui.py
LOGILUX_UI_BACKEND=wayland LOGILUX_UI_OUT="$PWD/target/wayland-ui" python3 tests/native_ui.py < target/wayland-ui/commands.jsonl
```

The saved-revision hardware Apply flow uses only synthetic IPC, including the
required profile revision and matching result metadata:

```sh
LOGILUX_UI_OUT="$PWD/target/apply-revision-ui-x11" python3 tests/native_ui.py < tests/apply_revision_ui.jsonl
LOGILUX_UI_BACKEND=wayland LOGILUX_UI_OUT="$PWD/target/apply-revision-ui-wayland" python3 tests/native_ui.py < tests/apply_revision_ui.jsonl
```

The helper owns Xvfb and a Weston X11/Pixman/kiosk compositor. Logilux connects
only to its private Wayland socket, with `DISPLAY` absent; clipboard readers use
that socket too. Requested Wayland mode fails if dependencies or native rendering
are unavailable. `LOGILUX_WESTON_BINARY` can select an extracted local Weston
wrapper; `LOGILUX_UI_BINARY` selects the desktop binary under test. Default mode
remains X11. See the [acceptance boundaries](docs/research/2026-12-08-wayland-acceptance.md).
The43-command clipboard sequence checks exact UTF-8 draft copying and external
JSON paste/import with a character voice, at both window sizes. It owns a
foreground `wl-copy` producer and reads using `wl-paste`; neither accesses your
desktop clipboard. Rust CI runs it plus recovery41 on its distribution Weston.

The save-integrity sequence checks actual keyboard/button saves, clean and repeated
shortcuts, a deliberately held response, newer edits, a failed write and modal
blocking. It uses synthetic IPC and never runs a macro or injects device input:

```sh
python3 tests/save_integrity_ui.py
LOGILUX_UI_OUT="$PWD/target/save-integrity-ui" python3 tests/native_ui.py < target/save-integrity-ui/commands.jsonl
```

## Submit evidence with your change

For vendor behavior, inspect the pinned reference artifact before implementing
an inferred algorithm or protocol. Verify REA's provider readiness; an installed
CLI alone does not establish native decompilation. Follow the
[reference evidence audit](docs/research/2026-12-09-rea-evidence-audit.md).
For Linux integration, inspect the real interface or documented ABI before
constructing sanitized fixtures. Keep recovered facts, synthetic measurements
and physical acceptance distinct.

Device read recovery has its own synthetic sequence. It reads no real device,
captures no video and never saves or applies hardware settings:

```sh
python3 tests/device_read_ui.py
LOGILUX_UI_OUT="$PWD/target/device-read-ui" python3 tests/native_ui.py < target/device-read-ui/commands.jsonl
LOGILUX_UI_BACKEND=wayland LOGILUX_UI_OUT="$PWD/target/device-read-wayland-ui" python3 tests/native_ui.py < target/device-read-ui/commands.jsonl
```

The41 commands cover camera read→empty→retry, failed read→retry, a dirty draft
through disconnect/reconnect, and both window sizes. Exact request counts require
six camera reads and zero Save/Apply/macro/microphone operations. App/model tests
separately check receiver/child scope and wrong-target response rejection.

In the pull request, describe the user-visible change, how you tested it and what still needs hardware confirmation. For device controls, distinguish discovery, a successful getter, a setter with readback, and persistence after reconnect. A catalogue entry identifies a model. Claiming support for a setter or firmware operation requires evidence for that operation on the relevant hardware. Update the feature ledger when the evidence changes.

For protocol and DSP work, link the public source and revision used to derive the behavior. For synthetic numerical fixtures, include their provenance, input format, parameters and expected output. State which cases were measured and which were inferred from source. The [high-pass fixture notes](tests/fixtures/highpass/README.md) show how to document the boundary.

Submit code and materials you can distribute under the project's [GPL-3.0-or-later license](LICENSE). Keep vendor installers, native vendor binaries, extracted artwork, credentials and private research inputs out of issues, pull requests and their attachments. A short redacted observation or a reproducible synthetic measurement is usually enough.

Character DSP is checked in desktop, headless and optimized headless builds:

```sh
cargo test --locked --test character --test character_persistence
cargo test --release --locked --no-default-features --test character
python3 tests/character_voice_ui.py
LOGILUX_UI_OUT="$PWD/target/character-voice-ui" python3 tests/native_ui.py < target/character-voice-ui/commands.jsonl
```

Rust CI runs once for a pull request update and again when a commit reaches
`main`. You can also run it manually from Actions. New commits cancel older
pull request runs for that same PR, including package previews.
Device controls, onboard profile and assignment workflows run in parallel
from the same verified native QA artifact. The existing Device and assignment
workflows gate requires all three results before the aggregate `linux` check
can succeed. Each worker uploads its own failure diagnostics.

Rust CI installs its build dependencies from the Ubuntu 24.04 runner's
`/etc/apt/sources.list.d/ubuntu.sources`. This keeps the build independent
of preinstalled vendor repositories.

Rust CI caches build artifacts by Ubuntu 24/toolchain/Cargo.lock and saves
successful compilation before GUI acceptance, with a same-toolchain/distro
fallback for older dependency caches. Locked builds revalidate changed
dependencies and source; a failed GUI fixture does not
force another cold dependency build. Release packaging retains a separate
Ubuntu 22 cache to preserve its glibc 2.35 baseline. Tests and actual native flows
still run for each revision; cache reuse does not skip acceptance.

After the Rust checks, the build job uploads the desktop and audio helper
executables with their checksums and source revision. The desktop, device and
assignment, audio and profile editing, device settings and application profiles,
racing, headset, receiver, and X11 and Wayland camera jobs run in parallel using
those exact files. The racing, headset and receiver checks use a suite/backend
matrix with 105 native invocations and their specific device-mode flags. Each
job checks its checkout and both executables against the build receipt. The `linux` check requires all of
these jobs to pass. If a job fails, its diagnostic artifact groups the
screenshots, logs and fixture results for that job or hardware matrix
combination.

The microphone restart retry/Stop fixture is separate from the character selection
flow, using only private synthetic IPC:

```sh
cargo build --release --locked --all-features
python3 tests/microphone_restart_ui.py
LOGILUX_UI_OUT="$PWD/target/restart-ui" python3 tests/native_ui.py < target/restart-ui/commands.jsonl
```

Run the desktop build after optimized headless checks, or copy that executable
to a dedicated QA path and set `LOGILUX_UI_BINARY`. Cargo integration-test builds
can replace `target/release/logilux` with the headless variant.

The source-only fixture verifies zero profile saves/Starts/Stops during two input
switches, unavailable-source intent and the minimum window size:

```sh
python3 tests/microphone_input_ui.py
LOGILUX_UI_OUT="$PWD/target/input-ui" python3 tests/native_ui.py < target/input-ui/commands.jsonl
```

## Actual window resize verification

On X11 the fixture waits for the visible, managed Logilux client. It checks
the managed window list and follows nested frames in the live window tree.
Its seven pointer interaction checks run on both X11 and Wayland.

Install Openbox with the native QA dependencies. The following starts only owned
Xvfb/Openbox or Weston desktop sessions; it never sends input to your desktop:

```sh
python3 tests/native_resize.py
LOGILUX_UI_BACKEND=wayland python3 tests/native_resize.py
```

Unlike screenshot-layout resizing, these checks drag real edges/corners, enforce
940×640, verify maximized suppression, and use the actual Restore/Close buttons.
Wayland evidence includes four native xdg_toplevel resize requests and committed
client geometry. The private desktop shell disables startup animation so input
is ready before testing. On Xvfb versions that advertise `-crtcs`, the fixture
sets the active display output to match its framebuffer. The camera title-bar
fixture also verifies that the pointer reaches the intended button before
clicking. LOGILUX_OPENBOX_BINARY / LOGILUX_WESTON_BINARY can select
private runtimes. An extracted Openbox launcher should include its `usr/share`
in `XDG_DATA_DIRS` so it can load the Clearlooks theme. An extracted Weston can
set `LOGILUX_WESTON_DESKTOP_CLIENT` to its desktop-shell helper. No host install
is performed by either test. Outputs live in target/native-resize-{x11,wayland}.

Device-access setup is part of installation. Native packages install Logilux's
own udev/modules-load policy and the HID++ ownership socket. In a source build, the GUI offers **Set up device
access** when needed; authenticate the one-shot helper only. Keep the GUI and
session daemon unprivileged. `python3 tests/device_access_install.py` and
`python3 tests/release_packaging.py` use inert binaries/temporary destinations;
Rust policy tests use temporary filesystems. Do not trigger host udev or load
modules for synthetic QA. The HID++ guest launches the real listener under a
dedicated UID with an inherited Unix socket. It checks that an inactive account
cannot claim the HID endpoint or write the private ownership directory, and
that a new connection can be claimed. Verify rule syntax with
`udevadm verify packaging/60-logilux.rules`. Full package
activation and removal checks belong in the
disposable containers used by `scripts/validate-packages.sh`. Missing
images have up to three pull attempts. The Ubuntu containers also allow
up to three attempts for a complete signed APT index refresh. Installation
and removal checks run once and retain their original exit status.

For the camera preview-control backend, run these generated/no-device checks:

```sh
cargo test --locked --all-features --test camera_control --test camera_control_helper --test camera_control_service
```

The helper tests compile an owned Rust fixture with `RUSTC` (or `rustc` on PATH).
Their subprocess entry points are ignored in ordinary discovery and are invoked
by their owning tests. They do not open physical cameras.

Run `QA_MODE=camera_apply_connection python3 tests/native_ui.py < tests/camera_apply_connection_ui.jsonl`
on X11 and with `LOGILUX_UI_BACKEND=wayland` for the Wayland fixture. It holds
an automatic refresh of the selected camera, queues one Apply across two
clicks, and reconnects the generated camera before dispatch. It checks refusal
before a write and verifies a successful retry after refreshing the controls.
Full/headless suites
and strict Clippy/fmt remain required; source/IPC changes must be matched by the
native fixture and packaged app/helper versions.


Runtime packaging development retains its source/patch/build recipe and dependency
notices in installed documentation. `python3 tests/release_packaging.py` verifies
native and generated AUR staging without installation. Actual-byte provenance is
checked with:

```sh
python3 tests/appimage_runtime_provenance.py --runtime target/appimage-tools/runtime --metadata target/appimage-tools/runtime-build.json --image path/to/actual-candidate.AppImage
```

This checks the raw build and embedded runtime prefix; it does not replace the
actual launch/lifetime harness or normal-FUSE acceptance. Never substitute the
unreleased custom runtime into an earlier release's frozen acceptance artifacts.


Development 0.13.1 changes runtime packaging and stabilizes the live-camera
footer while retaining camera/audio protocols, IPC13 and saved schemas. The daemon supervisor and privileged
setup wrapper remain required with the per-launch runtime. Build/test a complete
matching app/helper pair; never mix the frozen 0.13.0 binaries with a 0.13.1 fixture.


The runtime documentation payload also includes the complete pinned libfuse
source archive in `packaging/appimage-runtime-library-sources`, with its original
licenses. Its SHA256 must match the pinned dependency script/source record.
Together with the supplied runtime source and patches it supports rebuilding and
relinking; notice-only copies are not accepted by package staging tests.


The camera footer regression holds the actual pointer down after live readback
settles, checks Ctrl+S does not save an intermediate value, releases and saves
once, then checks a later Discard. It compares the actual Apply pixel region
across pending/settled states. With a matching GUI/helper build and the private
native dependencies configured:

```sh
LOGILUX_UI_BINARY="$PWD/target/debug/logilux" python3 tests/camera_live_acceptance.py --backend x11 --cases footer --out-root target/camera-footer-x11
LOGILUX_UI_BINARY="$PWD/target/debug/logilux" python3 tests/camera_live_acceptance.py --backend wayland --cases footer --out-root target/camera-footer-wayland
```

Use separate output roots and a matching Cargo/IPC fixture. No physical camera
is needed. The native held-drag case complements the rendered minimum-width
geometry and saved-revision/connection tests; it does not replace them.

### Current audio runtime against the same compiled clients

Release CI builds the six integration targets and the linked-profile library
tests once in Ubuntu 22.04 and records
Cargo's `--message-format=json` artifacts. The build sets
`profile.test.package.logilux.opt-level=3` because several tests run a real-time
service inside the test process. Inside `tests/private_audio.py`,
`tests/compiled_audio.py --artifacts FILE --build-root BUILD_ROOT --receipt FILE`
runs only those known test executables and records their hashes plus the matching
app/helper. The guarded service child entry is invoked by its parent, not counted
as an independent functional case.

The runtime-only [Ubuntu 26 image](tests/containers/audio-ubuntu26.Containerfile)
and the Arch image run the identical clients read-only with hardware monitors
disabled. All three stacks must pass every functional case named by the test
driver, with their original defaults and zero hardware devices. The base suite
includes the virtual microphone fallback when the direct component is absent.
Compare `compiled-inputs.json` before claiming the same-input result.
The Arch stack runs every direct-audio contract with the installed in-place
policy in a fresh private server using `--isolated-in-place`. Each case has a
240-second deadline, its own logs and server receipt, and must pass with the
matching baseline hashes. These cases cover stereo EQ, microphone effects,
direct 5.1/7.1 playback and endpoint recovery. The fallback suite exercises
the multichannel export.
The [release workflow](.github/workflows/release.yml) records the exact mounts
and commands. Never substitute host audio or install QA packages on the host.


The compiled audio driver requires the explicit functional test names and a
successful nonzero execution count for each suite. Its guarded daemon child is
excluded from that count. `python3 -m unittest discover -s tests -p test_compiled_audio.py`
checks empty/unrelated binaries and incomplete runs are rejected. The current
runtime invocation must supply `--compare-receipt` pointing to the baseline
`compiled-inputs.json`; differing app, helper or test hashes fail the gate before
execution. Receipts for Ubuntu 22.04, Ubuntu 26.04 and Arch and all suite logs are required.

Cargo's artifact JSON supplies executable locations under the selected build
root's `debug` tree. Both `debug/deps` and the hosted toolchain's per-package
`debug/build/.../out` layout are accepted; locations outside that root fail.

After the test command runs, the private harness writes `receipt.json` before
teardown. Inspect `server_exit_codes` for each owned service (null means still
running), `timed_out` for the test deadline, and `defaults_error` if the final
default-device query failed. In that case `defaults_unchanged` is null. An
exited server, a timeout or an unreadable default fails the check.
Pull requests changing the private server harness or its unit tests trigger the
release package check so reviewers can inspect the resulting audio receipts.


A server reporting PipeWire 1.6.2 must retain a real, active legacy microphone
and clear a stale marker without a live module. The retained test export belongs
to the outer private server until it shuts down. The other tested server
versions must unload the exact owned modules and preserve unrelated exports.

### Installed firmware

For fwupd update discovery, run `cargo test --locked --lib devices::firmware::updates`.
The native fixture in `tests/firmware_updates_ui.jsonl` checks the update list,
permission errors, ambiguous matches and device-bound installation confirmation.
It locates the review and confirmation buttons before holding a background
device read, then verifies that reviewing the update does not let confirmation
send an install request while the read is pending. It also simulates a staged
flash, a verified result and a lost installation reply. Use
`QA_MODE=firmware_updates` with `tests/native_ui.py` and an isolated display,
as in the firmware commands below.
Run `python3 tests/firmware_updates_concurrency.py target/debug/logilux` after
building to test rechecks on a private D-Bus service and generated USB records.
This fixture needs Bubblewrap, a D-Bus session runner and Python D-Bus and
PyGObject bindings. It keeps macro Stop available during the lookup and tests
USB replacement, changed fwupd entries, ambiguity and retry. The same Rust
suite exercises the installer with a private D-Bus peer, generated USB camera
and cabinet stream. Use an isolated test device when verifying actual fwupd
installation. The suite itself does not flash hardware.

Run `python3 tests/firmware_real_daemon.py target/debug/logilux` to rehearse an
update with the actual daemon, PolicyKit and a private HTTPS source. Build both
Logilux binaries first. This fixture uses Bubblewrap, `dbus-daemon`, OpenSSL,
`gdbus`, and fwupd 2.1 with the `test` plugin and `fwupdtool`. Its private
device, keys, firmware state and bus are temporary. Namespace UID 0 maps to
the invoking user. The host’s device tree and system bus are absent. Run the
same command with `--drop-reply` to stop the private bus during the simulated
write and verify that the install reservation survives until that fwupd process
exits.

```sh
cargo test --locked --lib devices::firmware
cargo build --locked --bin logilux
QA_MODE=firmware_versions LOGILUX_UI_BINARY="$PWD/target/debug/logilux" LOGILUX_UI_OUT="$PWD/target/firmware-x11" python3 tests/native_ui.py < tests/firmware_versions_ui.jsonl
QA_MODE=firmware_versions LOGILUX_UI_BINARY="$PWD/target/debug/logilux" LOGILUX_UI_BACKEND=wayland LOGILUX_UI_OUT="$PWD/target/firmware-wayland" python3 tests/native_ui.py < tests/firmware_versions_ui.jsonl
QA_MODE=mx_brio_firmware LOGILUX_UI_BINARY="$PWD/target/debug/logilux" LOGILUX_UI_OUT="$PWD/target/mx-brio-firmware-x11" python3 tests/native_ui.py < tests/mx_brio_firmware_ui.jsonl
QA_MODE=mx_brio_firmware LOGILUX_UI_BINARY="$PWD/target/debug/logilux" LOGILUX_UI_BACKEND=wayland LOGILUX_UI_OUT="$PWD/target/mx-brio-firmware-wayland" python3 tests/native_ui.py < tests/mx_brio_firmware_ui.jsonl
QA_MODE=wheel_firmware LOGILUX_UI_BINARY="$PWD/target/debug/logilux" LOGILUX_UI_OUT="$PWD/target/wheel-firmware-x11" python3 tests/native_ui.py < tests/wheel_firmware_ui.jsonl
QA_MODE=wheel_firmware LOGILUX_UI_BINARY="$PWD/target/debug/logilux" LOGILUX_UI_BACKEND=wayland LOGILUX_UI_OUT="$PWD/target/wheel-firmware-wayland" python3 tests/native_ui.py < tests/wheel_firmware_ui.jsonl
```

The desktop scenario uses a synthetic receiver, an offline headset and a
failed refresh followed by recovery. Use `logilux devices` and
`logilux firmware DEVICE_ID` for a physical read. Record the component,
protocol and result when adding hardware acceptance.

### Receiver pairings

Run `cargo test --locked --lib devices::pairing` for inventory and pairing
regressions. The pairing tests check the open and close commands, empty-slot
preflight, timeout, cancellation during polling and missing acknowledgements
with a synthetic receiver.
The writable CLI requires `--confirm` and one of the model IDs offered by
its service inventory when choices exist. The kernel fixtures verify this
shared service path, including a CLI cancellation with SIGINT. Use an
emulated receiver for automatic tests. Record any physical pairing separately.

The desktop fixtures cover reading, permission-error recovery, reconnect,
confirmation, cancellation and verified pairing at 940×640.
Repeat with `LOGILUX_UI_BACKEND=wayland` for Wayland.

```bash
QA_MODE=pairing_inventory python3 tests/native_ui.py < tests/pairing_inventory_ui.jsonl
QA_MODE=pairing_session python3 tests/native_ui.py < tests/pairing_session_ui.jsonl
QA_MODE=pairing_session QA_LEGACY_TARGET=1 python3 tests/native_ui.py < tests/legacy_pairing_target_ui.jsonl
QA_MODE=pairing_session QA_LEGACY_POWERPLAY=1 python3 tests/native_ui.py < tests/legacy_powerplay_ui.jsonl
```

The legacy selected-model desktop fixture exercises exact choice, cancellation,
verified slot identity and refreshed inventory. The `--legacy-pairing` kernel
fixture checks a restricted G305 receiver, rejection of an unapproved target,
one-use approval, CLI cancellation by Ctrl+C, matching and mismatched stored-device results.

The modern desktop fixtures exercise standard and dual model selection,
confirmation, cancellation, observed identity and refresh. Run both on X11
and Wayland. The kernel fixture exercises the real service with a generated
UHID receiver, including lost open acknowledgements, explicit closure,
wrong-target rejection and retained slot identities. Its final window starts
through `pairing-start` and verifies the returned matching slot or failure.

```bash
QA_MODE=modern_receiver QA_MODERN_PAIR=1 python3 tests/native_ui.py < tests/modern_pairing_window_ui.jsonl
QA_MODE=modern_receiver QA_MODERN_PAIR=1 QA_MODERN_PAIR_STANDARD=1 python3 tests/native_ui.py < tests/modern_pairing_standard_ui.jsonl
QA_MODE=modern_receiver QA_MODERN_PAIR=1 QA_MODERN_PAIR_HIGH_RATE=1 python3 tests/native_ui.py < tests/modern_pairing_compatibility_ui.jsonl
QA_MODE=modern_receiver QA_MODERN_PAIR=1 QA_MODERN_PAIR_POWERPLAY=1 python3 tests/native_ui.py < tests/modern_pairing_powerplay_ui.jsonl
python3 tests/macro_uinput_acceptance.py --binary target/debug/logilux --version 0.76.0 --ipc 70 --modern-pairing
```

Set `LOGILUX_UI_BACKEND=wayland` for the four desktop commands. Use the same
built binary and its matching version and IPC for the kernel fixture.

### Foreground camera controls

The desktop fixture holds an automatic read for a second camera during
Discard. It checks that restoration waits for the read and sends exactly
one restore to the original camera without saving or applying the profile.

```sh
cargo test --locked --lib camera::profile
cargo test --locked --lib foreground_camera_restores_before_editing_and_guards_restoration
cargo build --locked --bin logilux
QA_MODE=camera_profile LOGILUX_UI_BINARY="$PWD/target/debug/logilux" LOGILUX_UI_OUT="$PWD/target/camera-profile-x11" python3 tests/native_ui.py < tests/camera_profile_ui.jsonl
QA_MODE=camera_profile LOGILUX_UI_BACKEND=wayland LOGILUX_UI_BINARY="$PWD/target/debug/logilux" LOGILUX_UI_OUT="$PWD/target/camera-profile-wayland" python3 tests/native_ui.py < tests/camera_profile_ui.jsonl
```

The service fixture uses Python 3 and a private generated camera backend.
It verifies late USB attachment, same-port re-enumeration and a restore
interruption that holds the editor until the camera recovers.
The desktop fixture delays the editor's reservation, then checks live
editing and Discard after the camera is released.

### Racing wheel driver readback

```sh
cargo test --locked --lib devices::wheel
cargo build --release --locked --bin logilux
QA_MODE=wheel_readback LOGILUX_UI_OUT="$PWD/target/wheel-x11" python3 tests/native_ui.py < tests/wheel_readback_ui.jsonl
QA_MODE=wheel_readback LOGILUX_UI_BACKEND=wayland LOGILUX_UI_OUT="$PWD/target/wheel-wayland" python3 tests/native_ui.py < tests/wheel_readback_ui.jsonl
QA_MODE=wheel_tuning LOGILUX_UI_OUT="$PWD/target/wheel-tuning-x11" python3 tests/native_ui.py < tests/wheel_tuning_ui.jsonl
QA_MODE=wheel_tuning LOGILUX_UI_BACKEND=wayland LOGILUX_UI_OUT="$PWD/target/wheel-tuning-wayland" python3 tests/native_ui.py < tests/wheel_tuning_ui.jsonl
QA_MODE=wheel_filter LOGILUX_UI_OUT="$PWD/target/wheel-filter-x11" python3 tests/native_ui.py < tests/wheel_filter_ui.jsonl
QA_MODE=wheel_filter LOGILUX_UI_BACKEND=wayland LOGILUX_UI_OUT="$PWD/target/wheel-filter-wayland" python3 tests/native_ui.py < tests/wheel_filter_ui.jsonl
QA_MODE=wheel_profiles LOGILUX_UI_OUT="$PWD/target/wheel-profiles-x11" python3 tests/native_ui.py < tests/wheel_profiles_ui.jsonl
QA_MODE=wheel_profiles LOGILUX_UI_BACKEND=wayland LOGILUX_UI_OUT="$PWD/target/wheel-profiles-wayland" python3 tests/native_ui.py < tests/wheel_profiles_ui.jsonl
QA_MODE=wheel_profile_rename LOGILUX_UI_OUT="$PWD/target/wheel-profile-rename-x11" python3 tests/native_ui.py < tests/wheel_profile_rename_ui.jsonl
QA_MODE=wheel_profile_rename LOGILUX_UI_BACKEND=wayland LOGILUX_UI_OUT="$PWD/target/wheel-profile-rename-wayland" python3 tests/native_ui.py < tests/wheel_profile_rename_ui.jsonl
QA_MODE=wheel_brake_force LOGILUX_UI_OUT="$PWD/target/wheel-brake-force-x11" python3 tests/native_ui.py < tests/wheel_brake_force_ui.jsonl
QA_MODE=wheel_brake_force LOGILUX_UI_BACKEND=wayland LOGILUX_UI_OUT="$PWD/target/wheel-brake-force-wayland" python3 tests/native_ui.py < tests/wheel_brake_force_ui.jsonl
QA_MODE=wheel_onboard_tuning LOGILUX_UI_OUT="$PWD/target/wheel-onboard-tuning-x11" python3 tests/native_ui.py < tests/wheel_onboard_tuning_ui.jsonl
QA_MODE=wheel_onboard_tuning LOGILUX_UI_BACKEND=wayland LOGILUX_UI_OUT="$PWD/target/wheel-onboard-tuning-wayland" python3 tests/native_ui.py < tests/wheel_onboard_tuning_ui.jsonl
QA_MODE=wheel_calibration LOGILUX_UI_OUT="$PWD/target/wheel-calibration-x11" python3 tests/native_ui.py < tests/wheel_calibration_ui.jsonl
QA_MODE=wheel_calibration LOGILUX_UI_BACKEND=wayland LOGILUX_UI_OUT="$PWD/target/wheel-calibration-wayland" python3 tests/native_ui.py < tests/wheel_calibration_ui.jsonl
QA_MODE=wheel_combined_pedals LOGILUX_UI_OUT="$PWD/target/wheel-combined-pedals-x11" python3 tests/native_ui.py < tests/wheel_combined_pedals_ui.jsonl
QA_MODE=wheel_combined_pedals LOGILUX_UI_BACKEND=wayland LOGILUX_UI_OUT="$PWD/target/wheel-combined-pedals-wayland" python3 tests/native_ui.py < tests/wheel_combined_pedals_ui.jsonl
QA_MODE=wheel_lighting LOGILUX_UI_OUT="$PWD/target/wheel-lighting-x11" python3 tests/native_ui.py < tests/wheel_lighting_ui.jsonl
QA_MODE=wheel_lighting LOGILUX_UI_BACKEND=wayland LOGILUX_UI_OUT="$PWD/target/wheel-lighting-wayland" python3 tests/native_ui.py < tests/wheel_lighting_ui.jsonl
QA_MODE=wheel_rgb_slot LOGILUX_UI_OUT="$PWD/target/wheel-rgb-slot-x11" python3 tests/native_ui.py < tests/wheel_rgb_slot_ui.jsonl
QA_MODE=wheel_rgb_slot LOGILUX_UI_BACKEND=wayland LOGILUX_UI_OUT="$PWD/target/wheel-rgb-slot-wayland" python3 tests/native_ui.py < tests/wheel_rgb_slot_ui.jsonl
QA_MODE=wheel_pedal_curve LOGILUX_UI_OUT="$PWD/target/wheel-pedal-curve-x11" python3 tests/native_ui.py < tests/wheel_pedal_curve_ui.jsonl
QA_MODE=wheel_pedal_curve LOGILUX_UI_BACKEND=wayland LOGILUX_UI_OUT="$PWD/target/wheel-pedal-curve-wayland" python3 tests/native_ui.py < tests/wheel_pedal_curve_ui.jsonl
QA_MODE=wheel_accessory LOGILUX_UI_OUT="$PWD/target/wheel-accessory-x11" python3 tests/native_ui.py < tests/wheel_accessory_ui.jsonl
QA_MODE=wheel_accessory LOGILUX_UI_BACKEND=wayland LOGILUX_UI_OUT="$PWD/target/wheel-accessory-wayland" python3 tests/native_ui.py < tests/wheel_accessory_ui.jsonl
```

The Rust tests use synthetic sysfs trees and a private service socket. The
desktop tests use synthetic device snapshots. For physical acceptance,
record the USB ID, bound driver and range shown under **Device**, then check
that a detached wheel stops reporting its previous range. See the [driver
evidence](docs/research/2026-12-11-linux-wheel-readback.md).

### GNOME Wayland application profiles

```sh
cargo test --locked --lib application_focus
cargo build --release --locked --bin logilux --bin logilux-audio
QA_MODE=gnome_setup LOGILUX_UI_BACKEND=wayland LOGILUX_UI_OUT="$PWD/target/gnome-setup" python3 tests/native_ui.py < tests/gnome_setup_ui.jsonl
```

For the compositor test, build the private image with Podman. Set
`binary_dir` to an absolute directory containing the matching Logilux
executables built for Ubuntu 24.04 or older.

```sh
podman build -t logilux-gnome-qa -f tests/containers/gnome-foreground.Containerfile .
mkdir -p target/gnome-focus
podman run --rm --network=none --userns=keep-id --tmpfs /tmp/.X11-unix:rw,mode=1777 \
  -v "$PWD:/source:ro" -v "$binary_dir:/binary:ro" -v "$PWD/target/gnome-focus:/out" \
  logilux-gnome-qa python3 /source/tests/application_profiles_gnome.py --binary /binary/logilux --out /out
```

Use `--build-arg BASE=26.04` to build the newer GNOME runtime. The case uses
owned buses, temporary home and runtime directories, and a private Xwayland
socket mount. See the [acceptance note](docs/research/2026-12-11-gnome-foreground.md).

### G522 addressed Centurion fixture

Use `cargo test --locked --workspace` for byte framing and USB interface
selection. To exercise the generated native battery read and refresh, run
`QA_MODE=g522_battery python3 tests/native_ui.py < tests/g522_battery_ui.jsonl`.
Repeat with `LOGILUX_UI_BACKEND=wayland` for the native Wayland path. The
G522 sidetone workflow is `QA_MODE=g522_sidetone python3 tests/native_ui.py < tests/g522_sidetone_ui.jsonl` and also applies and rereads a generated saved profile. These fixtures use generated USB ancestry and IPC responses and issue no physical hardware writes. The wired G522 label and direct-device EQ display can be exercised with `QA_MODE=g522_presets QA_G522_WIRED=1 python3 tests/native_ui.py < tests/g522_wired_ui.jsonl` on either backend. The Rust addressed transport tests verify the actual command framing and readbacks. Use `QA_MODE=g522_lighting python3 tests/native_ui.py < tests/g522_lighting_ui.jsonl` for the synthetic lighting read, save and Apply workflow. Set `QA_G522_WIRED=1` to exercise the wired identity. The `QA_MODE=g522_animated_lighting python3 tests/native_ui.py < tests/g522_animated_lighting_ui.jsonl` workflow exercises the animated effect parameters and three synthetic writes. Run `QA_MODE=g522_signature_lighting python3 tests/native_ui.py < tests/g522_signature_lighting_ui.jsonl` for two-color Signature readback and set `QA_G522_LIGHTING_MISSING=1` with `tests/g522_signature_lighting_missing_ui.jsonl` to verify removal of a saved override after the cluster is unavailable.
