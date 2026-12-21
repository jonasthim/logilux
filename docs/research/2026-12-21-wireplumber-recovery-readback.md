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
