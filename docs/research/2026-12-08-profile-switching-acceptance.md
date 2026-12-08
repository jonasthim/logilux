# Profile-switch editing acceptance

The 0.6.1 desktop replaces the dirty-profile warning with a native confirmation
flow. Save and switch sends the current profile with its expected revision and
waits for the matching successful snapshot response. It selects only the editor;
Make active and hardware Apply remain separate actions.

## Verification

- Ten focused desktop regressions cover keep/discard, clean/same/missing targets,
  save acknowledgement, validation/worker failures, conflicts and retry, edits
  arriving during save, unrelated responses and deleted destinations.
- The full Rust suite and strict Clippy are run alongside formatting and an
  optimized build. Existing optimized high-pass/limiter fixtures remain required.
- The 55-command synthetic native sequence exercises title/sidebar profile
  editing, both window sizes, Escape, Enter with safe initial focus, backdrop
  dismissal, guarded Ctrl S/Ctrl K, successful save, failed save/retry and discard.
  The fixture verifies saved names, exactly three SaveProfile requests and zero
  SelectProfile, ApplyDevice or StartMicrophone requests.
- GUI QA initially exposed focus being surrendered by the opening pointer event
  across egui layout passes. Focus assignment now waits for a visible enabled
  button and completion of that click. The same native sequence failed before
  the fix and passed afterward.
- Native fixture saves preserve other profiles. All inventory, profiles and
  responses are synthetic, in a private temporary state directory and Xvfb.
  No physical input, hardware settings or private profiles are accessed.

![Profile switching, 1280x800](../images/v0.6.1/profile-switch.png)

![Profile switching, 940x640](../images/v0.6.1/profile-switch-940.png)

The native harness waits up to 15 seconds for the actual window instead of
assuming two seconds is enough on every CI runner. Process exits/timeouts include
its log, and CI retains synthetic screenshots and logs on failure.

## Service fixture isolation

CI exposed existing intermittent bind/rebind failures when the six socket-service
fixtures ran concurrently. Other fixtures launch `pactl`; forked children can
retain a different fixture's listener and advisory-lock descriptors until exec.
An isolated fork/pipe experiment reproduced both lock contention and apparently
live sockets after the original owner closed its descriptors. The conditions
ended when the child exited, consistent with [Linux flock descriptor semantics](https://man7.org/linux/man-pages/man2/flock.2.html).

The service integration fixtures now share a test-only mutex, so a fixture's
listener/lock lifecycle cannot overlap another fixture's subprocess spawn.
The duplicate-instance, permissions, stale-socket and restart assertions are
retained. Production instance-lock and socket checks remain unchanged.

## Reproduce

Install the native QA dependencies described in CONTRIBUTING.md, then run:

```sh
cargo build --release --locked --all-features
python3 tests/profile_switch_ui.py
LOGILUX_UI_OUT="$PWD/target/profile-switch-ui" python3 tests/native_ui.py < target/profile-switch-ui/commands.jsonl
```

The Rust CI workflow runs this sequence with distro-provided Tesseract English
models. The release workflow separately validates installed packages and the
AppImage with synthetic device/microphone pages on Ubuntu, Fedora and Arch.

Profile schema4, IPC5, hardware support and DSP equivalence boundaries are
unchanged. This increment adds no automatic application switching, device
activation or physical control verification.
