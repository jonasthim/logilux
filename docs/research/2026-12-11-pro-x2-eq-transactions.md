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

The regression failed on the previous parser and passed after the change.
Nine bridge tests, four EQ vectors and 714 full-suite tests passed in the
private Linux build container, with 43 opt-in cases ignored by the normal
suite. Formatting and strict Clippy passed.

## G HUB reference

Static inspection used the retained G HUB 2026.8.1032159 agent, SHA-256
`fee879d9c091fd0d585e68dbb1b044ec9c35d3805b7e82978eda33cfa4bac9fc`.
The following are virtual addresses in that pinned executable.

| Observation | Evidence |
| --- | --- |
| The feature consumes a caller-supplied selector | The RTTI-backed feature interface at `0x144169fd8` associates its read and write methods with `0x141e851d0` and `0x141e85420`. The latter appends the selector, band count, frequency/gain/Q tuples and caller-supplied coefficient bytes. |
| The application uses both selector values | The call at `0x1423e1954` uses the caller flag shifted left by seven as the write selector. The read at `0x1423e116d` also chooses between the two selectors. Another read at `0x1423e1e05` passes `0x80` directly. |
| A setting response and a save event use separate paths | The setting method registers a callback identified by its EQ setting-response diagnostic. The event handler at `0x141e85860` dispatches an EQ-saved event when the function is zero and the event bytes are nonempty. |

This identifies the next hardware comparison. Record the two getter selectors
on the same receiver and identify which user action selects each write path.
The earlier readback mismatch remains unresolved. No physical setting was
changed during this inspection.
