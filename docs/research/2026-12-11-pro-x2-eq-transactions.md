# PRO X 2 EQ transaction evidence

The earlier headset read returned frequencies 80, 240, 750, 2200 and 6600 Hz,
with gains 7, 4, 0, 3 and 6 dB after the user reported an Apply mismatch with
Flat. The existing encoder matches both public offline payload vectors.
The stored hardware read came from a request with selector `0x00` and a reply
starting with `0x80`. See [the earlier observation](2026-12-08-headphone-eq-acceptance.md).

## Receiver rejection

The pinned HeadsetControl PRO X 2 fixture contains a captured outer bridge
rejection with code `0x0b`. Its frame identifies the receiver bridge and
SendFragment function with a software ID. The reference confirms a disconnect
with a distinct status request before drawing that conclusion.
[HeadsetControl fixture](https://github.com/Sapd/HeadsetControl/blob/4303f5744de9cbeaee87c5ba85e8f37968865b5a/tests/test_protocols.cpp#L2496)

Logilux previously ignored this frame and waited for another reply. It now
reports the receiver code for a rejection matching the current bridge and
SendFragment software ID. An unrelated receiver, function or software ID
still leaves the request waiting for its own reply. The existing session
invalidation stops follow-up commands on that failed transaction.

The local receiver returned the same rejection while the headset was offline.
With software ID `0x0e`, the outer payload was `ff 03 1e 0b`. A separate
direct receiver session returned status `03 7a 00 00 01`, with zero
connected headsets. The captured transcripts have SHA-256 digests
`0539b158acf4dd5316dee91d68143e69993d0b14164e4359eff5651b30241061` and
`ea5cae72d6e95666da84ad2c1931e1dc540a190c304187f850572bc66b661119`.

Logilux issues one direct status request on a correlated rejection. It takes
the remaining time from the original 600 ms deadline and uses a distinct
response header. The fixed path reports a confirmed zero connection count,
preserves the original error when the count is nonzero or unknown, and
requires reopening after failure. The packet replay verifies the exact
direct frame and the absence of a fourth command after rejection.

The added regressions reproduced the missing rejection, disconnect
classification and wrong normal-read selector. Ten bridge tests, five EQ
tests and 716 full-suite tests passed, with 43 opt-in cases ignored by the
normal suite. Formatting and strict Clippy passed.

## G HUB reference

Static inspection used the retained G HUB 2026.8.1032159 agent, SHA-256
`fee879d9c091fd0d585e68dbb1b044ec9c35d3805b7e82978eda33cfa4bac9fc`.
The following are virtual addresses in that pinned executable.

| Observation | Evidence |
| --- | --- |
| The feature consumes a caller-supplied selector | The RTTI-backed feature interface at `0x144169fd8` associates its read and write methods with `0x141e851d0` and `0x141e85420`. The latter appends the selector, band count, frequency/gain/Q tuples and caller-supplied coefficient bytes. |
| The normal and Save routes use different selectors | Route registration at `0x1423e0317` binds `/audio/%s/centurion/onboard_equalizer` to the wrapper at `0x1423e0ef0`, which passes flag 0. Registration at `0x1423e04c5` binds the route ending in `/save` to the wrapper at `0x1423e1ac0`, which passes flag 1. In their shared handler, the read at `0x1423e116d` uses the inverted flag in bit 7 and the write at `0x1423e1954` uses the flag in bit 7. The normal route reads with `0x80` and writes with `0x00`. |
| A setting response and a save event use separate paths | The setting method registers a callback identified by its EQ setting-response diagnostic. The event handler at `0x141e85860` dispatches an EQ-saved event when the function is zero and the event bytes are nonempty. |

REA/Ghidra opened and fingerprinted the retained agent. Both whole-binary
analysis attempts reached their startup deadlines, including a targeted-seed
retry. The addresses above come from PE unwind and RTTI data and targeted
disassembly.

## Connected headset getter comparison

When the headset came online, the patched application returned five EQ bands
through its normal probe command and a private service. Two interleaved reads
per selector returned the same frequencies, gains and Q values from the same
receiver. Selector `0x00` returned prefix `0x80`. Selector `0x80` returned
prefix `0x00`. The two observed prefixes distinguish the replies. The shared
band values establish only the current read snapshots.

The recorded four-read transcript has SHA-256 digest
`03aa4d6d1d878fb82f83262fdc3b95a1a9122d57208b8433534f172d046cbc33`.
All physical operations were discovery and getters. The new implementation
uses the normal route's `0x80` selector for both the initial read and the
post-write check. It still sends setters with `0x00` and requires every band
to match. The new replay rejects the former request byte and accepts the
captured reply with prefix `0x00`. The updated application also read all
five bands through its private service on the physical headset.

## Physical live EQ and restoration

With the user's approval, a process using candidate commit
`49af1fa5599be0811d5f7155623bb52fcb6b9827` and the production
`Centurion::set_equalizer` method temporarily lowered the 80 Hz band from
7 dB to 6 dB. The exact five-band readback kept the other gains and all
frequency/Q descriptors. A fresh client restored the original curve.
Readback confirmed all original bands, including the 80 Hz gain at 7 dB.

The diagnostic used two live EQ requests, one change and one restore.
The readback transcript SHA-256 is
`13b8739bb77b0c27147f85a044730063c5207e6aa46acc7de6866efb8b3017a7`.
This establishes a live parameter round trip on the connected receiver.
The earlier Flat preset case, acoustic response, headset flash and other
devices remain open.

## Resume automatic reads after the headset powers on

A physical PRO X 2 USB receiver stayed present while its headset was
offline. A private instance of the development service received the
offline report from the receiver and returned a distinct status over
IPC. The fixture issued the automatic headset read in isolation.

On private X11 and Weston Wayland displays, a generated offline reply
showed the retry status and cleared previous live controls. The desktop
reissued one read after 30 seconds with the same connection epoch. When
the generated receiver responded, the desktop showed verified controls
again. Neither fixture requested a manual probe or wrote to hardware.
Packet tests keep incomplete and unresolved bridge replies on the existing
error path. They also confirm that losing the headset after a valid battery
reply interrupts the state read during sidetone, sleep timer, or EQ requests.
A desktop regression exhausts the ordinary retry schedule, then verifies that
**Refresh headset** rearms polling after the receiver confirms it is offline.
A disposable CachyOS guest used the active-seat device policy and sent the same
reads through Linux hidraw to a scripted USB receiver. The service reported
an offline headset, then read 68% battery, 40% sidetone and a 15-minute sleep
timer. A manual probe lost the headset after a valid battery reply and reported
it offline. Another automatic read restored the verified state with the same
USB identity and hidraw inode. A receiver replacement test rejects the offline
result if it came from an interface that is no longer current. A physical headset
power-on and recovery check remains open.
