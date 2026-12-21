# WirePlumber graph retirement after restart

## Reproduction

Arch package validation failed in the private playback recovery case on
workflow runs 50697483167, 50697485619 and 50702743631. The replacement
WirePlumber process was alive, but `pw-cli ls Metadata` timed out after
four seconds. The independent graph cleanup also timed out. The original
PipeWire session and system defaults remained present.

The 0.70.0 release candidate package from workflow 50700175548 was also
reproduced locally, restricting its private session to one CPU. GitHub's
package-validation artifact 17396833072 had SHA-256
`ec85c27662c7c95841340b6bbf35056f976ded92607366cfe9aad3cd0be131f0`.
The extracted Debian package matched its packaged checksum
`5562c934c6eec7636852cccda45c371d8b1e01559d79c5cc3dc4dfb44d5d5df8`.
Its build commit was `0cfc96aeec69c7a06aa6b9ebcfc5846376812ff3`, with the
same source tree as main commit `66d4bde96ecae630920426f07d8684dd777cb25e`.
The helper and DSP hashes were respectively
`d33c1ecc4ebd30ef94259f02d3787cb612494c19f1ab7fa120c2e5c646ce3398` and
`038073254b786dd3efd98fee500d879a3464676a020ad0ba6cfe251eb0afa630`.

In isolated diagnostics, successful recreation initially saw an idle sink
whereas a failing recreation saw a suspended sink. The replacement manager
reported a link deactivated before format negotiation. A private debugger
snapshot showed PipeWire's main and data loops waiting in `epoll_wait`.
Delaying graph removal alone made metadata responsive but left the old EQ
controls present. Repeated control reads showed the old controls surviving the
first removal request and disappearing after another. A separate idle-output
run revealed that the controls could disappear from the dormant adapter's
view and return when playback resumed.

These observations establish that acknowledgement of the removal request is
insufficient to prove retirement in this sequence. The upstream scheduling
and converter behavior have not been independently attributed to a particular
PipeWire defect.

## Correction and acceptance

The policy checks the recorded endpoint serial, name and media class and
retains only matching saved graph entries. It gives a suspended adapter time
to negotiate, sends at least two removal requests for each matching instance,
and requires two consecutive absent control reads before retiring its journal
entry. It polls at 200 ms intervals and slows to two seconds if readback is
still unresolved after five seconds. The policy's readiness and client
registration follow retirement. The removal uses the saved graph's own order
and leaves independent graphs intact. The journal's persisted fields and the
helper's API remain unchanged.

The regression starts an independent effect and a Logilux EQ, replaces only
WirePlumber, waits for the replacement policy, verifies the original sink is
running again, verifies the old instance is absent and the independent effect
remains, and proves a fresh EQ lease can attach without resurrecting the old
one. Idle and explicitly suspended variants close the playback stream before
replacement and resume it afterward. The harness limits only its private
process tree to one available CPU, records that affinity and checks unchanged
defaults and healthy owned servers.

The corrected Lua policy was tested with the exact extracted 0.70.0 helper
and DSP above. All 18 host sessions passed (eight active, eight idle, one
suspended, one microphone restart); all 13 rootless Arch container sessions
passed (four each active, idle and suspended, one microphone restart). The
Arch active and idle runs included the explicit resumed-running check and the
old-instance assertion during fresh lease creation. Both environments used
PipeWire 1.6.12, WirePlumber 0.5.21 and PulseAudio compatibility 17.0.0. All
receipts recorded one CPU, zero hardware devices, unchanged defaults and live
server processes. The microphone fixture measured capture and character effects
on the original input after replacing the policy manager.

The release package gate runs the three playback cases against the installed
component and retains failure receipts and server logs. The candidate results
are synthetic audio acceptance, and the final packaged checks and physical
headset acceptance remain separate.

## Additional compatibility checks

The same extracted 0.70.0 playback helper and DSP also passed active,
idle and suspended recovery on PipeWire 1.6.2 and WirePlumber 0.5.13 in
a rootless Ubuntu 26.04 container. The full packaged `logilux` executable
then passed `microphone_graph_recovery.py --expect-dsp-readback` using that
policy. It retained recorder 97, measured processed audio after the policy
restart (recorded peak 0.583588 and reported peak 0.583590), retained the
original audio endpoints, recovered all nine supported tested rates and
reported the unsupported 12 kHz graph. Stop returned the dry signal and
cancelled recovery. The direct-control helper fixture for newer servers
requires a control-enumeration response, whereas this older server uses the
DSP activation receipt; the full service fixture explicitly verified that mode.

The subsequent policy generation 5 (live noise controls) was combined with
this correction and tested with the original 0.70.0 helper and DSP.
Four new single-CPU private sessions passed, covering each playback state
and the retained microphone through policy replacement. All four recorded
unchanged device defaults and zero physical hardware.

## Keep the recovery test stimulus alive for its deadline

The live noise controls package run 50714257368 on Arch passed the delayed
retirement, retry, nine supported rates, unsupported-rate rejection, live
meter, policy restart, transient recovery and cancellation assertions. It
then failed during test teardown because the generated `pw-cat` player exited
normally at the end of its 60-second input file. The job spent about 60.3
seconds inside the microphone graph check, and the private harness allows
180 seconds. This failure concerned the duration of the synthetic input.

The shared file-backed stimulus now lasts 240 seconds, preserving the
periodic 80-millisecond tone and the strict requirement that the player is
still alive when the fixture exits. The single-CPU private graph test with
the previously verified 0.70.0 packaged helper and DSP, and the current
release policy, passed the nine rate cases, live meter, delayed stop,
retry, policy restart and unforced-rate recovery. A separate bounded private
session held the same fixture for 75 seconds and still observed the source
and live player at teardown. Both sessions preserved the original defaults
and reported live private servers with hardware monitors disabled.

An isolated rootless Arch session repeated the failing graph-test case
with PipeWire 1.6.12 and WirePlumber 0.5.21. It used the Debian package
from the validation artifact (ID 17402259276) produced by run 50714257368,
which is distinct from the separate Arch package built and installed by
the hosted job. The downloaded validation artifact SHA-256 was
`d51c3f8650142989560f31cc751bf2f3f447e0ad0d841b393174d0f6c0ed052d`;
its Debian package matched the staged checksum
`ce22fe56eb23a9c34a93defec3612a8ff5170b0135e1a0f525befc85fd385690`.
The build metadata points to merge commit `8fec8da79c30b10cac56de33fc6db7fa479ecbb3`,
whose tree matches the tested live noise branch. The extracted helper and
DSP and the installed-policy files were used unchanged. The graph test
passed with the longer stimulus, unchanged defaults, no physical devices
and all private servers live through the end of the test.

## Observe a completed policy restart without binding unrelated globals

The follow-up Arch check in run 50723280840 failed during the playing
restart case. Its initial `pw-cli ls Metadata` timed out after four
seconds, as did the fixture's cleanup command. The private server
processes remained live and the Pulse defaults were unchanged.

For reproduction, the validation artifact (ID 17406296716, SHA-256
`c04a5f6a3a9845632df47cbd0bee455ec3c2278132bcdc164480838cca9b1513`)
contained the Debian package with staged SHA-256
`e4efea1eab55a6d5c0c50b5e00a6c25548714a29cfa815b9053ee9c70278743d`.
Its build metadata named merge commit `3e8a8d0b9ad8b4795f66bda86647c1d1a57f00d9`
and its tree matched the PR head. Its policy bytes matched the corrected
0.70 source, and its audio helper and DSP hashes matched the earlier
package. This artifact provides the Debian package components and is
distinct from the installed Arch package in the hosted failed job.

Local diagnosis found that broad registry tools could time out while the
native helper and the metadata-only registry query still responded.
A targeted inspection also observed an original playback sink that
remained suspended following a failed session-manager relink. A delayed
query and a changed policy initialization dependency did not consistently
resolve the failure. The private harness had been starting the new
WirePlumber immediately after the old process exited. It now waits for
the old manager's default metadata to disappear and uses a 100 ms
restart interval, matching the stock WirePlumber user service's observed
`RestartUSec` on the Arch test host.

The native QA client now binds only the selected sink and reads its
registry identity, state and effect control names. The recovery test
requires a new policy marker serial, the original sink's ID and serial,
a running sink, the disappearance of the old EQ control, preservation of
the independent effect, a successful replacement EQ lease and unchanged
native and Pulse endpoint inventories. The private fixture's owned
PipeWire session destroys its test graph at teardown.

An initial isolated rootless Arch session with PipeWire 1.6.12 and
WirePlumber 0.5.21 used the unchanged helper, DSP and policy extracted
from the failed run's Debian package. All 15 cases passed (five each
for playing, idle and suspended outputs), preserving defaults, server
liveness and hardware isolation. A separate private host run of the
existing PCM graph test with the updated QA client passed its
independent-effect, playback EQ and microphone assertions.

A follow-up isolated playing run with an additional native detachment
assertion failed before reaching that assertion because the replacement
policy marker was still missing. A diagnostic pipe-sink fixture with an
actual 1 kHz PCM stimulus passed five playing restarts, verifying the
independent effect's attenuation, the active EQ gain, retirement and
renewed gain. Its dormant readback omitted both graph prefixes after
resume. A separate no-lease control exercised idle and suspended
outputs with and without a policy restart. The independent graph
continued reducing the measured signal from approximately 5,656 to
2,828 RMS even where its named control disappeared from Props.

The packaged restart gate now measures fresh PCM through a pipe sink.
The independent effect must halve the baseline signal, the active
6 dB EQ must restore its amplitude, and after the policy replacement
the same output must return to the independent effect's measured
level. A new lease must restore the previous EQ amplitude. The test
also checks the replacement marker serial, sink state, native EQ
detachment and unchanged endpoint identities and defaults. The old
lease's control prefix must be absent. The independent effect's
continuity is verified through PCM because its controls can be hidden
by the converter.

Two sets of 15 isolated Arch sessions (five per playback state in
each set) using the exact validation artifact's helper, DSP and
corrected policy passed. The second set used the final version of
the test with the full old-EQ prefix check and direct native
detachment assertion. All preserved the private servers, defaults
and hardware isolation. Hosted installed-package checks remain
pending.

### Preserve callback-owned inspection state in optimized builds

Hosted Arch validation subsequently failed at the initial native
inspection, before starting the EQ lease or restarting WirePlumber.
The failure reproduced on the private Arch image with the packaged
helper, DSP and policy. Starting PCM first did not resolve it. Phase
diagnostics showed the registry sync timing out while displaying the
same returned and expected sequence (`1073741827`), two audio endpoints
and one policy marker. Reopening the inspection three times reproduced
the same contradiction.

The optimized QA inspector was holding a Rust exclusive reference to
its callback state across the PipeWire event loop. Callbacks could
update that state through their registered user-data pointer while the
exclusive reference was live. The receiver is now stored in an
`UnsafeCell`, and every access through that cell is confined to code
that does not dispatch callbacks. The same timeout is retained, with
phase and sequence diagnostics on failure. The recovery test obtains
its initial sink properties after confirming live PCM delivery.

With these changes, the optimized inspector completed 15 isolated Arch
sessions, five in each playback state, without observation retries.
Each measured the same RMS sequence: 5656.48 baseline, 2828.41 with the
independent effect, 5643.05 with EQ, 2828.41 following recovery and
5643.05 with a fresh lease. All retained the original endpoints and
session defaults and completed with no hardware devices or server
exits. The inspector's strict Clippy check also passed. Hosted package
verification of this correction remains pending.

### Production audio callback-state ownership

The optimized QA inspector's sync failure prompted an audit of the actual
native helper. Direct effect sessions, capture-link observers and the
PipeWire profiler had separately allocated mutable state handed to callbacks
through a raw user-data pointer. The helper now uses `UnsafeCell` for these
single-threaded callback receivers, matching the existing stream owner.
Normal reads or edits use short-lived references between dispatches; the
capture-link inventory is copied before creating/destroying listeners. The
immutable graph observer now supplies a pointer derived from a shared
reference. Listener teardown still precedes freeing callback receivers.
This addresses the same ownership pattern observed in the QA observer;
there was no separately reproduced customer-facing crash for these paths.

The optimized candidate helper was exercised with the unchanged packaged
DSP and WirePlumber component from the 0.70.0 validation artifact. In
isolated Arch, the generated PCM graph workflow, all three playback policy
restart states, and PulseAudio mono and AUX0 microphone lease cases
passed. The Arch image lacked `arecord`, so the seven ALSA graph rates
were checked against the host's private PipeWire server instead. All
seven passed. A further isolated Arch service recovery run paired the
unchanged packaged Logilux CLI with the candidate optimized helper and
verified the original capture stream, graph-rate transitions, microphone
meter readback, policy restart, delayed retirement and cleanup retry.
All 14 successful sessions kept defaults and audio servers and exposed
zero physical hardware devices. The Rust workspace passed 1,271 tests
(73 ignored) and strict Clippy. Hosted installed-package validation of the
candidate helper remains pending.


## Observe the active graph clock from raw profiler samples

Release preview 50742073773 failed on Arch when the existing in-place audio
fixture returned the graph clock from 32 to 48 kHz. The target sink and
its playback stream were marked running in `pw-top`, but their displayed
quantum and rate were both zero. The unrelated sink had a nonzero rate.
The failure occurred before the restored-rate PCM measurement. The separate
stable request preview 50742127059 later passed the unmodified package
fixture, so the public release flow proceeded with that exact tested source.

In independent private two-sink probes on PipeWire 1.6.12 and 1.6.2,
`pw-top` printed zero quantum and rate for one running sink at both forced
rates while raw `pw-profiler -J` groups contained five distinct completed
cycles on that sink's named driver at the requested rate. The profile data
identified the selected sink by original object ID and name. The discrepancy
is reproducible in the presentation of the timing data. The earlier Arch
failure’s precise cause remains unverified.

The in-place audio check now reads the profiler's grouped driver and follower
records. It requires at least two distinct completed cycles on the original
sink at 32 kHz and again at 48 kHz. Unrelated graphs, zero-duration clocks,
uncompleted driver or follower records, duplicate cycles and incomplete
groups do not satisfy the check. The bounded wait and independent measured
PCM assertions remain. The test report records both observed rates, the
selected node and the actual driver cycles.

The final fixture completed three single-CPU private Arch sessions using
the previously checksum-verified 0.70.0 packaged helper, DSP and policy
from validation artifact 17406296716 and its packaged policy client. All
three observed the original playback node on a driver at 32 and 48 kHz and
passed the independent effect, live EQ, retained gain, crash, replacement
and restored PCM checks. Audio defaults and servers were preserved and
hardware was absent. The Ubuntu 26.04 raw profiler probe also passed. Its
separate full conditional-filter fixture stopped before any clock check
when the older stack reported unknown conditional filter-rule keys. The
raw clock format was independently verified on that stack.
