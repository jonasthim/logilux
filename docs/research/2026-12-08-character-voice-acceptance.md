# Character voice acceptance — 2026-12-08

## Standalone DSP boundary

The requested character processor has Off, Giant(-7 semitones), Chipmunk(+7),
Robot(70 Hz ring modulation with retained carrier) and Radio(two-pole300 Hz
high-pass/two-pole3200 Hz low-pass plus saturation). Pitch uses pinned MIT
[pitch_shift2.1.0](https://docs.rs/pitch_shift/2.1.0/); effects are not vendor or
person-identity models. This section verifies the standalone processor; live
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

The actual application adapter processed2 seconds of mono48k/220Hz synthetic PCM
in approximately17/18 ms for Giant/Chipmunk,0.8 ms for Robot and1.2 ms for Radio on
this development host. Off took30 microseconds. The steady shifted tone measured
147/330 positive crossings per second, consistent with146.83/329.63Hz targets.
These are local CPU/algorithm measurements, not end-to-end microphone latency or
speech quality evidence.

The pitch adapter queues128 samples in addition to the library's896-sample
algorithmic latency: nominal1024 samples/21.33ms. With an isolated impulse after
silence, Giant/Chipmunk peak offsets were1079/1033 samples (22.5/21.5ms), with
energy above1e-5 through1866/1887 samples. Spectral processing spreads transients;
these peaks are not a universal delay guarantee. Robot adds no block buffering;
Radio's measured peak offset was1 sample with a decaying filter tail.

Finite streams can feed silence to drain buffered pitch/tail data. An explicit
live Stop remains immediate and does not continue capturing to drain effects.
Existing cleanup/server/device latency is additional. Off adds no stage delay.

## Current validation

All eight character tests pass in desktop, headless and optimized headless builds.
The full Rust suite and strict Clippy pass. Dependency notices cover399 resolved
crates, including all four newly resolved packages. The live chain and UI have
not yet been wired at this checkpoint.

## Live-chain and persistence boundary

The full VoiceStream now applies character processing after either existing
cleanup path, unless global bypass is enabled. A 220Hz tone shifts to the
expected Giant range through both paths with arbitrary reads and unchanged PCM
length. Global bypass retains exact bytes, including signed zero and headroom.

The typed character choice defaults Off and is omitted from default JSON. Real
SQLite save/reopen/export/import and two real private service lifetimes preserve
the choice, including duplication and import through IPC. Unknown character
values reject without changing existing saved profiles. Schema/database5 and
IPC6 prevent older writers dropping the setting; only existing generic version
guards changed, with no new compatibility migration machinery. The near-limit
legacy profile round trips continue to pass.

Two recorded save-boundary minors were also reproduced and corrected: duplicate
saved IDs no longer confirm/adopt an altered body, and wrong successful response
variants release switch/copy waiting state as an error without exporting unrelated
data or claiming save success. Four focused regressions pass after observed RED.

273 full-feature/209 headless Rust tests and28 optimized character/HP/limiter
checks pass. Native fixtures are updated to the current wire version. Character
UI and actual virtual microphone signal acceptance remain the next tasks.

## Native controls

Character is a third Microphone panel beside Equalizer and Signal cleanup. Off
is explicit/default. Preset cards change only the draft; the global Processing
bypass remains in place. A controller test verifies save/restart state while
preserving all other cleanup fields and bypass. No automatic apply/capture.

The46-command isolated native sequence selects every preset, saves Off back to
its omitted representation, verifies stored settings/unchanged cleanup, captures
both1280x800/940x640, starts explicitly, saves live changes, and restarts/stops
explicitly. Exactly5 profile saves,3 starts and3 stops; no hardware Apply or macro
playback. All profile-switch69/macro56/recovery40 sequences pass on current IPC6.
Primary Start and global Stop use inspected coordinates; Restart uses the exact
button word because OCR truncated its suffix. Assertions retain exact request
counts, saved payload and final Stopped status.

The latency note was moved above compact cards so it remains visible at minimum
size. Screenshots are synthetic. Actual PipeWire routing acceptance follows.
Rust CI also exercises headless and optimized headless character processing;
Ubuntu24 build caching is separate from the Ubuntu22 release baseline and retains
successful compilation before GUI checks. Cache hits never skip acceptance.
