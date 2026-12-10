# Headset audio routing correction — source acceptance, delivery pending

## Report and reproduced boundaries

The user reports PRO X2 microphone startup failing with “Capture channel layout
is not yet supported” and playback EQ failing with “Operation timed out”. The
physical device's exact audio channel map is not yet established. A pending
read-only diagnostic was requested once; the device description's “Pro” suffix
does not prove a layout.

On an owned PipeWire 0.3.48 / WirePlumber 0.4.8 server with no hardware monitors,
the 0.13.1 SourceTarget parser rejects actual generated `aux0` and `aux0,aux1`
sources with that capture error. The paired helper starts an ordinary FL/FR sink
in about 40 ms, but its AUX0/AUX1 sink times out after 4.008 s. This establishes
a real unsupported configuration, not physical attribution or full vendor parity.

## Ordered layout correction

Development 0.14.0 uses a shared typed layout for MONO, FL/FR, AUX0 and AUX0/AUX1.
Inventory parsing, native SPA format construction and route proofs retain the
same ordered physical labels. Capture converts one/two channels to the existing
mono DSP; playback remains two channels. Unknown/missing/unsupported maps fail
before helper startup with the map and a device-profile suggestion. If present,
the Pulse sample specification must agree with the map's channel count.

OutputTarget now carries its layout, so a changed map on the same name/serial
invalidates the pinned target. Native port identity, authenticated client PID,
exact links, readiness-before-PCM, bounded buffering and replacement cleanup
remain required. The exported Logilux Microphone remains canonical MONO.

Four semantic regressions first fail in capture parsing/PCM admission, playback
layout identity, auxiliary graph ports and early unsupported-map rejection.
Two further channel-count disagreement tests also fail before validation is
added. Native auxiliary capture fails with the reported unsupported-layout error,
and native auxiliary playback times out after 4.05 s before correction.

After correction, all five native capture and four native playback helper cases
pass on that isolated server. AUX mono measures 500 Hz magnitude 0.10000 with no
2000 Hz component; AUX stereo downmix measures 0.05000 / 0.02000. AUX playback
measures 0.08000 in the intended left/right channels with cross components below
the test's 0.003 threshold (printed as 0.00000). Source/sink replacement terminates
the helper. Ordinary mono/stereo, shared-source recording, backpressure, EOF,
truncated frames and missing targets also pass. The receipt reports zero
hardware devices, unchanged defaults and removal of owned servers/runtime.

The first build attempt used the runtime-only container and failed for missing
CMake before running tests; it is excluded. The first green native compilation
missed one explicit test target layout initializer; that compile failure was
corrected before the successful native run and is not counted as acceptance.
Logs remain in `.superpowers/sdd/2026-12-10-headset-audio-routing`.

## Layout-stage validation

Full validation passes 698 all-feature and 523 headless Rust tests, with 37
explicit external/harness entry points ignored in each. Strict Clippy/fmt pass.
The final parser/count validation build then passes all 29 private audio cases:
12 native helpers and 17 playback/service/voice lifecycle cases. This includes
virtual-source PCM, stable microphone Restart, rejected replacements, service
ownership, crash cleanup, blocked-control Stop and legacy recovery. The owned
server receipt again reports zero hardware devices and unchanged defaults.

The following sections record the completed association/feedback correction and
integrated source validation. Fresh audio-scope review and 0.14.0 hosted package/
publication acceptance remain unfinished. The onboard-EQ mismatch stays separate;
its verification is not weakened. No physical headset/camera, host audio route,
package, policy, service or VM is modified by this automated QA.

The source increment uses IPC14 because the transient output identity changes.
Profile/database schemas are unchanged, with no development compatibility
migration. Published 0.13.1 remains IPC13 and does not include this correction.

## Output association integration

The service associates outputs using reported ALSA card metadata and fresh
canonical USB ancestry shared with the selected HID interface. It checks
consistent card aliases, the catalogue USB ID and unique physical matches; names
and descriptions cannot select an owner. Snapshot inventory includes the owner
and any unsupported-layout diagnostic. One usable output is automatic; multiple
usable outputs offer only that device's alternatives. Missing association or an
unsupported profile stays explicit. System defaults are unchanged.

The service also validates the connected device and output before creating a
route. The already validated output identity travels into the worker: another
name lookup cannot silently replace it. A native regression first demonstrates
that lost serial identity; another first demonstrates a disconnected device
starting a route. Both pass after correction. Fake-sysfs tests cover same-model
units, misleading names, conflicting/missing metadata, card reuse/disconnect,
root boundaries, bounded attributes and ambiguous owners. Three desktop
regressions for unique selection, foreign targets and multiple choices fail
first and then pass. Additional UI/inventory regressions cover a compatible
output beside an unsupported one and retaining the latter's useful error.

Embedded service tests use the parameterized platform constructor, fake USB/card
paths and owned null outputs whose reported properties are measured in the
private server. No product CLI or environment flag selects a fake platform. The
fault/crash cases retain actual owned processes through a guarded test child;
the outer suite skips that entry while its parent explicitly invokes it. Early
prevalidation now preserves the stopped status without creating failed-start
recovery ownership; separate postallocation failure/cleanup retry still passes.

Hardware Apply now reports the hardware operations it attempts. The blanket
message claiming software microphone effects were not connected is removed.
The Microphone page retains explicit Start/Restart/Stop, spatial audio remains
unimplemented, and failed onboard-EQ readback remains an error. This small text
removal is checked by inspection and existing report/UI coverage, without a test
that merely repeats a string.

The preceding source checks passed 708 all-feature and 529 headless tests (41 explicitly
ignored external/harness entries in each), strict Clippy/fmt and the GUI build.
The first association build passes six native flows / 244 commands on private
X11/Wayland and all 32 functional private audio cases plus one guarded outer
entry. The extended compatible/unsupported native flows and identical-binary
checks completed as recorded below. These earlier results remain intermediate
and are not relabelled as final delivery or physical headset acceptance.

## Integrated source acceptance before the review correction

The compatible-output correction before review passes both of its semantic RED/GREEN
regressions. Source totals are 708 all-feature and 529 headless tests, with 41
external/harness entries explicitly ignored in each. Strict Clippy/fmt and GUI
build pass. Six pre-review native flows / 252 commands pass across private X11 and
Weston/Pixman Wayland, consuming every command with no fixture errors, physical
writes, retained state or active preview. The earlier 244-command acceptance is
retained as an intermediate run, not counted again. Synthetic wide/minimum/error
images are under `docs/images/v0.14.0`.

All 32 functional native/app audio cases pass on both PipeWire 0.3.48 /
WirePlumber 0.4.8 / Pulse 15.99 and PipeWire 1.6.2 / WirePlumber 0.5.13 / Pulse 17.
The app, helper and six test executable hashes are identical between stacks;
the current runtime does not recompile clients. The outer guarded service entry
is skipped by the driver while its fault/crash parent invokes it normally.
Receipts confirm zero hardware devices, unchanged defaults and owned-server
cleanup. Metadata, logs and matching-input receipts remain in this plan's private
workspace. No physical headset channel-map, speech or acoustic acceptance follows
from these generated signals.

The current runtime image uses pinned Ubuntu 26 base digest
`c098726dd9b9733f3e885f8de0ef375206a311b0a317eadc40d347b1115fb944`.
Container package sysctl triggers are denied by read-only namespaces; no host
policy changes. The release workflow repeats both baselines against one compiled
client set and retains both failure logs; actionlint passes. Review and final
hosted/package/publication acceptance remain required before release.

USB HID/ALSA association is the implemented transport boundary. Bluetooth and
other transports need their own verified association and remain unavailable for
playback EQ in this increment; names do not provide a fallback. This limitation
is explicit in the README and release notes and does not promote unverified
models or transports to supported status.


## Single review correction pass

The fresh whole-audio review identified four Important defects: discovery could
attribute a replacement HID endpoint to an old owner; duplicate nonzero HID
serials collapsed separate USB units; preflight added a second startup budget;
and the compiled-test driver accepted six successful zero-test runs. All four
are release blockers. The pinned running-output label finding is also corrected
because showing a replacement beside Running misrepresents the live route. The
stale intermediate-results sentence above is corrected without a string test.

Regression evidence uses fake sysfs, generated audio, private ordinary-user
services and owned command wrappers. Actual discovery first collapses two units
and incorrectly owns a replacement. A service deadline regression fails at
5.63 seconds after a 1.7-second preflight delay. The original gate accepts empty
and unrelated executables; both negative harness tests now reject them. Discovery
now derives serial/port keys and connection observations from the same bounded
uevent read, then revalidates the captured directory identities and uevent before
association. Tests include same-serial recreation and both unplug orders. Service
Snapshot and Start are exercised with replacement during pactl; Start cannot
reach export allocation. Preflight and worker share the original five-second
limit, retaining the existing rollback and delivery reserves.

This pre-1.0 USB HID key change deliberately retains old profile entries without
rebinding or migrating them. Users must re-enter/save settings for the new gear
identity; moving ports creates another identity. Cameras and non-USB HID keys
retain their existing convention. No personal data is rewritten by discovery.

The review declined physical headset channel-map attribution, acoustic quality,
Bluetooth or other unimplemented transport association, onboard-EQ hardware
readback, vendor equivalence and 1.0 readiness. Those remain unverified or outside
this correction. Closed runtime/footer/installer work is not reopened. Hosted
CI, actual packages, publication and download verification remain separate gates.
Final correction-pass verification passes 712 all-feature and 532 headless
tests, with 43 harness/external entries ignored in each, strict Clippy/fmt and
GUI build. Six native desktop flows consume all 258 commands across private X11
and Wayland with no errors, physical writes, active preview or retained state.
The identical app/helper/six test executables pass all 34 named functional audio
cases on both the baseline 0.3.48/0.4.8/15.99 and current 1.6.2/0.5.13/17 stacks.
Each private server reports zero hardware devices and unchanged defaults. The
new gate checks actual executed counts and compares all eight input hashes.
Source-file hashes, retained GUI pair and results are pinned in the local
`review-build-receipt.json` and `review-pass-acceptance.json`; the earlier
integrated acceptance above belongs to the preceding code. These are source
checks, not actual published-byte or physical headset acceptance.


### Hosted artifact-layout correction

The first PR29 package run (48613168027, source 1d060f6) stops in the driver
before any functional audio case: its path guard assumes `debug/deps`, but the
hosted Cargo test log reports `debug/build/logilux/<hash>/out` executables.
A complete named-inventory fixture in that layout fails before the guard change
and passes afterward. Cargo artifact paths must resolve inside the selected
build root's `debug` tree, remain regular executable files, and still satisfy
the exact named inventory and successful execution counts. This preserves the
out-of-root rejection and the nonempty test gate; it does not turn the failed
hosted run into audio acceptance. Six Python driver tests pass. No Rust source
or accepted app/helper bytes change; hosted package verification is repeated on
the corrected head.

### Private microphone fixture teardown

The package run on ed7d594 passed all 34 baseline cases. On PipeWire 1.6.2 it
passed 30 cases before the last four voice cases lost the Pulse connection.
The session receipt recorded exit code -11 for pipewire-pulse while PipeWire,
WirePlumber and the session bus remained running.
[Package run](https://github.com/jonasthim/logilux/actions/runs/48641922765).

The legacy microphone test retained a module ID after Logilux had confirmed its
removal. The fixture now gives up that ID after recovery. For the two exports
it still owns, the test waits for each node to disappear and checks that Pulse
can report the default input before the next test. All 34 cases still share
one private session on each stack. This corrects the duplicate cleanup request.
The cause of the earlier service exit remains unconfirmed.

The first local baseline run with the cleanup change passed legacy recovery
and kept all four services alive. It failed the Giant preset's tone-dominance
assertion. The previous measurement used the last half-second of the first
second after the recorder opened, regardless of when the test tone arrived.
The revised check records two seconds, finds the first sample above the
existing audibility threshold, allows half a second for settling, then tests
the next half-second. It still requires a complete recording, finite bounded
samples, the expected tone magnitude and the same 4:1 shifted/original ratio.

### Capture fixtures and runtime comparison

At 13361e9, identical binaries passed all 34 functional cases on stock Arch
PipeWire 1.6.12 / WirePlumber 0.5.21. Stock Ubuntu 26.04 lost its Pulse service
during generated capture in a local run on the same binaries. In a separate
private image we rebuilt the Ubuntu 1.6.2 pipe-tunnel module with the upstream
stable teardown correction. All 34 cases passed there with unchanged defaults.
This comparison does not establish a general fix on stock Ubuntu. The hosted
run on the unmodified Ubuntu stack also passed both audio stages on this commit.
[Upstream stable correction](https://github.com/PipeWire/pipewire/commit/1c68a78bfd712c572c3ca299c475adb4d711a5bf)
and [hosted job](https://github.com/jonasthim/logilux/actions/runs/48650126269).

Capture acceptance now uses a client-owned pw-loopback source, fed by a
regular playback client on the same graph clock. It verifies the advertised
layout, non-monitor identity, concurrent recorder, generated mono/stereo tones,
and rejection of a replacement with the same name and layout but a new serial.
Stopping the fixture models unplugging the source. The separate legacy test
continues to create and recover real Pulse pipe-source modules. Both stock
Ubuntu environments retain all six suites and the same 34 required cases.

### Live legacy exports on PipeWire 1.6.2

The native capture fixture passed on stock Ubuntu 26.04, but a subsequent run
still lost the Pulse service during legacy export recovery. Logilux now checks
the connected Pulse server before attempting to unload a positively identified
legacy module. On a server reporting PipeWire 1.6.2 it keeps the live export
and FIFO and explains how to clear them by signing out. Once no live module
or source references the FIFO, normal cleanup removes it. No device or server
query is added to the no-marker path. The exact version guard also applies to
a downstream backport that continues to report 1.6.2.

The 1.6.2 integration case creates a real orphan FIFO and a real active legacy
module. It checks stale-file removal, refusal to unload the active module, its
continued presence in both inventories, the preserved FIFO and default source.
The outer private session owns this export until teardown. Ubuntu 22.04 and
the updated Arch stack still exercise live unload and ownership checks. Release
CI runs the same six test executables on all three distributions.

At ca8fad0, all 34 functional cases passed on each of stock Ubuntu 22.04
(PipeWire 0.3.48), stock Ubuntu 26.04 (1.6.2) and Arch (1.6.12). The six test
executables and two application binaries had identical hashes across all three
runs. Each session reported zero hardware devices, unchanged defaults and all
four owned services still running before teardown.

### Optimized package binaries

The release workflow stages the optimized GUI executable and audio helper at
the paths used by Cargo's six integration tests. It checks both staged files
against the packaging inputs before testing. The other distributions use the
same files and compare all eight hashes with the Ubuntu 22.04 receipt.

In an additional local run on stock Ubuntu 26.04, the reset-to-flat playback
measurement missed its threshold (left 0.0197 and right 0.0200, expected
0.08 each). The job reported revision 3 with flat gains. The private servers
stayed up. Three isolated repetitions met the original thresholds, and a
subsequent full 34-case run measured 0.0800 on both channels after reset.
The first recording was unavailable for analysis. Its cause is unresolved.
