# Headphone playback EQ acceptance

## Current boundary

The Rust playback backend now has continuous PCM transfer, explicit lifecycle,
revision tracking and cancellation-safe updates. Six native private-server cases
measure actual processed output and exercise failure/crash recovery. The service
now checks exact saved revisions and has its own [socket/native acceptance](2026-12-09-playback-service-acceptance.md).
Headphones integration remains pending. The development software EQ page now has
a draggable draft graph with [native editor acceptance](2026-12-09-playback-editor-acceptance.md),
but it cannot yet start or update processing. The published0.8.4 UI remains saved-only.
This record does not establish physical output acceptance, repaired onboard EQ or
complete vendor equivalence.

The sections below retain evidence at earlier milestones. The continuous-worker
section records the current backend boundary.

## Stereo processor

Seven tests pass after an initial missing-module RED. The adapter handles48kHz
F32LE stereo in at most64KiB input calls, retaining at most seven partial-frame
bytes. Flat preserves finite sample bits, signed zero and headroom. Non-Flat EQ
reuses the existing Rust Equalizer and bounds processed samples. Tests measure
500Hz gain, relative2kHz response and channel isolation with generated tones.

Arbitrary byte partitioning preserves filter history and exact output. Invalid
complete floats, oversized calls and invalid gain updates reject without consuming
pending bytes or changing processor history.20ms crossfades coalesce pending
requests to the latest valid gains; rejected updates during a fade leave the
valid pending change intact. The largest permitted input block is exercised.

Final processor milestone: targeted7, headless233, strict all-target/all-feature
Clippy and fmt pass. No audio device was opened by these processor tests.

## Output mechanism feasibility

A separate generated-tone probe loaded an owned PipeWire-Pulse module-pipe-sink,
read8192bytes from its0600 FIFO and observed a0.1 peak. It removed its module,
producer process and FIFO, and checked both actual audio defaults unchanged.
There was no physical capture or playback. This verifies only the pipe-sink export
mechanism. The Rust worker, target pinning and actual processed output still need
implementation and private-graph acceptance.

The planned target policy follows the primary
[PipeWire property reference](https://docs.pipewire.org/page_man_pipewire-props_7.html)
and [WirePlumber linking policy](https://pipewire.pages.freedesktop.org/wireplumber/policies/linking.html):
use object.serial and set no-fallback/no-reconnect on the stream. Property names
alone are not proof; synthetic target-loss acceptance remains required.

## Target identity implementation

Seven pure inventory/link tests pass after missing-module and missing-refresh
guard RED cases. The parser bounds inventory size/count, requires an exact sink
name and positive decimal object.serial, rejects duplicate names/indexes/serials
and Logilux playback exports, and permits explicitly selected other virtual
outputs. Refresh rejects a missing, renamed, reindexed or same-name replacement.
Stream properties pin the serial and disable fallback/reconnect/move/default
following. Link readiness also requires the owned node and child PID; unlinked
is pending, another output/owner or duplicate stream is an error.

The feature branch passes240 headless tests, strict Clippy and formatting at
this milestone. These are parser/ownership checks only: no playback child or
route exists yet, and no physical output or automatic fallback was exercised.

## Bounded control-command runner

Four scripted process cases fail without the runner and pass with it: actual
stdout, nonzero exit/output floods, expired/cancelled launch without execution,
an exited parent whose child holds a pipe, and cancellation that kills the owned group and reaps its direct child. Nonblocking bounded stdout/stderr share the caller's deadline.
waitid with WNOWAIT retains the leader PID until group termination is requested;
the caller reaps its direct child. Parent death kills the direct control child. Full329/headless244 tests and strict Clippy/fmt pass.
The runner is not wired to a playback route yet. Crash/export cleanup and actual
synthetic audio still require the remaining Task2 integration.

A private PipeWire1.6.12/WirePlumber0.5.19 graph then linked a silent pw-cat
stream by exact serial, removed that sink and created a same-name replacement.
The original stream never moved to the replacement or alternate sink; private
defaults stayed unchanged. Hardware monitors were disabled, no Device objects
existed, and the owned servers/modules/child/runtime were removed. This is a
property/link feasibility probe, not Rust EQ output acceptance.

Actual inventory exposed a mistaken synthetic field placement: native stream
rows lack application.process.id. It belongs to the client row. A regression
using that real structural boundary failed, then passed after matching the
stream's Pulse client index and native client.id to the client inventory and
checking its server-authenticated pipewire.sec.pid. Raw usernames/hostnames are
not part of committed fixtures. Eight target tests, full330/headless245 and
strict Clippy/fmt pass. The first copied probe wrapper accidentally ran the five
private microphone tests; that run passed but was not counted as target proof.

## Export argument and ownership milestone

A private native probe confirmed that a nonblocking read-only FIFO can be opened
before module-pipe-sink loads. Paths containing spaces, quotes and backslashes
round-trip through Pulse argument encoding. The actual short module inventory
retains module IDs and the full argument string; its JSON form omits IDs on the
probed PipeWire1.6.12 server.

The Rust export planner therefore fingerprints both the module type and exact
private arguments, rather than a remembered module ID or path substring. Four
regressions cover encoding, another state directory, reused IDs, invalid/duplicate
owned IDs and bounded malformed input. They failed before implementation, then
passed; the integrated0.8.4 baseline passes404 full/292 headless tests, strict
Clippy and formatting. This is planning/parser groundwork: filesystem ownership,
module lifecycle and the live Rust playback worker remain unfinished.

## Private resources and recovery records

Four real filesystem tests failed before implementation, then passed. A private,
user-owned state directory and retained exclusive lock prevent competing jobs
from recovering each other's exports. Creation puts an atomic empty owner marker
before its0600 FIFO; a nonblocking read-only descriptor works before a writer.
Dropping resources retains the marker/FIFO until server cleanup is confirmed.

Recovery recognizes only exact playback UUID markers, ignores microphone files,
handles an interrupted marker-only creation, and refuses symlinks, nonempty
markers or replaced FIFO identities. Removal is idempotent and stays within the
locked state directory. Full408/headless296 tests and strict Clippy/fmt pass.
The server unload, deadline and worker integration are still pending; these
filesystem checks alone do not prove crash cleanup or a functional route.

## Server lifecycle and native-format correction

Four scripted server regressions cover exact owned unload, failed/unconfirmed
cleanup retaining records, a lost load acknowledgement recovered by fresh
fingerprint, and deadline/cancellation before mutation. The actual Rust adapter
then loads two private exports, verifies sink/module/path identity, removes one
without unloading the other, drops the other owner and recovers its orphan.
Both private defaults remain unchanged. No PCM or physical device is used.

The first native run failed because the earlier probe's `.strip()` removed a
trailing tab: raw short module inventory has a fourth empty column. The
[PulseAudio formatter](https://github.com/pulseaudio/pulseaudio/blob/master/src/utils/pactl.c)
confirms this. A regression failed before the parser correction, then passed.
Unknown extra fields fail closed; the complete argument fingerprint is preserved.
Initial synthetic rows were corrected to retain the actual empty column.

The committed `tests/private_audio.py` launcher owns the bus and audio servers,
disables hardware monitors, passes environment only to the test process and
checks defaults. The real export/recovery test and all five existing microphone
route cases pass through it. PipeWire1.6.12, WirePlumber0.5.19 and libpulse17.0.0
were observed. Full413/headless301 tests, strict Clippy and fmt pass. Playback
child, PCM worker, stable updates, service and UI integration remain pending.
A separate silent native stream links with latency256/48000 and retains serial
pinning/no fallback after target replacement; this is still feasibility evidence.

## Transfer and playback child ownership

Four real socket-pair regressions fail without the transfer and pass with it:
fragmented stereo arrives byte-exact under Flat, frames are counted only after
the entire processed block is written, blocked input/output returns to
cancellation within the100ms assertion, invalid PCM emits nothing, invalid gains
preserve the current configuration, and closed output rejects pending audio.
The transfer holds at most one8KiB processed block and uses nonblocking I/O with
10ms polling; this is worker groundwork, not an end-to-end Stop latency claim.

Three real child-process regressions verify actual stdin delivery, idempotent
kill/reap, bounded diagnostic-flood failure, and creator-thread death. Linux
PDEATHSIG follows the creating thread even if other threads remain alive; the
factory must therefore spawn playback from the persistent worker thread. Existing
bounded command tests still pass after sharing the process ownership setup.
Full420/headless308 tests, strict Clippy and fmt pass. The route factory/worker
has not yet connected these pieces or provided processed-output acceptance.

## Native route factory

Invalid gains, cancelled startup and expired deadlines reject before allocating
state. The owned factory shares the overall startup deadline and reserves its
last second for rollback. It recovers this state's pending exports, resolves the
selected current serial, creates the export, verifies its sink/module/path and
spawns the pinned playback child with a256-frame latency request. Readiness
requires the actual owned client/stream to link to that exact output.

The native private-server factory check passes: absent output rejects, silent
readiness succeeds, valid/rejected gain edits retain export identity, and a
removed output replaced under the same name invalidates the route. Explicit
cleanup kills/reaps the child, confirms export absence and removes owned records;
repeated close is idempotent. Cleanup completes within the one-second assertion.
Private defaults remain unchanged; no PCM or physical capture/output occurs in
this factory test. Full421/headless309 tests, strict Clippy and fmt pass.

The persistent job worker, update acknowledgement/cancellation, continuous target
monitoring and actual processed consumer output remain Task2 work. Service IPC
and the new Headphones UI are still pending. Calling the factory alone does not
establish continuous playback, full startup-fault acceptance or a UI Stop bound.

## Continuous worker and measured consumer output

The persistent worker creates its own playback child, so it survives the Start
caller's thread exiting. A separate observer checks target/export/client identity
without making routine control queries on the PCM transfer thread. Updates carry
a revision through a bounded queue. Dropped/timed-out waiters retire queued work;
a timeout racing with a completed commit returns the committed result. The
service's SQLite owner/revision check is still required before public use.

A startup timeout regression reproduced a live rendezvous receiver blocking the
join; closing it before teardown fixes that race. Raw PipeWire headers and its
[property reference](https://docs.pipewire.org/page_man_pipewire-props_7.html) identify `object.linger`, correcting the earlier unrecognized
`node.linger` property. Its wire regression failed before correction.

Six opt-in private-server integration cases pass:

- Actual consumer amplitudes for generated stereo 500 Hz / 2 kHz are 0.08000/0.08000
  with Flat, 0.15210/0.04208 with the selected +6/-6 dB bands, then 0.08000/0.08000
  after Flat is restored. Cross-channel tones remain below 0.003. The same export
  index stays live, rejected edits retain the acknowledged revision, Stop yields
  silence, and the synthetic microphone remains present and processing.
- Removing an output and creating a same-name replacement ends the job with an
  error. The owned stream never links to the replacement or alternate sink.
- Pausing the authenticated playback child until frames stop advancing creates
  real blocked output. Stop reaps that child and removes its export/FIFO/marker
  within the one-second assertion, with no pending cleanup error.
- Pausing only the launcher's verified private Pulse process reproduces blocked
  teardown. Stop kills/reaps playback within 1s, reports failure and retains the
  owner marker/FIFO. Resuming the server allows exact scoped recovery.
- Killing only the owned helper process stops its playback child. The silent
  export/FIFO remains until next-start recovery; recovery removes that state
  alone and preserves another live job. This is the documented SIGKILL boundary.
- Lost acknowledgements, stalled load/child and stalled unload share one 5s Start
  budget. Representative times are 0.033/3.917/3.916/4.900s. The stalled-unload case
  retains its marker and explicitly reports pending cleanup; other cases confirm
  removal. Subsequent recovery clears the pending record.

The strict deadline fixtures first caught 1.0004s Stop and 5.0003s Start overruns
when control teardown used the entire public budget. Internal control budgets now
reserve 100ms for joining, reaping and acknowledgement/status delivery. These are
worker/API bounds under the scripted conditions; serialized service/UI latency
and physical output/compositor acceptance remain separate work.

The launcher owns its session bus and PipeWire/Pulse/WirePlumber servers, disables
hardware monitors, validates private server identity before fault signals and
passes modified tool paths only to owned test children. Initial fixture fixes
handled Pulse's string client index and the installed pipewire-pulse executable
symlink; they were not product fixes. Test receipts confirm unchanged private
defaults and no hardware devices. `parec` captures only the private null sink.

The current source passes 426 full / 314 headless tests, strict Clippy and fmt.
All six native lifecycle cases also pass together in one fresh private graph,
and the separate caller-thread lifetime check passes. The committed backend
passes the Task2 full-suite completion gate. Service and desktop work continue
in the same feature branch; no release or user-facing control is claimed yet.

## Existing onboard mismatch

The user reported a partial hardware Apply: sidetone and sleep readback succeeded,
but EQ readback differed. A subsequent read-only probe returned80/240/750/2200/
6600Hz with gains7/4/0/3/6 andQ2 while the selected saved profile requested Flat.
No setter was repeated and the running microphone was not interrupted. The
cause of that firmware/transport behavior remains unproven.

Upstream [HeadsetControl PR622](https://github.com/Sapd/HeadsetControl/pull/622)
removed AdvancedParaEQ020d while retaining five-band OnboardEQ0636; it includes
an author's hardware write/readback observation. [PR623](https://github.com/Sapd/HeadsetControl/pull/623)
preserves per-band Q. Logilux's pinned reference and encoder already use0636 and
preserveQ; neither change by itself explains this reported mismatch. Reference
payload agreement is not hardware setter acceptance.
