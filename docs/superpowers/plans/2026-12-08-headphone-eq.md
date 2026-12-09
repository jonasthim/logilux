# Headphone playback EQ implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans.

**Goal:** Connect the existing ten-band Rust headphone EQ to playback, with draggable bands and inline presets under Headphones.

**Architecture:** An owned PipeWire-Pulse pipe sink feeds a bounded stereo Rust processor, then a playback child pinned to the selected output object. Service requests use saved profile revisions; UI controls and native fixtures keep hardware Apply distinct from software processing.

**Tech Stack:** Rust/std/libc, existing dsp::Equalizer, egui, PipeWire-Pulse module-pipe-sink, native Rust logilux-audio playback helper, existing Python native QA.

**Spec:** docs/superpowers/specs/2026-12-08-headphone-eq-design.md. The full design's builder check produced one crash-cleanup question; next-start orphan recovery is the documented choice. Standing autonomous-work authorization covers routine implementation choices.

## Global constraints

- 48kHz F32LE stereo; gains±12dB; processing blocks≤64KiB and partial-frame tail≤7bytes; finite validation before DSP mutation.
- Startup has an overall5s deadline shared by factory stages. After Stop dispatch, blocked playback worker cleanup≤1s; overall serialized service RPC/Stop latency is a separate1.0 audit.
- One stable virtual sink through successful gain updates; selected output pinned to current PipeWire object.serial with no reconnect/fallback; reject Logilux exports as targets.
- No automatic default-audio changes, application rerouting, physical capture/output in automated QA, recording, surround, new presets or claimed hardware/vendor equivalence.
- Graceful failure/Stop removes child/FIFO/export. SIGKILL stops the playback child; silent export/FIFO may persist until state-scoped next-start orphan recovery. No separate supervisor.
- Candidate0.9.0, IPC9, profile schema5. No migrations. Existing installed microphone stream remains untouched. Preview's planned version/IPC is renumbered only when resumed.
- Keep docs/screenshots current. Use a named branch in this checkout; final fresh review, CI, merge/branch cleanup and all-nine-asset acceptance remain required.

## Review focus

- Duplicate/replaced output names must not redirect playback to a different object or the system default.
- Blocked FIFO/output, target loss and Stop/update races must not leak children, modules or stale acknowledgements.
- Stale profile revisions, other-window edits and failed updates must not falsely label new settings active.
- Real graph dragging at both window sizes must alter exactly the intended saved gains and preserve numeric/keyboard editing.
- A virtual playback export must not become its own target, remove another state instance's module, alter a microphone job or touch real audio defaults during QA.

## Task 1: Bounded stereo processor

Files: src/lib.rs, new src/playback.rs, src/playback/processor.rs, tests/playback_processor.rs.

Interfaces: StereoEqStream::new(gains:[f32;10])->Result<Self>; process_pcm(&mut self,bytes:&[u8])->Result<Vec<u8>>; update(&mut self,gains:[f32;10])->Result<()>. Reuse Equalizer::new/process/set_bypass. Keep at most current/fading processors and one coalesced pending update; smooth transition20ms.

- [x] Write tests for Flat bit preservation, stereo tone response, irregular byte boundaries, invalid finite/length/gain rejection and unchanged state after a rejected call, bounded tails and gain transitions. Observe RED with cargo test --no-default-features --test playback_processor.
- [x] Implement the byte adapter and smooth/coalesced gain updates; do not change existing microphone DSP behavior.
- [x] Run targeted tests GREEN, fmt/headless checks; document the processor evidence and commit.

## Task 2: Owned output route and synthetic graph

Files: new src/playback/route.rs, src/playback/target.rs, tests/playback_route.rs and tests/private_audio.py; src/audio.rs only for bounded/cancellable pactl helpers if needed.

Interfaces: PlaybackOwner{profile_id:Uuid,device_id:String,revision:u64}; PlaybackStatus with phase, owner, exported sink, selected target identity, frames/peak/error; PlaybackJob::start(root:&Path,target_name:&str,gains:[f32;10],owner:PlaybackOwner)->Result<Self>; update(gains,revision)->Result<()>; status/stop/recover_orphans. Match the spec's worker/deadline/ownership bounds.

- [x] Add failing scripted tests for failed creation, malformed inventory, stale/replaced serial, blocked I/O, Stop races, repeated Stop, update rejection/ack and instance-scoped cleanup.
- [x] Confirm PipeWire no-fallback stream properties from primary docs; implement fresh target resolution, FIFO/export/child ownership, cancellation/deadlines, stable export and orphan recovery. Reject Logilux-owned sinks; ordinary explicitly selected virtual outputs may be supported without special QA escapes.
- [x] Build opt-in private PipeWire/Pulse/WirePlumber test graph with hardware monitors disabled and private runtime/config/state/DBus. Run the integration body in an owned child with that environment, never mutate process-global environment in parallel Rust tests. Assert no physical nodes before streaming.
- [x] Observe actual generated stereo tone at owned output monitors, Flat and gain changes, stable export through Update, target removal with an alternate owned sink (no fallback), Stop/crash/orphan cleanup and unchanged real defaults. Record exact server versions; no physical acceptance claim.
- [x] Run targeted/headless checks GREEN, update evidence/docs and commit.

## Task 3: Saved-revision service contract

Files: src/protocol.rs, src/service.rs, src/client.rs as needed, service tests and all private IPC fixtures. Bump Cargo.toml/lock0.9.0 and IPC9 together; schema5 unchanged.

Interfaces: Snapshot.playback; StartPlaybackEq{sink,profile_id,device_id,expected_revision}; UpdatePlaybackEq{profile_id,device_id,expected_revision}; StopPlaybackEq. Controller fetches saved eq, default Flat when the saved device entry is absent; revision mismatch fails before route mutation. Update requires the running owner; another owner/target requires Stop first.

- [x] Reproduce stale revision, deleted owner, different-owner update, independent mic job and failed Start/Update recovery in service tests before implementation.
- [x] Add explicit handlers, startup orphan recovery and profile-deletion cleanup; no automatic start or replacement on profile selection. Snapshot reports the acknowledged running revision, never merely the submitted one. Use a typed Playback response for Start/Update/Stop acknowledgements so unrelated inventory work does not consume their reply budget. Include playback activity in bootstrap service inspection and atomic idle shutdown.
- [x] Update fixtures/version contracts together after completed0.8.4 acceptance. Run full/headless/voice regression checks, document and commit.

## Task 4: Headphones interaction and setup

Files: src/desktop/headphones.rs, graphs.rs, shell.rs, presentation.rs, settings.rs, mod.rs and focused new playback UI helper/tests. Centralize the existing three software EQ presets for both entry points.

- [x] Add failing App/native interactions for draggable fixed-frequency handles at1280/940, exact preset persistence, dirty/saved/running revision separation, output selection, Start/Update/Stop and failure/retry. All automation stays on private Xvfb/Weston/fake IPC.
- [x] Put playback EQ inside Headphones with inline Flat/Bass lift/Voice clarity and numeric controls. Existing SoftwareEq entry points for headsets open this mode; prevent applying playback presets to microphone-only owners. Keep compatible audio-owner routing sensible.
- [x] Add saved-revision controls, active header Stop, status/error and output-selection instructions. Existing hardware Apply proof must be labelled as read proof; persistent last hardware Apply details are a small separate display, not a claim that the current draft/revision was applied. Do not retry physical setters.
- [x] Document KDE virtual-device visibility and app backend enumeration. Remove unused duplicate live_camera/live_headset caches if still unreferenced; no implementation-mirroring tests for that cleanup.
- [x] Pass X11/Wayland native flows, meaningful profile/RPC assertions, refresh synthetic screenshots and docs, commit.

## Task 5: Integrated delivery

- [x] Add serial/channel/end-point route proofs and bounded no-read-before-ready PCM admission components. Thirteen regressions plus correct/cross-wired native graph replay pass; this is not native-helper integration. See [component acceptance](../../research/2026-12-09-playback-route-proof.md).
- [x] Implement the standalone native playback helper and pass raw PCM/route/EOF cases on older and current private servers. [Acceptance](../../research/2026-12-09-native-playback-helper-acceptance.md); this checkpoint preceded application integration.
- [x] Connect native playback to the app with versioned readiness and explicit library helper configuration; include both binaries in package/installer payloads. [Integration evidence](../../research/2026-12-09-native-playback-integration-acceptance.md); this checkpoint preceded the final installed-artifact and older-stack microphone checks below.
- [x] Implement native capture helper with incoming-route proof and bounded mono PCM; pass mono/stereo/monitor, source replacement and backpressure on both stacks. [Acceptance](../../research/2026-12-09-native-capture-helper-acceptance.md); this checkpoint preceded VoiceJob integration.
- [x] Connect VoiceJob Start/Restart with managed creator lifetime, exact READY parsing, shared deadlines and stable export; pass modern15 audio cases. [Acceptance](../../research/2026-12-09-native-voice-integration-acceptance.md). The older virtual-export idle/cleanup failures observed at this checkpoint motivated native source replacement below.
- [x] Implement the standalone owned native source with bounded independent input admission; verify idle operation, recorded mono delivery, attach/detach and terminal removal on both stacks. [Helper acceptance](../../research/2026-12-09-native-source-helper-acceptance.md); this checkpoint preceded application integration.
- [x] Connect the owned native source to VoiceJob; verify no-consumer operation, stable client attachment through Restart, scoped crash/Stop removal and exact legacy module recovery. Current/older application17 cases pass; [acceptance](../../research/2026-12-09-native-voice-source-integration-acceptance.md).
- [x] Revalidate corrected transport delivery after the forced-quantum fix: both audio stacks, actual packaged binaries, four-distro CI and public assets pass. [Published acceptance](../../research/2026-12-09-0.9.0-release-acceptance.md); the earlier local candidate remains historical.
- [x] Run 503 full/379 headless tests, fmt/strict Clippy, optimized28 DSP, application17 on each audio stack, native graph85/modes10 on X11/Wayland, actual four-distro package checks and Actionlint; update parity/progress and authored0.9.0 notes.
- [x] One fresh whole-branch review of914a2ea..1e702fa: no Critical/Important findings; the Minor stale-status documentation correction is applied. Explicit declined-scope rulings are recorded in [delivery acceptance](../../research/2026-12-09-headphones-delivery-acceptance.md); no repeated review.
- [x] Push/CI/package acceptance, merge/delete branch, publish and verify all nine artifacts/frozen source/authored notes plus actual downloaded AppImage synthetic acceptance. Stable 0.9.0 is frozen at c66f200; AUR registry job skipped, recipe verified.
- [x] Archive this plan's ledger before deleting only its owned scratch. Continue the recorded hardware Apply/Stop-latency audits and preserved preview work; no premature1.0 claim.
