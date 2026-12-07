# G HUB Linux

A native Rust desktop application and user-session device service for Linux. This is an unofficial implementation, built from original Rust code, Linux interfaces and source-grounded protocol research. It is not affiliated with Logitech. **Full G HUB parity is still in development.** See [the feature ledger](docs/parity.md) for precise support and validation limits.

The current application provides profile duplication and a global persistent override, JSON import/export, a macro editor and cancellable key-code playback, Linux audio output volume, an independent live Rust microphone processor, PRO X 2 LIGHTSPEED controls, and StreamCam image controls. The 150-model catalogue identifies devices and their vendor-defined capabilities; identification does not imply configuration support.

## Build and launch

From a release archive, run `bin/ghub-linux` directly or `sh scripts/install-user.sh`; the archive includes the prebuilt binary and corresponding project source.

Rust 1.95 or newer, a C compiler and Linux desktop graphics libraries are required. The resolved dependencies are pinned in Cargo.lock. Building downloads crates when they are not cached.

```sh
cargo build --release --locked --all-features
./target/release/ghub-linux
```

This produces a native egui window for X11 or Wayland. The GUI starts its private Rust device service automatically. Audio volume/inventory uses `pactl` from PulseAudio or the PipeWire PulseAudio compatibility service. Camera controls use native V4L2 ioctls; headset controls use native hidraw. The GUI and service run as your normal user.

For user installation after building:

```sh
sh scripts/install-user.sh
~/.local/bin/ghub-linux
```

Use `--prefix /absolute/path` and `--binary /absolute/path/ghub-linux` for an isolated installation. Installation writes the binary, desktop entry, original icon and an optional user service unit. It does not enable a service, change device permissions or apply settings. Standard `~/.local` installations can optionally use `ghub-linux stop` followed by `systemctl --user enable --now ghub-linux.service`; the service is otherwise started on demand. Custom prefixes need their unit added to the user's systemd search path if desired.

```sh
# Close the GUI, then stop background playback/service before uninstalling.
ghub-linux stop
# Also disable the unit if you enabled it.
systemctl --user disable --now ghub-linux.service
sh scripts/install-user.sh --uninstall
```

The release binary is built for this Linux x86-64 host, dynamically linked to system libraries; it is not a universal AppImage. Use `ldd target/release/ghub-linux` to inspect runtime dependencies on another distribution. No installer, JavaScript bundle, encrypted capsule or vendor artwork is shipped.

## Use

Create a Desktop profile, choose your device, then read live settings. Edits remain in a draft until **Save profile**; **Apply to device** is a separate, explicit hardware operation. Hardware values shown after a read are last readings and do not continuously track the device.

PRO X 2 supports battery, sidetone, sleep timer and five-band onboard EQ. Applying EQ preserves the device's frequency/Q descriptors, writes active parameters and checks their getter response. Flash persistence is not implemented. Setter paths have protocol tests, but physical setting changes and acoustic equivalence have not been validated on this host.

StreamCam exposes actual kernel-reported control ranges and available menu items. Manual controls remain inactive while their automatic mode is enabled. Change automatic mode, save/apply and read again before editing those manual controls. Reading camera controls does not capture video. Preview, HDR and stabilization are not implemented.

Macros use Linux key codes. Save before playing, then use Stop to cancel. Playback needs access to `/dev/uinput`; a virtual keyboard is retained by the service between successful runs, with a cancellable startup grace period. Physical recording, physical button triggers, while-held playback and text/layout conversion remain unfinished. Tests use fake event sinks; actual desktop input injection has not been exercised. Device permission failures appear in diagnostics. This application does not install broad permission rules automatically.

## Live microphone processing

In the headset Acoustics page, expand Microphone processing, set high-pass (20–400 Hz), EQ, noise-gate and compressor parameters, and Save profile. Choose a microphone and press Start microphone processing. Select **G HUB Linux Microphone** as the input in your calling/recording app. Stop removes the virtual source; the existing default input is preserved. Save and restart processing to apply edited settings. This requires PipeWire, pw-cat and the PulseAudio compatibility server/module-pipe-source.

This path processes actual PCM in Rust. It is not yet a Blue VO!CE or DTS-equivalent implementation. The first-order high-pass matches every captured native sample bit for fresh 48 kHz/stereo/60 Hz synthetic fixtures. It defaults off for existing profiles. Other cutoffs/channels follow recovered source; runtime smoothing and the remaining vendor chain are not yet matched. [Measurement details](docs/research/2026-12-07-native-dsp-reference.md). Playback spatial audio is separate unfinished work.

When upgrading from0.1.0 or0.2.0, close its GUI, run the new binary's `stop` command, then open the new GUI. The client protects new voice settings from older background-service writers. Opening state in0.3.0 upgrades its database to version2; profile exports use schema2. Older builds refuse these files instead of discarding high-pass settings. Legacy schema1 profiles still import, with the filter disabled at60Hz. Back up the entire stopped state directory before upgrading if you need to return to an older build. Only explicit shutdown remains wire-compatible with the old service.

## CLI and diagnostics

```sh
ghub-linux --help
ghub-linux devices
ghub-linux probe        # read-only PRO X 2 interrogation through the service
ghub-linux camera       # read-only controls for the first detected camera
ghub-linux doctor
ghub-linux profiles create Desktop
ghub-linux profiles list
ghub-linux profiles duplicate UUID "Game copy"
ghub-linux profiles persistent UUID
ghub-linux profiles persistent none
ghub-linux profiles status
ghub-linux profiles export UUID > profile.json
ghub-linux profiles import profile.json
ghub-linux macros list
ghub-linux macros run UUID
ghub-linux macros stop
ghub-linux stop
```

Add `--state-dir /absolute/private/directory` to isolate state. Discovery/diagnostics and live reads do not transmit setting changes. Opening a headset for reads still requires hidraw write access to send getter reports. A Windows 11 reference VM runs G HUB2026.8 with matching analyzed artifacts. PRO X2 pages have been inspected through temporary receiver passthrough; the receiver was returned to Linux. Hardware setting changes, firmware and full DSP equivalence still need acceptance.

State defaults to `$XDG_STATE_HOME/ghub-linux`, or `~/.local/state/ghub-linux`. It contains SQLite `profiles.db`, WAL files, the owner-only socket and instance lock. The directory must be owned by you and mode0700. Profiles/macros are limited to 1 MiB per object and 8 MiB aggregate; oversized saves roll back. Updates use optimistic revisions to prevent stale windows overwriting saved work. Export individual profiles for portable backups; for a database backup, stop the service before copying the entire state directory. Uninstall preserves state.

## Verify

```sh
cargo test --locked --all-features
cargo clippy --locked --all-targets --all-features -- -D warnings
cargo fmt --check
```

See [protocol provenance](docs/research/protocols.md), [implementation progress](docs/progress.md) and [third-party notices](THIRD_PARTY_NOTICES.md). GPL-3.0-or-later; see LICENSE.
