# Character voice acceptance — 2026-12-08

## Standalone DSP boundary

The requested character processor has Off, Giant(-7 semitones), Chipmunk(+7),
Robot(70 Hz ring modulation with retained carrier) and Radio(two-pole300 Hz
high-pass/two-pole3200 Hz low-pass plus saturation). Pitch uses pinned MIT
[pitch_shift 2.1.0](https://docs.rs/pitch_shift/2.1.0/); the presets use original Logilux effects. This section verifies the standalone processor; live
integration, persistence and UI acceptance must follow before availability claims.

Eight tests cover exact Off bits (including signed zero/headroom), silence,
finite bounded enabled output, pitch ratio within2%, same length, arbitrary-read
agreement, Robot sidebands, Radio band attenuation and invalid-input transactional
history. A sparse impulse after silence exposed invalid PCM in headless builds.

## Numeric dependency correction

Desktop builds inherited standard floating-point methods through dependency
features. A headless build instead selected approximate micromath phase math:
an independent zero-complex-bin probe returned a tiny magnitude and NaN phase,
poisoning the later pitch stream. The app now explicitly enables num-complex/std
in every build. The same probe returns(0,0), and the sparse-transient regression
passes in normal and optimized headless builds. Invalid values are not masked.
Headless DSP must remain an explicit CI gate, alongside desktop validation.

## Optimized adapter measurement

The actual application adapter processed 2 seconds of mono 48k/220 Hz synthetic PCM
in approximately17/18 ms for Giant/Chipmunk,0.8 ms for Robot and 1.2 ms for Radio on
this development host. Off took30 microseconds. The steady shifted tone measured
147/330 positive crossings per second, consistent with 146.83/329.63 Hz targets.
These are local CPU/algorithm measurements, not end-to-end microphone latency or
speech quality evidence.

The pitch adapter queues128 samples in addition to the library's896-sample
algorithmic latency: nominal1024 samples/21.33 ms. With an isolated impulse after
silence, Giant/Chipmunk peak offsets were1079/1033 samples (22.5/21.5 ms), with
energy above1e-5 through 1866/1887 samples. Spectral processing spreads transients;
these peaks are not a universal delay guarantee. Robot adds no block buffering;
Radio's measured peak offset was1 sample with a decaying filter tail.

Finite streams can feed silence to drain buffered pitch/tail data. An explicit
live Stop remains immediate and does not continue capturing to drain effects.
Existing cleanup/server/device latency is additional. Off adds no stage delay.

## Current validation

All eight character tests pass in desktop, headless and optimized headless builds.
The full Rust suite and strict Clippy pass. Dependency notices cover 399 resolved
crates, including all four newly resolved packages. The live chain and UI have
not yet been wired at this checkpoint.

## Live-chain and persistence boundary

The full VoiceStream now applies character processing after either existing
cleanup path, unless global bypass is enabled. A 220 Hz tone shifts to the
expected Giant range through both paths with arbitrary reads and unchanged PCM
length. Global bypass retains exact bytes, including signed zero and headroom.

The typed character choice defaults Off and is omitted from default JSON. Real
SQLite save/reopen/export/import and two real private service lifetimes preserve
the choice, including duplication and import through IPC. Unknown character
values reject without changing existing saved profiles. Schema/database 5 and
IPC 6 prevent older writers dropping the setting; only existing generic version
guards changed, with no new compatibility migration machinery. The near-limit
legacy profile round trips continue to pass.

Two recorded save-boundary minors were also reproduced and corrected: duplicate
saved IDs no longer confirm/adopt an altered body, and wrong successful response
variants release switch/copy waiting state as an error without exporting unrelated
data or claiming save success. Four focused regressions pass after observed RED.

273 full-feature/209 headless Rust tests and 28 optimized character/HP/limiter
checks pass. Native fixtures are updated to the current wire version. Character
UI and actual virtual microphone signal acceptance remain the next tasks.

## Native controls

Character is a third Microphone panel beside Equalizer and Signal cleanup. Off
is explicit/default. Preset cards change only the draft; the global Processing
bypass remains in place. A controller test verifies save/restart state while
preserving all other cleanup fields and bypass. No automatic apply/capture.

The 49-command isolated native sequence selects every preset, saves Off back to
its omitted representation, verifies stored settings/unchanged cleanup, captures
both 1280x800/940x640, starts explicitly, saves live changes, and restarts/stops
explicitly. Exactly5 profile saves,3 starts and 3 stops; no hardware Apply or macro
playback. All profile-switch69/macro56/recovery40 sequences pass on current IPC 6.
Primary Start and global Stop use inspected coordinates; Restart uses the exact
button word because OCR truncated its suffix. Assertions retain exact request
counts, saved payload and final Stopped status.

The latency note was moved above compact cards so it remains visible at minimum
size. Screenshots are synthetic. Actual PipeWire routing acceptance follows.
Rust CI also exercises headless and optimized headless character processing;
Ubuntu 24 build caching is separate from the Ubuntu 22 release baseline and retains
successful compilation before GUI checks. Cache hits never skip acceptance.

## Actual PipeWire output

The opt-in route check now runs Off and Giant through a private synthetic null
sink and the actual virtual microphone. Each capture contains192000 bytes
(48000 mono float frames). Off's1kHz bin magnitude was0.40000. Giant's expected
667.42 Hz bin magnitude was0.24201 while the original1kHz bin was0.00042. Both
captures were finite/bounded; Stop removed the exported source and FIFO, and the
default microphone stayed unchanged. This establishes synthetic route behavior,
not physical microphone speech-quality acceptance.

```sh
cargo test --release --locked --test voice_route synthetic_pcm_reaches -- --ignored --nocapture --test-threads=1
```

The other opt-in crash/restart and profile-deletion lifecycle checks remain part
of final acceptance. The tests capture only their explicitly selected synthetic
monitor and processed virtual output. No physical input is recorded.

## Integrated0.8.0 acceptance

274 full-feature and 209 headless Rust tests pass.28 optimized character/HP/limiter
checks and 10 optimized headless character tests pass; strict Clippy/fmt pass.
All 3 opt-in PipeWire lifecycle checks pass, including daemon crash/recovery and
profile-deletion stop. The 0.8.0 route captures again confirm Off 1kHz and Giant
667.42 Hz (shifted magnitude0.25387 versus0.00045 at 1kHz), cleanup and unchanged
input. Values vary slightly with captured phase; the spectral ratio assertions
use measured audio rather than fixture statuses.

The full native matrix passes221 commands and 80 fresh screenshots across current
pages, error/disconnect/long-name states and both window sizes. The 49-command
character flow passes again with the 0.8.0 binary. Versioned screenshots are
refreshed. Earlier69/56/40 profile/macro/recovery sequences passed current code
and IPC 6. All UI inventory is synthetic; no physical input or setters are used.

The actual published0.7.0 daemon was also run against a stopped, private schema 5
state containing ordinary and Giant profiles. It refused the newer database;
SQL rows and schema version stayed unchanged. This tests old-writer protection
without opening or changing personal state. Packaging contracts, Actionlint,
Python syntax and 399-crate notice regeneration pass. Final independent review,
GitHub CI and public release-asset verification remain before publication.

## Final review corrections

Independent review found factory preset destinations stayed on Character, hiding
the requested row, and duplicate macro IDs could incorrectly clear the dirty
draft. Both regressions were observed failing before the fix. Navigation now
opens the Equalizer preset list from Character; macro acknowledgements require
exactly one matching ID and the exact submitted body/next revision, in either
record order. The 49-command native character flow now also returns through
Ctrl K to Broadcaster 1 and verifies its visible equalizer without extra writes.
The full suite passes 276 tests; strict Clippy/fmt and the release build pass.
No further review round was needed after the single tested fix pass.

## Restart continuity audit

A separate private-daemon check confirmed Stop/Start assigns a new virtual-source
identity. A synthetic-only consumer with PipeWire no-fallback/no-reconnect
properties exits when its old source is removed, and cannot follow the new name.
The default source stayed unchanged and all owned test resources were removed.
This does not characterize every calling app's policy; 0.8 documents that callers
may need to reselect the input after Restart. Preserving an existing consumer
connection is the next audio-lifecycle quality task, not a completed claim.

## Cross-distribution native selector correction

Ubuntu CI's OCR read the Off label as lowercase “off” while this host retained
“Off”. The character selector now explicitly allows case folding for that one
exact word; other selectors retain their existing case-sensitive behavior.
A focused regression rejects “offset” and still requires the default exact case.
Three helper tests pass after observed RED; the 49-command native flow passes
again with unchanged exact saved-payload and operation-count assertions.

## Published package acceptance

[0.8.0](https://github.com/jonasthim/logilux/releases/tag/v0.8.0) is a public
prerelease at merge/tag `887c9c34ea8a378d431b3f4a3613b613f48609b6`. PR CI
48061894867/48061884168, package check48061894754, main CI48062933108 and release
48062951524 pass. All nine downloaded assets match manifest checksums and GitHub
digests/sizes. Portable source and authored notes match the frozen commit; the
AUR recipe embeds the correct portable checksum. The downloaded AppImage runs
help and passes the49-command character native flow with no fixture errors,
5Save/3Start/3Stop and no hardware apply/macro playback. Feature branches are
deleted. The overall1.0 quality goal continues in the microphone-continuity cycle.
