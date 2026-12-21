# Modern LIGHTSPEED receiver capacity

The Windows reference is G HUB 2026.8.1032159, `lghub_agent.exe`, SHA-256
`fee879d9c091fd0d585e68dbb1b044ec9c35d3805b7e82978eda33cfa4bac9fc`.
The preferred image base is `0x140000000`. This extends the earlier
[feature 0x1894 trace](2026-12-12-lightspeed-pairing-reference.md).

The receiver information reply parser at RVA `0x1f45d30` stores the
big-endian word at `0x1f45e0f`, byte 2 at `0x1f45e1c` and the big-endian
32-bit field at `0x1f45e46`. At `0x1f45ead` it transfers the resulting
packed value to offset `0x198` of the completion state.

The transceiver pairing-information consumer at `0x1875fd0` calls the
feature method through its interface at `0x1876043`. It loads that same
completion field at `0x1876075`, shifts it right by 48 bits at `0x187607f`
and tests the resulting byte at `0x18760b8`. For a nonzero byte it writes
the zero-extended value to `Receiver_Interface_Data` offset `0x5c` at
`0x18760bf`.

The embedded protobuf descriptor at file offset `0x4073a49` identifies
`pairing_slots` as field 9 of `Receiver.Interface.Data` with type `uint32`.
The generated parser at `0x143ed2d` recognizes tag `0x48` and the serializer
at `0x143f05c` checks the value at offset `0x5c` before emitting field 9.
These independent code paths identify reply byte 2 as the receiver's
reported pairing capacity. A zero value is unspecified in this report.

The full executable's REA Ghidra autoanalysis exceeded its startup deadline.
REA/Ghidra 12.1.4 then successfully assembled three byte-identical slices
of the pinned PE and decoded the six selected instructions at their original
virtual addresses. The slices cover RVA ranges `0x1f45d30..0x1f45ec0`,
`0x1875fd0..0x18760d0` and `0x143ee60..0x143f0a0` (end exclusive).
The static evidence above is independently reproducible using disassembly
and the embedded descriptor. The unused numeric fields remain available in
the original byte order.

Logilux reads this capacity in `pairing-receiver` and in ordinary HID++
receiver reads when the root USB endpoint identifies as a receiver and
advertises feature `0x1894`. The desktop keeps that observed receiver
selectable alongside its children and displays the returned capacity.
The slot range, empty-slot response,
compatibility and modern pairing transactions still require corroboration.
The local PRO X 2 receiver does not supply a physical `0x1894` reply.

## Verification

The Rust transport fixtures verify the feature request, two getter replies,
nonzero and unspecified capacities, and absence of the feature. The registry
fixture verifies that capacity remains on the root when a child responds
and that changing the HID path retires the reading. The workspace passed
1,278 tests, and strict Clippy and the desktop build passed. Synthetic X11
and Wayland runs displayed the two-slot capacity, cleared it on disconnect
and reread it on reconnect without issuing a pairing or profile mutation.
The existing legacy pairing-inventory scenario passed on both backends as well.
[Device page screenshot](../images/modern-receiver-capacity.png).

## Responding slot inventory

The function 6 reply parser at RVA `0x1f45350` verifies the 13-byte reply and
slot echo. At `0x1f4542c` it stores the big-endian word from reply bytes 2–3
in the typed response; at `0x1f45445` it stores reply byte 6. The
`AccessoryBus::get_pairing_info` continuation at `0x212e2f0` maps the word
to DWORD offset 8 of `PairingInfo` and byte 6 to DWORD offset 0. The third
DWORD comes from byte 4 and its meaning remains open. Independently, the
HID++ 1.0 `read_pairing_info` parser at `0x2212af0` writes the legacy
wireless product ID to the same offset 8 (`0x2212bd4`) and device type to
offset 0 (`0x2212be4`). The public [Logitech HID++ 1.0 receiver specification](https://lekensteyn.nl/files/logitech/logitech_hidpp10_specification_for_Unifying_Receivers.pdf#page=13)
identifies these two legacy fields. This establishes the modern fields'
meaning through the shared native structure. We retain the full original
device type byte and wireless product ID in the CLI output.

`AccessoryDevice::pairing_info` passes its object field at offset `0x218`
into the accessory bus pairing query at `0x2124606..0x2124619`. The native
`AccessoryDevice::write` handler copies the same field into HID++ packet
byte 1 at `0x2126d4b..0x2126d53`, establishing the relation between the
responding HID++ address and pairing slot. REA/Ghidra assembled the five
corresponding bounded slices of the pinned image and decoded the selected
instructions.

The receiver notification feature `0x1895` also has a `getConnectionState`
method at `0x1f48cc0`. It sends function 1 with an empty request, then the
parser at `0x1f50980` requires two bytes and copies them into the typed
connection-state object. The meaning of those bytes and the complete
notification-based stored-slot enumeration remain unresolved.

The Device page requests a fresh receiver scan and reads functions 5 and 6
for each responding child address in the existing HID++ endpoint scan
(indices 1–6), preserving the existing legacy workflow.
Each slot reply must identify the requested slot. The service verifies the
USB receiver connection before and after the root reads, and rejects an
incomplete summary. The page labels this inventory **Responding paired
devices** and permits refresh. Stored pairings for sleeping devices,
additional slot addresses and modern pairing mutations still require
protocol evidence and physical acceptance.

### Inventory verification

The full workspace passed 1,281 tests, strict Clippy and the desktop build.
The modern synthetic X11 and Wayland runs each processed 11 commands
with exactly three pairing inventory requests, covering page entry, refresh
and reconnect. Both legacy regressions processed 23 commands without
errors. The screenshot above shows the responding slot and wireless PID.

A disposable QEMU guest running CachyOS 7.3.9-2 used UHID and real kernel
hidraw with an ordinary guest user. Its emulated receiver reports capacity
2 and responds only at HID++ addresses 2 and 5. The CLI exposes the typed
slot fields, and the public daemon returns both stored summaries without a
mutation approval. A second inventory with an incorrect slot echo fails
without returning a partial inventory. The fixture accepts only the expected
read operations, verifies their exact sequence and shuts down the private
guest service. The reproducible command is documented in
[CONTRIBUTING](../../CONTRIBUTING.md#kernel-level-modern-receiver-inventory).
No physical modern receiver was available for acceptance.

### Reuse automatic reads

The full receiver poll already observes responding child indexes. It now
reads those slot summaries within the same operation deadline and returns
the inventory with the root state. The desktop reuses this response and
retains the last successful rows during a further read on the same
connection. Explicit Refresh independently verifies the USB root and
feature, then performs only HID++ pings before reading the matching stored
records. It leaves full child settings collection to ordinary device polls.
The direct inventory request also works for an uncatalogued USB receiver
when its live root advertises `0x1894`.

The full workspace passed 1,281 tests, strict Clippy and the desktop build.
The reproducible CachyOS guest issued the first inventory request before
ProbeDevice, then verified the same slot summaries in the normal root read.
The exact request sequence confirms that only ProbeDevice reads the
children's device type. Both X11 and Wayland processed nineteen commands
and retained the existing rows while a live read and an explicit inventory
refresh were held. The only explicit PairingInventory request in each native
scenario came from the Refresh pairings action.

## Receiver arrival announcements

In the pinned native executable, `Feature1895ReceiverNotifications::onFeatureReport`
starts at RVA `0x1f47b00`. Event 1 checks for at least five payload bytes
at `0x1f47b61`. It reads the slot index at `0x1f47b80`, protocol at
`0x1f47b87`, low four bits of the info byte at `0x1f47b9f`, and little-endian
wireless product ID at `0x1f47baf..0x1f47bbb`. The diagnostic string at
`0x417f080` confirms these field names. The native connection handler passes
the inverse of bit 6 of the info byte at `0x1f47d05..0x1f47d0c`. Event 0
requires two bytes at `0x1f47f28`, copies the slot and disconnection type at
`0x1f47f5f..0x1f47f6d`, and treats type 2 specially at `0x1f47fa4`.
The handling of the explicit removal type is established below; the other
type values remain unnamed.

The native `fakeDeviceArrival` method begins at `0x1f48ef0`. Its empty
payload is built at `0x1f49030` and function 2 is passed at `0x1f49034`
before dispatch at `0x1f4903e`. REA/Ghidra assembled the three byte-identical
bounded slices and decoded the selected instructions.

Logilux requests function 2 when the selected modern root advertises feature
`0x1895`. It collects matching asynchronous arrival announcements before
and for up to 350 ms after the acknowledgement. The collection bound is a
Logilux implementation choice; the native response does not establish a
complete snapshot. It merges announced slot indexes with responding HID++
addresses and checks each stored `0x1894` wireless PID against the announcement
if available. An explicit type-2 departure invalidates an earlier slot
observation in the same window. Other departures retain eligibility for a
verified stored record. A receiver rejection of the arrival request retains the original
responding-slot inventory. A transport failure or inconsistent stored record
returns an error. The request neither opens a pairing window nor modifies
a saved pairing. The UI now labels the result **Observed paired devices**.
Complete stored-slot enumeration and physical modern receiver acceptance
remain open.

The full workspace passed 1,283 tests, strict Clippy and the desktop build.
The generated transport regression checks notices around the acknowledgement,
ignores a different feature and rejects a conflicting stored PID. A
disposable CachyOS 7.3.9-2 guest verified the unprivileged daemon read of a
slot outside the responding 1–6 scan, including the actual UHID reports
arriving on both sides of the acknowledgement. It rejected the subsequent
incorrect slot echo. The X11 and Wayland fixtures each processed 22 commands, preserved the
prior rows while both manual read requests were held, displayed the
additional sleeping slot after reconnection and issued no mutation.

## Receiver model identities and pairing families

The pinned G HUB core package includes a separate receiver manifest under
`data/receivers.json`. All five indexed files were available: one plaintext
definition and four public-key capsules whose decoded SHA-256 values matched
their headers. They identify ten physical USB receiver products:

| USB product IDs | Receiver family |
|---|---|
| c539, c53d, c53f | LS1 |
| c53a | LS_HYBRID |
| c541, c543, c545, c547, c54d | LS2 |
| c54f | LSX |

The c547 definition has several extended-model variants under the same USB
ID, so Logilux uses a generic receiver name. Additional DEVIO and HIDIO
interface IDs appear in the definitions. Only the ten physical USB product
IDs above are included in the receiver catalogue.

The receiver definition plaintext SHA-256 values are:

| Definition | SHA-256 |
|---|---|
| 0001 | `268ff0af92c98b238766f1634c87ba76d34be1b5ba4c70eecce9c22734890e84` |
| 0002 | `1f11d23bdbad743a4aab3ca48e622ea3e419043b7f7432a65b11c5a1f36f5c3b` |
| 0003 | `b5699eea7c59896afdb7d2818c51858d3381e6d2c9e803be9455aa82f62ea346` |
| 0004 | `4c176105474bfbdcf91a194e325fe41358d51860d4b25f6d232c3fc55b702c6d` |
| 0005 | `e58624879b1c24aba28aad4d23043bb803ed902d49ce606bfec274da16330042` |


The reference pairing service checks a model-specific pairing value before
accepting the LS2 compatibility request. REA/Ghidra assembled two bounded
slices at native VAs 0x14174ec30–0x14174f7c1 and
0x14174fc00–0x14175091d, and decoded the eight selected instructions.
The tests at 0x14174f026–0x14174f036 and 0x1417500c0–0x1417500c8
lead to the explicit unsupported-model error when the requested mode is
3 and the model value differs from 1. This corroborates the existence of
model-specific eligibility; it does not establish a general pair/remove
transaction or a receiver's complete compatible-device set.

Logilux normalizes those physical receiver identities and pairing families.
Discovery requires a matching observed physical USB parent. The receiver
remains selectable alongside linked children. A paired child retains its own
reported name, kind and connection identity. A receiver root which exposes
a peripheral endpoint uses the reported peripheral type.
The Receiver category and Device page show the recorded family. Live pairing
capacity, inventory and control eligibility continue to derive from the
existing runtime protocol path. Receiver models alone cannot authorize a
pairing change. Physical acceptance of c543 and c54f and opening modern pairing windows remain open.


## Selected slot removal

The pinned native AccessoryBus removal caller dispatches one slot byte through
feature `0x1894` function 4 at RVA `0x21367a2` and checks the same slot byte in
the acknowledgement at `0x21367d4–0x21367e8`. This is the traced operation in
[the pairing reference](2026-12-12-lightspeed-pairing-reference.md#pairing-change-request-evidence).
Logilux first reads the observed inventory and the three slot records from
functions 5, 6 and 7. Only records whose summary matches the observed slot are
eligible for an explicit, one-use approval. The service binds the approval
to the connection's HID directory identity and USB parent when present,
the feature index and version, and the complete parsed name and information
records. It repeats these reads on the selected root before sending function 4
once. Connection changes and mismatched records prevent the write. A missing
or mismatched acknowledgement ends the operation and requires refresh.
The service reserves the command software ID in the existing connection-bound
HID++ journal before opening the command handle. A missing matching reply
retires that ID, and a fresh approval uses a distinct available ID even after
a daemon restart. A wrong slot echo is ignored while waiting for the matching
reply. Exhausting the available IDs requires reconnecting the receiver.

The follow-up function 6 read distinguishes the previous information record,
a different record, a receiver rejection and an unavailable or malformed
response. Logilux then attempts a fresh observed inventory and presents the
acknowledgement separately from these observations. No assumption is made
about whether a rejected read establishes an empty stored slot. Modern
pairing-window operations, complete stored inventory and physical acceptance
remain open.

Three generated transport tests verify the exact function 4 request, slot
echo, absent acknowledgement without retry, all three changed slot records,
feature index and version changes, and a rejected connection check. A
kernel-level fixture exercised the ordinary user-session daemon on CachyOS
7.3.9-2, Debian 6.12.117, Ubuntu 24.04 6.8.0-155 and Ubuntu 22.04 5.15.0-208.
It checks the exact request sequence including the final inventory, rejects
an invalidated approval before the write and a used approval afterward, and
observes the other two slots after a simulated removal.
The 0.72.0 review follow-up holds back the first removal acknowledgement,
restarts the daemon, and delivers only that stale same-slot reply during the
second request. The old implementation falsely reported an acknowledgement.
The corrected build rejects both uncertain attempts, then accepts the actual
third reply with a distinct ID. All four guest kernels verify the three
separate command IDs, the preserved records until the third operation, and
the two retained slots afterward on the uncatalogued and overlapping modern
receiver fixtures.

The native X11 and Wayland removal scenarios each processed 22 commands,
with 17 and 18 requests respectively. They confirm that an independent
HID++ read preserves the current removal approval, Back dismisses the
confirmation, one removal request is issued, and the acknowledgement and
remaining observed slot are displayed. A subsequent refresh retires the
old approval. Eight additional modern and legacy receiver scenarios completed
222 commands and 157 requests. All ten workflows removed their temporary
state, reported no errors and accessed no physical hardware.


## Live pairing protocol selection

A USB ID in the register-based receiver list can also expose the modern
pairing feature. Logilux now queries `0x1894` on the observed root before
selecting the route for these IDs, including on a cold daemon. An advertised
feature takes the modern inventory and removal path. Older receivers can
reject the HID++2 ping; the fallback still requires a positively verified
register inventory on the supported physical interface. The service remembers positive modern discovery against the observed physical
USB connection, including when a cold daemon receives an explicit inventory
request before any full probe. If the next feature query fails on that same
connection, it reports the error without silently switching protocols. A successful modern discovery
retires a previously issued legacy approval. The inventory response carries
the verified protocol so the desktop presents the appropriate controls.
The legacy CLI pairing-window command refuses a live modern feature.

Further REA/Ghidra analysis assembled two byte-identical slices of the pinned
executable and decoded eleven selected instructions. The native
`AccessoryBus::paired_devices` routine at RVA `0x2132ad0–0x2132da8`
invokes the hub device's interface entry at `+0xb0` at `0x2132b58–0x2132b8f`.
The returned vector's size is calculated at `0x2132bd3–0x2132bdb` and the
log at `0x41b8048` distinguishes the returned device count from the bus's
known device count. That query is evidence for an observed-device collection,
not a complete stored-slot report. The `0x1895` connection-state parser at
RVA `0x1f50980` requires two bytes at `0x1f50a4e`, reads both at
`0x1f50a58–0x1f50a5b`, and packs the second into the high byte at
`0x1f50a99–0x1f50a9d`. The field semantics and a guarantee of an empty
stored slot still need corroboration. Modern pairing-window changes remain
open.

The disposable kernel fixture now tests the uncatalogued `046d:eeee` endpoint
and an overlapping register-based ID `046d:c541` with an emulated modern
feature. Both are detected before the daemon's first full HID++ read, and
both use the same guarded removal transaction. The overlapping fixture
also verifies that the ordinary receiver probe supplies the observed inventory
and that legacy CLI pairing-window access is rejected. A separate register-based
`046d:c539` guest fixture rejects the HID++2 root ping, reports its stored
pairings using the existing registers, rejects a changed device identity,
and verifies one selected-slot removal and the other retained device.
All three receiver scenarios passed on CachyOS 7.3.9-2, Debian 6.12.117,
Ubuntu 24.04 6.8.0-155 and Ubuntu 22.04 5.15.0-208 kernels. These are emulated
USB HID transactions through real guest hidraw devices. No physical overlapping
receiver was available for acceptance.

Fourteen native X11 and Wayland receiver/catalogue workflows processed 342
commands and 242 requests with no fixture errors, physical writes or retained
state. In the two overlapping-ID workflows, the automatic read initially
omits the feature and the explicit inventory response selects modern pairing.
A later independent HID++ read retains the same eligible approval. The existing
legacy inventory, pair and remove workflows still pass.

The overlapping-ID guest now rejects a feature query immediately after the
first cold inventory. The daemon reports that modern query failure and does
not send legacy register commands. This passed alongside the legacy fallback
on all four kernels with IPC 58. A focused registry test also preserves the
positive observation through a child HID interface rebind on the same USB
parent and retires it when the physical parent changes. Six additional
native desktop flows cover the cold overlap, changed confirmation and legacy
removal on X11 and Wayland (130 commands, 92 requests, no fixture errors,
physical writes or retained state).


## Discover additional announced endpoints

The existing native `AccessoryDevice::pairing_info` and `AccessoryDevice::write`
traces associate the announced slot with the HID++ packet address. Logilux
now follows that address for an additional slot after the notification and
stored pairing record agree. The normal 1–6 scan remains available, and the
reported capacity is still a count rather than the largest slot address.

The receiver probe attempts additional observed addresses within its existing
read deadline, after the inventory has been assembled. An extra Gear endpoint
needs a successful HID++ ping and stable unit identity, both before and after
reading settings. The receiver connection is checked throughout. An unavailable
or unidentifiable endpoint is kept in the observed pairing inventory, and the
receiver remains selectable. The desktop accepts an additional child in a root
reply only when that reply also contains the matching modern inventory.
Direct reads and saved per-device settings continue to verify the exact unit
identity when addressing the child. Physical modern receiver acceptance remains
open.

The emulated uncatalogued receiver exposes an awake keyboard at slot 7.
The ordinary daemon returns a Gear endpoint with its independently read
20-character hexadecimal unit identity. A direct read of that endpoint succeeds through
the actual unprivileged HID++ ownership listener, and another read rejects
a changed unit identity. The overlapping `046d:c541` receiver announces
its sleeping slot 7 without yielding a new Gear endpoint. Both modern cases,
including guarded slot removal, and the separate legacy receiver fixture
passed on CachyOS 7.3.9-2, Debian 6.12.117, Ubuntu 24.04 6.8.0-155 and
Ubuntu 22.04 5.15.0-208. The shared claim-listener helper passed the existing
HID++ assignment guest, including its listener restart and account-change
cases, on CachyOS. All 1,331 workspace tests (73 ignored integration
contracts), strict Clippy, native build and workflow validation passed.

The new X11 and Wayland fixture navigates the announced child in Gear,
reads it explicitly and returns to the receiver's pairing inventory. Six
additional native regressions cover the modern and legacy inventories and
removal. All eight flows processed 172 commands and 126 requests without
fixture errors, physical writes or retained state.
[Synthetic Gear list](../images/announced-endpoint-gear.png) ·
[Synthetic child Device page](../images/announced-endpoint-device.png).

## Pairing target metadata and method selection

The earlier pass over decoded capsule files contained `capabilities.receiverPairing`
records for 21 exact mice or keyboards among the 160 existing Catalogue
entries. Twenty declare `LS2` and one declares `LSX`. The later pass below
also covers the plaintext device manifests and adds 16 records.
Their activation action describes either a power cycle, a held connectivity
button or a held LIGHTSPEED button. Four additional variant model IDs in the
reference definitions do not have standalone Logilux catalogue entries; their
records have not been attributed to unrelated identities. No new model
identities were added. The native application separately queries compatibility
between a receiver and the selected target, in agreement with the
[official pairing workflow](https://support.logi.com/hc/en-gb/articles/4410826049303-Using-the-Device-Pairing-Tool-in-G-HUB).

The pinned executable's embedded pairing protocol descriptor at file offset
`0x44f46ef` names method value 1 Standard, value 2 Unifying and value 3 Dual.
The receiver interface method at VA `0x141879000` compares the method with 1
at `0x141879074` and calls the bus vtable slot `+0x40` at `0x141879084`.
It compares with 3 at `0x14187908b` and calls slot `+0x48` at `0x14187909f`.
The AccessoryBus vtable at VA `0x1441b7b40` maps those slots to the previously
traced normal and LS2 open methods. This links the two high-level pairing
methods directly to the respective `0x1894` function 2 payloads `01 00 00`
and `07 00 00`. The receiver interface also passes `20000` to another
method after dispatch at `0x1418791ef`; that call's timer ownership requires
further confirmation before treating it as the hardware window duration.

The `0x1894` notification handler at VA `0x141f3e0f0` accepts event selector
zero, requires three payload bytes, and reads lock state, error and the third
byte. Lock state is true on byte value 1. This establishes the wire selector
and the event boundary. It does not establish that a closed event proves a
particular device was stored. Firmware-specific acceptance, complete
compatibility and the observed-versus-stored inventory boundary remain open.

The Catalogue now shows the normalized pairing family and physical activation
instruction for the matching model. Connected Device details reuse the same
model record. The family code is searchable without treating it as a complete
compatibility matrix. The existing receiver controls still require live feature
and connection evidence.

REA/Ghidra assembled the two bounded native slices and decoded the eleven
selected dispatch and lock-event instructions. The workspace passed 1,335
tests (73 ignored integration contracts), strict Clippy and the native build.
The two generated native X11 and Wayland workflows each completed 23 commands
and eight requests. They showed the three different activation actions,
searched the LSX model, confirmed no invented pairing entry on the StreamCam,
and displayed the matching G502 X Device details. No physical writes,
pairing mutations, fixture errors or retained temporary state were reported.


## Guarded standard and dual pairing windows

The service uses the native method mapping established above. For standard
pairing, it sends feature function 2 with exactly `01 00 00`; the dual form uses
`07 00 00`. Both require the matching payload echo. A selector-zero closed lock
notification may end the local 20-second observation window only after an
open notification has been observed. The matching command acknowledgement
alone does not authorize an unsolicited closed event. Missing open
notifications use the existing bounded wait or cancellation. Every
acknowledged open must also receive a function 3 close acknowledgement. An
uncertain open or observation failure retires the command ID and uses a
distinct available ID to request close on the original verified connection.
The existing durable command-ID journal covers the operation across service
restarts. An uncertain close is reported and the service does not silently
retry the open.

The ten receiver records now include their declared mouse or keyboard role.
Standard candidate selection requires the LS2 or LSX family, the receiver
role, a reported capacity, and an empty observed inventory. Dual selection
requires an eligible LS2 keyboard receiver, a single observed keyboard, and
capacity for two devices. The candidate mouse list is intersected with the
[vendor dual-device list](https://support.logi.com/hc/en-001/articles/7707694960663-Connect-two-LIGHTSPEED-devices-to-one-receiver-using-the-Device-Pairing-Tool).
The catalogue's wireless product IDs and declared device kind determine the
expected follow-up identity. These candidates do not reconstruct the complete
native compatibility query, and an empty observed inventory can omit a sleeping
device. Confirmation explicitly covers that possibility.

IPC 60 carries the selected model, activation action, method and one-use
approval. Before opening, the service rereads the receiver feature, capacity,
connection and previously observed identities. After confirmed closure, it
checks those identities again and requires one new observed slot with a
matching wireless PID and device type. A different target or changed previous
record fails the operation. Status describes the observed selected device;
complete stored-slot enumeration and physical acceptance remain open.

The workspace passed 1,337 tests (73 ignored integration contracts), strict
Clippy, the native build and formatting. Emulated receivers in disposable
CachyOS 7.3.9, Debian 6.12.117, Ubuntu 24.04 6.8.0 and Ubuntu 22.04 5.15.0
guests exercised the unprivileged service through kernel hidraw. All four
verified standard and dual windows, cancellation, lost-open acknowledgement
cleanup, stale pre-open closed events, explicit close, selected target
observation, wrong-target rejection and distinct command IDs. They also
passed the previous modern sparse-slot and selected removal cases. A CachyOS
legacy receiver regression passed. Four native X11 and Wayland model-selection
flows completed 102 commands and 92 requests without fixture errors, physical
writes or retained temporary state. The existing legacy pairing and modern
removal workflows passed a further 124 commands and 94 requests on both
desktops, with the same clean receipts.

The later review fixture sends the new command acknowledgement, a delayed
closed notification from the earlier window, and then the genuine open
notification after a 400 ms observation delay. The previous binary sent a
close command during that delay, which the emulated receiver detected and
rejected. The corrected service ignores the stale closed notification until
an open notification has been seen. The first fixture attempt also omits its
open notification and verifies cancellation still closes the window. The
combined compatibility candidate passed all four disposable kernel guests
with this ordering, including dual, standard, wrong-target and missing-open
cancellation paths. The 1,337-test workspace (73 ignored integration
contracts), strict Clippy and native build passed.
[Synthetic dual confirmation](../images/modern-pair-confirmation.png) ·
[Synthetic open window](../images/modern-pair-window.png) ·
[Synthetic selected device](../images/modern-pair-observed.png).


## Native receiver target filter

The embedded pairing protocol and the reference desktop request confirm
that `/receivers/compatible_devices` takes a receiver ID and pairing method.
The response contains the compatible model details, pairing info and wireless
capabilities. The native method at VA `0x14174fc00` implements the receiver-to-
model query. At `0x1417502bd` it skips definitions lacking the pairing record.
The copies at `0x1417502e5` and `0x141750316` use the RTTI-identified
`Capabilities_ReceiverPairing` and `wireless::Capabilities` records. The
protobuf descriptors map receiver family values LS2 to 3 and LSX to 5,
and the device type values keyboard to 1 and mouse to 2.

The `Receiver_Metadata` serializer at `0x14138d430` writes offsets 0x10,
0x11 and 0x12 as fields 1, 2 and 3. The matching descriptor identifies them
as restricted devices, chargepad and 2 kHz support. The `wireless::Capabilities`
serializer at `0x141461c70` writes offset 0x10 as field 1, which the descriptor
identifies as 2 kHz support. Its copy operation at `0x1415f2b30` copies this
field into the local wireless record. At `0x14175034f` and `0x141750355`, the
compatibility query uses the receiver's 2 kHz flag and candidate's 2 kHz flag;
for ordinary non-chargepad receivers the failed requirement excludes a
standard candidate at `0x1417503e3`. The family comparison at `0x14175039d`
requires the declared receiver family unless a hybrid-receiver case applies.
The dual path requires a keyboard receiver at `0x1417500c5` and a mouse model
at `0x1417503f0`. It shares the family check. Restricted receivers and the
other receiver-specific cases require additional predicates and are outside
the current LS2/LSX pairing window scope.

The hash-verified receiver definitions mark c54d (LS2) and c54f (LSX) with the
2 kHz requirement. Seven normalized model definitions with pairing descriptors
also declare `wirelessSupport.supports2khz`. Logilux records the boolean for
both sides of the comparison. The c54d standard candidate set now excludes
ordinary LS2 mice that lack the flag, including the G502 X. It includes six
models, while the LSX c54f retains the PRO X3 SUPERSTRIKE. The LS2 keyboard
receiver candidate rule uses the recovered family and mouse-type conditions
and all thirteen known matching mice, replacing the first implementation's
nine-model published-list subset. The exact observed receiver inventory,
positive capacity and one-use approval remain required. These predicates
cover the known unrestricted receiver definitions in this development path.
Physical firmware acceptance, complete stored inventory and other receiver
families remain open.

REA/Ghidra opened and assembled the four focused native slices and inspected
22 selected filter, serialization and copy instructions. The workspace passed
1,337 tests (73 ignored integration contracts), strict Clippy and the native
build. Four disposable Linux kernel guests verified the exact c54d candidate
set and rejected an explicit unapproved G502 X choice before opening, then
paired the emulated G305 X SUPERLIGHT. They also verified the thirteen LS2
mouse candidates on c541, both previous pairing methods, stale acknowledgement
cleanup, cancellation and wrong-target rejection. Two X11 and Wayland native
model-selection workflows completed 40 commands and 35 requests with clean
fixture receipts. [2 kHz candidate list](../images/modern-high-rate-candidates.png)
· [G305 X activation](../images/modern-high-rate-confirmation.png).


## Complete plaintext and decoded pairing descriptors

The previous normalization read the decoded capsule output directory, which
omitted the already-plaintext source files. Reading both forms from the same
pinned core package gives 37 exact catalogue model descriptors. Sixteen come
from the plaintext files `devices_0001.json`, `devices_0002.json` and
`devices_0007.json`. The complete available set includes 12 LS1, 24 LS2 and one
LSX model. No standalone catalogue identity is added. G305 and G613 declare
receiver PIDs 50495 (`046d:c53f`) and 50493 (`046d:c53d`) respectively. Those
receivers' metadata declares restricted devices. The POWERPLAY embedded
receiver `046d:c53a` declares the hybrid family and `isChargepad`. The source
records distinguish true charging-pad compatibility from the explicit false
flags on G305 X and PRO X3 SUPERSTRIKE.

The native receiver-to-model filter at `0x141750115` detects the hybrid family
(value 4), and `0x141750322` calculates the candidate's LS1/LS2 family range.
The branch at `0x1417503a5–0x1417503b1` permits the hybrid case when the
candidate is within that range. Receiver metadata byte 0x11 is the chargepad
flag, as established by its serializer and descriptor. The filter at
`0x1417503d1` requires candidate capabilities byte 0x19e when that flag is set.
The capabilities serializer at `0x141453b23–0x141453b28` emits that byte as
field 42 (`chargepad_compatible`). The pairing descriptor serializer at
`0x14143ff02–0x14143ff07` emits offset 0x14 as field 2 (`receiver_pid`). The
`Receiver_Info_Basic` copy at `0x14179936e–0x141799374` transfers the receiver
PID to offset 0x28, and its serializer at `0x1414467f9–0x1414467ff` emits that
field as field 5. The native restriction at `0x14175040f–0x141750419` compares
the target receiver PID with the receiver's actual PID whenever the receiver
is restricted or the model declares a PID. REA/Ghidra assembled five focused
slices and inspected twenty selected instructions. These predicates extend
the normal model chooser to the known LS1 and hybrid roles when the live
receiver advertises `0x1894`.

The standard model chooser now offers the G305 only on c53f and G613 only on
c53d. The ordinary LS1 mouse receiver c539 has ten candidate models. The
eligible dual LS2 list grows to fifteen mouse models, including G303 SHROUD
EDITION and the original PRO X SUPERLIGHT. The POWERPLAY modern receiver
has seventeen eligible LS1/LS2 models, with explicitly incompatible or
missing charging-pad flags excluded. The known c54d 2 kHz filter is unchanged.
The receiver must still report capacity and an appropriate observed inventory
before an approval is created. Both legacy and modern POWERPLAY confirmation
include the physical receiver disconnection step described in the
[official POWERPLAY pairing workflow](https://support.logi.com/hc/en-001/articles/360023352113-Pairing-POWERPLAY-charging-system-with-a-compatible-gaming-mouse).
Physical receiver acceptance, complete stored inventory, models in unavailable
source capsules and additional receiver-specific workflows remain open.

The workspace passed 1,338 tests (73 ignored integration contracts), strict
Clippy and the native build. Four disposable kernel guests verified the exact
POWERPLAY and G305 receiver candidate sets, rejected an incompatible target
before opening, observed the selected G703 and G305 after confirmed closure,
and passed the previous LS2/LSX, dual, cancellation and lost-acknowledgement
scenarios. Eight native X11 and Wayland fixtures exercise the model details, long model
chooser, 2 kHz filter and both POWERPLAY confirmation paths. They completed
170 commands and 101 requests with no fixture errors, physical writes or
retained temporary state. The synthetic screenshots
show the [G305 receiver restriction](../images/pairing-target-restricted.png),
[G703 chargepad compatibility](../images/pairing-target-powerplay.png),
[POWERPLAY choices](../images/powerplay-candidates.png),
[modern confirmation](../images/powerplay-confirmation.png) and
[legacy confirmation](../images/legacy-powerplay-confirmation.png).

## Distinguish accessory removal from disconnection

The native event-zero receiver notification handler reads its second payload
byte into `r15b` at VA `0x141f47f68`. At `0x141f47fa4` it compares that byte
with 2 and branches past the accessory-removal block at `0x141f47fa8` for
other values. On the removal branch the observed slot is passed in `r9d`
at `0x141f48141`; the call at `0x141f481be` targets `0x142132db0`. The
callee's logging instructions at `0x142132def`, `0x142132df6` and
`0x142132e62` resolve to strings identifying `AccessoryBus::perform_removal`
and unplugging a known slot. The common event publication path resumes at
`0x141f48276`. REA/Ghidra decoded eleven selected instructions in the two
byte-identical native slices (`0x141f47b00..0x141f48390` and
`0x142132db0..0x14213304a`, end exclusive) of the pinned Windows executable.

Logilux now retains a previously announced slot when it receives any other
disconnection type, and still verifies its stored record independently. Type 2
excludes the slot even when it responded to a ping earlier in the same
inventory. A later arrival replaces that removal observation. The automatic
receiver read also excludes the retired child from its refreshed Gear
inventory. This keeps reported sleeping pairings eligible for readback and
retires removal eligibility for a slot explicitly reported as removed.
Complete stored enumeration and physical modern receiver acceptance
remain open.

The UHID receiver fixture announces a sleeping slot, sends a non-removal
disconnection, and verifies the stored name and wireless PID. A separate
endpoint answers the initial ping and is removed by a type-2 notice; the
daemon must omit it from the stored inventory and from the refreshed Gear
snapshot. The modern G305 pairing-window fixture also exercises a newly
paired device that no longer responds to child pings. Its arrival and
ordinary departure leave the verified new slot available to the terminal.
The transport checks additionally exercise a new arrival replacing a prior
removal and reject a mismatched reported identity.
The modern UHID suite with these cases passed on CachyOS 7.3, Debian 6.12,
Ubuntu 6.8 and Ubuntu 5.15. Workspace tests, strict Clippy and the native
build passed. The X11 and Wayland extended-receiver and removal flows
completed 76 commands and 58 requests with clean receipts.
