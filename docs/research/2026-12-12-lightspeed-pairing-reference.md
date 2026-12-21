# LIGHTSPEED pairing reference

G HUB uses receiver-specific compatibility lists for replacement receivers
and for pairing a second device to a keyboard receiver. Logitech publishes
the supported products for the two-device workflow.
[Device pairing tool](https://support.logi.com/hc/en-gb/articles/4410826049303-Using-the-Device-Pairing-Tool-in-G-HUB)
· [Two-device pairing compatibility](https://support.logi.com/hc/en-gb/articles/7707694960663-Connect-two-LIGHTSPEED-devices-to-one-receiver-using-the-Device-Pairing-Tool).

## Windows reference

Static inspection of `lghub_agent.exe` from G HUB 2026.8.1032159 located a
dedicated HID++ feature factory for LIGHTSPEED pairing. The executable's
SHA-256 is `fee879d9c091fd0d585e68dbb1b044ec9c35d3805b7e82978eda33cfa4bac9fc`.
The preferred image base is `0x140000000`. The table uses image-relative
addresses so the findings can be checked against the matching binary.

The registration at `0x8a5530` binds feature ID `0x1894` to the factory at
`0x1f47230`. Its constructor installs the pairing interface table at
`0x417de08`. Runtime type names and the reply checks distinguish these
operations.

| Function | Operation | Entry RVA | Observed boundary |
|---|---|---|---|
| 0 | Read capabilities | `0x1f3e2f0` | Empty request. Reply has at least one payload byte. |
| 1 | Read receiver information | `0x1f3e520` | Empty request. Reply has at least seven payload bytes. |
| 2 | Open the pairing window | `0x1f3e750` | Three request bytes from the third, fourth and fifth Windows x64 arguments. Separate completion parser. |
| 3 | Close the pairing window | `0x1f3ea80` | Empty request. Separate completion path. |
| 4 | Remove a pairing | `0x1f3ed50` | One request byte from the third Windows x64 argument. Separate completion parser. |
| 5 | Read the paired device name | `0x1f3efb0` | One-byte slot request. Reply has at least 16 payload bytes with matching slot in byte 0. |
| 6 | Read paired device information | `0x1f3f210` | One-byte slot request. Reply has at least 13 payload bytes with matching slot in byte 0. |
| 7 | Read extended pairing information | `0x1f3f470` | One-byte slot request. Reply has at least 10 payload bytes with matching slot in byte 0. |

Runtime type names identify the reply continuations for both empty requests.
The capability continuation jumps from `0x1f46c64` to `0x1f45890` and checks
for at least one byte at `0x1f4595d`. The receiver information continuation
jumps from `0x1f46ca4` to `0x1f45d30`. The check at `0x1f45df5` requires
seven bytes. The parser combines bytes 0 and 1 as a big-endian word, copies
byte 2, and combines bytes 3 through 6 as a big-endian 32-bit value. The later
[receiver capacity trace](2026-12-21-modern-lightspeed-receiver-info.md)
identifies byte 2 as the reported pairing capacity. Other field meanings
remain open.

### Pairing change request evidence

REA 6.7.0 and Ghidra 12.1.4 decoded the three request builders from bounded
slices of the same agent. The PE `.text` section begins at RVA `0x1000`
and file offset `0x400`. To reproduce, extract each RVA range from the
matching executable and open it as raw x86-64 at the preferred image base
plus the first RVA. The slice end is exclusive.

| Operation | RVA slice | Dispatch RVA |
|---|---|---|
| Open | `0x1f3e750–0x1f3efb0` | `0x1f3e866` |
| Close | `0x1f3ea80–0x1f3ed50` | `0x1f3eb43` |
| Remove | `0x1f3ed50–0x1f3efb0` | `0x1f3ee06` |

A further REA trace of the native accessory-bus caller confirms two distinct
open modes and a slot-specific removal acknowledgement. The AccessoryBus
interface table at `0x41b7b40` references the following entry points, which
call the `0x1894` feature interface slots at offsets `0x10`, `0x18` and
`0x20` for open, close and removal respectively.

| Operation | Caller RVA slice | Dispatch RVA | Request payload | Success check RVA |
|---|---|---|---|---|
| Normal open | `0x21325f0–0x2132860` | `0x21326d0` | `01 00 00` | `0x2132722–0x2132738`, same three bytes |
| LS2 open | `0x2132860–0x2132ad0` | `0x2132940` | `07 00 00` | `0x2132992–0x21329a8`, same three bytes |
| Close | `0x2130940–0x2130ba0` | `0x2130a15` | Empty | Separate completion path |
| Remove | `0x21366d0–0x2136910` | `0x21367a2` | Requested slot | `0x21367d4–0x21367e8`, matching slot |

The caller's success checks establish acknowledgements. Choosing the open
mode for each receiver, interpreting the remaining parameters, and establishing
that a removed slot is now empty still require evidence. The arrival
notification's disconnect type 2 can indicate a link departure and cannot
serve by itself as a removal confirmation. The matching slot acknowledgement
supports the guarded removal operation described in the
[modern receiver implementation](2026-12-21-modern-lightspeed-receiver-info.md#selected-slot-removal).

### Paired-device record requests

Functions 5, 6 and 7 store the slot in a one-byte buffer immediately
before dispatch at `0x1f3f065`, `0x1f3f2c5` and `0x1f3f525`. The reply
handlers begin at `0x1f450a0`, `0x1f45350` and `0x1f44ed0` respectively.

- Function 5 copies bytes 1 through 15 up to the first zero byte. The
  parser establishes the field boundary. Character encoding needs a capture.
- Function 6 reads byte 1, assembles bytes 2 and 3 as a big-endian number,
  and copies bytes 4 through 12 individually.
- Function 7 assembles bytes 1 through 4 as a big-endian number and copies
  bytes 5 through 9 individually. The later [slot trace](2026-12-21-modern-lightspeed-receiver-info.md#responding-slot-inventory)
  identifies function 6 reply bytes 2–3 as the wireless product ID and byte 6
  as the device type. Other fields still need corroboration.

The lock-change event handler at `0x1f3e0f0` requires three payload bytes.
It treats byte 0 as true when equal to `1`. The diagnostic at `0x417e1d0`
names bytes 0, 1 and 2 as locking information, error type and a remaining
value respectively. The error codes and the unit of that last value need a
receiver trace.

## Linux implementation boundary

Solaar uses a separate HID++1 receiver-register path for the LIGHTSPEED
receivers in its USB table. The choice of protocol therefore needs to come
from the selected receiver's supported interface. The feature method names
establish which operations to trace. Verified product/slot eligibility, the
empty-slot response, pairing completion and cancellation still need receiver
reports for a write-capable workflow.
[Solaar receiver table](https://github.com/pwr-Solaar/Solaar/blob/e7304c4c451cc9bb4f206a914844525e67856a28/lib/logitech_receiver/base_usb.py#L171-L178)
· [Solaar receiver register implementation](https://github.com/pwr-Solaar/Solaar/blob/e7304c4c451cc9bb4f206a914844525e67856a28/lib/logitech_receiver/receiver.py#L331-L347)
· [Solaar LIGHTSPEED receiver class](https://github.com/pwr-Solaar/Solaar/blob/e7304c4c451cc9bb4f206a914844525e67856a28/lib/logitech_receiver/receiver.py#L545-L554).

`logilux pairing-receiver RECEIVER_ID` reads functions 0 and 1 from the
selected feature. JSON includes the feature version, the first capability byte
and the seven-byte receiver information record. It preserves the wire byte
order. A missing feature or short reply returns an error before JSON is
written. The command exposes the statically corroborated `pairing_slots`
field as a number or `null` for zero. Receiver compatibility and occupied
slot identification remain open.

`logilux pairing-slot RECEIVER_ID SLOT` uses the selected receiver's observed
USB HID++ interface and checks that the connection still matches at the end
of the read. The CLI sends functions 5, 6 and 7 only after feature discovery.
It requires the requested slot in each reply and returns the original bytes
for both information records. It also exposes the wireless product ID and
the reported device type. The name stops at the first zero byte and is
shown as text when the field contains valid UTF-8. The original name bytes
remain available in either case. The three records arrive in separate replies.
A rejected request is reported as an error. Empty-slot identification,
receiver compatibility, pairing changes and physical acceptance remain open.

Testing on disposable CachyOS 7.3.8, Debian 6.12.117 and Ubuntu 6.8.0 kernels
used an emulated USB HID++ receiver. On each kernel, the unprivileged CLI
read one slot through real hidraw and decoded the same three records. A
different slot in the reply and a rejected HID++ request both produced
errors without partial JSON. The fixture observed the three expected slot
reads for the successful request. No running service or profile database
was needed.

The receiver information fixture passed through the same guest hidraw path
on those kernels. It checked the two empty requests, the capability byte,
the seven-byte record and rejection of a three-byte reply. The slot command
still read functions 5, 6 and 7. Both commands ran as the guest’s ordinary
user. The local PRO X 2 headset receiver was outside this HID++ interface
path, so it supplied no physical 0x1894 reply.

## Legacy receiver inventory

`logilux pairing-slots RECEIVER_ID` lists slot numbers, wireless product IDs,
device type values and available names on the supported register-based USB
LIGHTSPEED receivers `046d:c539`, `c53a`, `c53d`, `c53f`, `c541`, `c545`,
`c547` and `c54d`. The command looks for one interface 2 that supports both
HID++ report sizes. It reads the receiver's connection count, checks the
seven addressable slot positions used by the Linux reference, and rereads
its count before returning JSON. An inventory count mismatch, changed
connection, timeout or malformed response returns an error. Slot reads use
HID++ 1.0 register `0xB5` selectors `0x20` through `0x26`. An absent slot
response contributes no row. A missing or undecodable name is returned as
JSON `null`. The inventory does not report whether a paired device is awake.
[Logitech receiver register specification](https://lekensteyn.nl/files/logitech/logitech_hidpp10_specification_for_Unifying_Receivers.pdf#page=12) ·
[Solaar receiver table](https://github.com/pwr-Solaar/Solaar/blob/e7304c4c451cc9bb4f206a914844525e67856a28/lib/logitech_receiver/base_usb.py#L171-L178) ·
[Solaar slot iteration](https://github.com/pwr-Solaar/Solaar/blob/e7304c4c451cc9bb4f206a914844525e67856a28/lib/logitech_receiver/receiver.py#L339-L365).

Disposable CachyOS 7.3.8, Debian 6.12.117 and Ubuntu 6.8.0 guests tested the
unprivileged command and desktop's service request with an emulated receiver
attached through kernel hidraw and synthetic USB interface metadata. The
reader returned slots 2 and 7, rejected an ambiguous interface or the wrong
interface, and returned an error with no partial JSON when the count changed.
A second reader opened the same HID node while another held its command lock.
The initial implementation returned the earlier reader's empty inventory.
The corrected reader discarded buffered reports after taking the lock and
returned the current two slots on all three kernels. The emulator accepted
only register reads. Rust fixtures additionally check empty inventories,
busy responses, interleaved slot reports, malformed replies and expired
deadlines. Physical receiver inventory and pairing changes remain open.

The Device page uses the same inventory reader when opened and after the
receiver reconnects. A failed read clears the displayed rows and offers
**Refresh pairings** for a retry. The X11 and Wayland fixtures check those
paths, verify a fresh read when returning to the same receiver page and
confirm that the inventory flow issues no device writes.
[Synthetic receiver screenshot](../images/pairing-inventory.png).


## Pair one device to an empty receiver

The legacy command `logilux pairing-start RECEIVER_ID --confirm` uses the
same supported receiver list and interface checks as the legacy slot reader.
It holds the receiver command lock across the full operation. A verified empty
inventory is required before a write. It sends register `0xB2` action `1` with
device parameter zero and a 15-second receiver timeout. It then polls the
connection count, sends action `2` to close the window and rereads the full
inventory. It returns one saved slot on the same connection. Cancellation
also closes the window and checks for a pairing that finished concurrently.
An unconfirmed write is reported as an error. If the receiver disappears,
the program avoids sending any command to its replacement. The receiver
can expire the original window even if the command is interrupted.
[Logitech receiver register specification](https://lekensteyn.nl/files/logitech/logitech_hidpp10_specification_for_Unifying_Receivers.pdf#page=12) ·
[Solaar register flow](https://github.com/pwr-Solaar/Solaar/blob/e7304c4c451cc9bb4f206a914844525e67856a28/lib/logitech_receiver/receiver.py#L331-L336).

The unprivileged CLI passed via real kernel hidraw in disposable CachyOS
7.3.8, Debian 6.12.117 and Ubuntu 6.8.0 guests with an emulated receiver and
interface metadata. The guest rejected a missing confirmation and a wrong
control interface. A cancelled attempt and one that reached the 15-second
timeout each sent Open and Close and returned no slot. A successful attempt
sent Open and Close, reported a newly stored mouse and returned the same slot
from a separate inventory read. Trying to
start again with the occupied receiver sent no write. The ordinary user
required no service or profile database. Physical pairing behavior and the
other pairing workflows remain open.


## Receiver rejection reasons

While polling the connection count after Open, the legacy adapter receives
short `0x4A` pairing-lock reports from receiver address `0xFF`. It recognizes
closed-window reports with codes `0x01` (waiting timed out), `0x02`
(unsupported device), `0x03` (no free slots), and `0x06` (connecting timed
out). It still sends Close and reads every stored slot. A verified new slot
wins over the rejection notice. Receivers that send no recognized notice still
use the normal 15-second window. Notification setup follows the receiver’s
existing settings.
[Logitech notification specification](https://lekensteyn.nl/files/logitech/logitech_hidpp10_specification_for_Unifying_Receivers.pdf#page=10) ·
[Solaar notification handling](https://github.com/pwr-Solaar/Solaar/blob/e7304c4c451cc9bb4f206a914844525e67856a28/lib/logitech_receiver/notifications.py).

An ordinary-user CLI fixture sent an unsupported-device notice through real
kernel hidraw on CachyOS 7.3.8, Debian 6.12.117 and Ubuntu 6.8.0. Released
0.44 on the CachyOS fixture waited 15 seconds and reported a generic failure.
The candidate showed the reported reason in under 10 ms on all three guests.
Each run issued exactly one Open and one Close. A separate inventory read
confirmed the receiver remained empty. X11 and Wayland desktop fixtures show
the same reason after the controller moves from verification to failure, with
no profile writes. Physical receiver operation remains open.

## Desktop and daemon pairing

A successful empty inventory yields a one-use approval bound to the receiver’s
observed sysfs interface. An unchanged read keeps that approval, and reading a
different receiver leaves it usable. Start checks that connection before
launching the worker and the worker checks again before writing. The UI shows preparation,
the open window, cancellation and the stored slot when verified. The window
runs independently of ordinary service requests. Idle shutdown refuses an
active session. Explicit service shutdown requests closure and reaps the
worker. A disconnected receiver’s result is cleared instead of being shown
on a replacement with the same USB product and port.

Private X11 and Weston Wayland fixtures at 940×640 confirmed opening the
confirmation controls, backing out, starting, cancelling, retrying and
showing the stored result with no profile writes. A QEMU fixture on CachyOS
7.3.8, Debian 6.12.117 and Ubuntu 6.8.0 ran the ordinary user daemon against an
emulated hidraw receiver. It rejected stale approval after replacing the
interface metadata, a duplicate start, mismatched cancellation and idle
shutdown during pairing. The same daemon accepted the correct cancellation,
then closed a second window on explicit service shutdown. After restarting,
it completed pairing and returned the same slot from a fresh inventory.
Physical receiver operation remains open.
[Synthetic pairing window](../images/pairing-window.png).

## Remove one verified legacy slot

The legacy register adapter uses Set Register `0x80`, device pairing register
`0xB2`, action `0x03`, the chosen slot and a zero final byte. Extended
pairing information comes from Get Long Register `0xB5`, selector
`0x30 + slot - 1`. The first four bytes after the selector identify the
stored device. The Logitech register specification documents this format for
Unifying receivers. Solaar uses the same legacy command and extended serial
read and lists the receiver USB IDs in this adapter as supporting explicit
unpairing. [Device Pairing Register](https://lekensteyn.nl/files/logitech/logitech_hidpp10_specification_for_Unifying_Receivers.pdf#page=12) ·
[Extended Pairing Information](https://lekensteyn.nl/files/logitech/logitech_hidpp10_specification_for_Unifying_Receivers.pdf#page=14) ·
[Solaar receiver implementation](https://github.com/pwr-Solaar/Solaar/blob/e7304c4c451cc9bb4f206a914844525e67856a28/lib/logitech_receiver/receiver.py#L417-L419) ·
[Solaar receiver model records](https://github.com/pwr-Solaar/Solaar/blob/e7304c4c451cc9bb4f206a914844525e67856a28/lib/logitech_receiver/base_usb.py#L119-L128).

A fresh inventory yields one approval for the eligible slots on that
connection. Missing, empty and duplicate serials leave affected slots
read-only. Approval is consumed by a valid selection. The worker locks the
receiver interface and checks the product and serial before issuing one
Disconnect. It checks the other slots for a newly duplicated target serial
before sending that command. Success requires the selected slot to disappear
and the other slot records to match the inventory before the write. The worker
also rereads any extended identities it obtained from those other slots. A
changed or unreadable identity leaves removal unverified. Receivers that omit
extended identity for another slot still get the basic inventory comparison.
A timeout waiting for the acknowledgement never sends a second write. The
serial stays within the daemon. An armed macro or pending restoration of button reporting or a
profile mapping blocks removal of that slot. The service defers new automatic
button changes on a receiver with a pairing operation in progress.

Generated frames cover acknowledgement loss, unchanged or unexpected
readback, failed identity checks and which slots qualify for removal. The unprivileged daemon ran through
guest hidraw on CachyOS 7.3.8, Debian 6.12.117 and Ubuntu 6.8.0 with two
emulated slots. The first approval failed after the slot returned a new serial
for the same model. An updated approval removed slot 2 with exactly one
Disconnect and left slot 7 visible. The desktop confirmation and readback
passed at 940×640 on X11 and Weston Wayland.

The published 0.44.0 daemon reported a successful removal in a CachyOS guest
even when the remaining emulated slot changed its extended device identity
under the same name and wireless product ID. The updated daemon reported an
unverified removal on CachyOS 7.3.8, Debian 6.12.117 and Ubuntu 6.8.0. Each run
sent exactly one Disconnect. A separate CachyOS run with an unchanged peer
identity confirmed removal. These tests use kernel hidraw and an emulated
receiver.

Physical receiver validation and complete stored-slot enumeration remain open. The later [modern receiver implementation](2026-12-21-modern-lightspeed-receiver-info.md#guarded-standard-and-dual-pairing-windows) adds guarded standard and dual pairing windows, with synthetic slot readback.
[Synthetic removal confirmation](../images/unpair-slot.png).

## Pairing confirmation during automatic device reads

A desktop regression reproduced an automatic read starting during pairing
confirmation. The development build queues the confirmed action behind an
existing automatic read. While a pairing confirmation is visible or a job
is active, it defers new automatic reads and resumes them after the
confirmation or job ends. Receiver identity and one-use approval remain
checked by the service at dispatch.

The desktop state fixture checks Pair and Unpair confirmations, an open
pairing job while Gear is visible, and the next automatic read after
cancellation. It verifies that opening the Device page waits for an idle
worker before reading the initial inventory and that a failed pairing
request clears the queued status. At the minimum window size, the X11 and
Wayland fixtures hold a synthetic camera read while confirming Pair and
Unpair. They check the queued action and one matching request after the
read finishes. Physical pairing is still unverified.

## Verify queued pairing under slow screen recognition

A hosted X11 test of receiver pairing timed out its simulated 15-second
camera read while locating the confirmation button. The app sent the queued
pairing request when the held read failed, before the fixture checked the
request count. The local negative control injected eight seconds into each
OCR call made while the fixture held the read and reproduced the timeout.

The revised Pair and Unpair cases use the actual button positions found
before holding the camera read. While it is still held, each case clicks
those positions, captures the queued screen and checks that no pairing or
unpairing request has been sent. It releases the read before recognizing
the captured screen. The test still checks the exact request counts and
final simulated receiver results. Both private X11 and Weston Wayland
passed the revised cases with the same delay injection armed. Pair ran 40
commands and Unpair ran 26 on each backend. These scenarios use simulated
receivers and send no physical pairing commands.

## Selected-model legacy pairing

The development service reuses the candidate compatibility fields recovered
from the vendor model definitions and native pairing filter. The legacy
receiver still follows the independently verified register protocol above.
A positive empty inventory and the receiver USB ID determine the standard
candidate list. When candidates exist, the one-use approval requires an
exact offered choice, and the pairing window displays that model's physical
activation action. The verified newly stored slot must match both a declared
wireless PID and device type. If the receiver saved another device, the
service reports failure and refresh reveals the actual saved slot. It does
not send a removal command. The legacy CLI also offers the generic selection when no model descriptor is available.
IPC 61 extends selected-model approval to this legacy route.

A disposable UHID G305 receiver (`046d:c53f`) verified that an omitted model,
a forged G703 choice and a used approval are rejected. Cancellation closes
the first window; a fresh approval opens a second. The matching-device
fixture reports G305 slot 2 (`4074`), and the wrong-device fixture retains a
G703 slot (`4070`) and reports the mismatch. Both fixtures record exactly two
open and two close commands. The existing guarded removal fixture also passed
on CachyOS 7.3, Debian 6.12, Ubuntu 6.8 and Ubuntu 5.15. Physical receiver
acceptance remains open.

## Pairing command through the service

The terminal command now opens an ordinary service session with
`pairing-start RECEIVER_ID MODEL_ID --confirm`. It obtains the same approved
choices as the desktop and starts only the exact offered model. A generic
empty legacy receiver with no compatible descriptors still accepts the
shorter `pairing-start RECEIVER_ID --confirm` form. Model IDs are available
in the error when a required selection is missing or incompatible. The
command follows the service's job identifier and receiver selection, reports
the selected model's action once the window opens, requests cancellation on
SIGINT or SIGTERM, and returns only the independently verified slot as JSON.
The direct register-based mutation wrapper was removed, so the terminal uses
the service's existing live protocol routing and connection-bound approval.
The direct inventory and raw information reads remain available.

The disposable kernel guests used the shipped terminal command as the
ordinary guest user. A restricted G305 receiver exercised a cold CLI daemon
launch, required-model and incompatible-model errors, SIGINT cancellation,
verified success, wrong-model failure and denial of a second attempt on an
occupied receiver. Modern fixtures exercised standard and dual targets,
including a high-rate receiver's activation prompt and SIGTERM cancellation,
then matching or wrong-device results through the CLI. All command traces
retained the expected open/close counts and distinct acknowledgement IDs.
Both suites passed on CachyOS 7.3, Debian 6.12, Ubuntu 6.8 and Ubuntu 5.15.
Physical receiver acceptance remains open.
