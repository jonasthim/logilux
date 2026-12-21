# HID++ onboard profile backup

The service opens the selected, current HID++ connection and discovers feature
`0x8100` before reading. It reads memory layout 1 using the device's reported
sector size and user directory at `0x0000`. It validates the directory and
each referenced sector with CRC-16/CCITT-FALSE, then checks the directory and
device connection again. The 16-byte requests stay within each sector, including
the overlapping final read of a 255-byte sector.

The JSON archive contains the model and USB IDs, format IDs, complete directory,
and each slot's address, raw flag and sector bytes. A blank user directory,
unsupported layout, checksum failure or interrupted read returns an error.
Only the stored user directory and profile sectors are collected. Factory
profiles and separate macro storage are outside the archive. The flag is
preserved as raw data because its meaning varies across references. The device
reader is read-only. Exporting a local draft is available for G-SHIFT layouts
that the reader can decode. Restoring or applying a draft to device memory
requires a separate write and readback workflow.

The service checks the device connection before and after the operation.
The desktop processes queued topology changes before accepting an onboard
or firmware reply. A reconnect during the read invalidates the response
and requires a fresh read before copying a backup.
The directory re-read and checksums can detect changes during capture.
A writer that updates a profile sector without changing the directory can
still produce a checksum-valid capture while the read is in progress.
Obtain backups while other tools are idle.

The Rust fixture exercises the actual request framing with generated sectors.
It checks the two supported chunk layouts, exact raw bytes, directory bounds,
checksum failures, changed data and truncated or interrupted replies. The
CRC fixtures were generated independently with Python's `binascii.crc_hqx`.
Private X11 and Wayland runs each passed 20 desktop commands, including the
exact clipboard JSON, read failure and reconnect. The CLI client accepted valid
JSON and returned errors without writing to stdout on a mismatched response or
failed checksum. Physical hardware acceptance is pending. The development host
provided a StreamCam and PRO X 2 LIGHTSPEED during this check.

Wire references cover sector geometry and chunk reads, directory structure
and checksums. [Solaar's reader](https://github.com/pwr-Solaar/Solaar/blob/e7304c4c451cc9bb4f206a914844525e67856a28/lib/logitech_receiver/hidpp20.py)
and [OpenMouse protocol notes](https://github.com/OpenMouse-Project/mouse-protocol/blob/95f7226c16b68b509493c32992392b0ca5f9730a/docs/logitech-onboard-profiles.md).

The desktop and CLI use IPC 15 for this operation. Existing saved profiles keep
their schema. Reopen the updated desktop app after installing it so it can
upgrade the service.

## G-SHIFT inspection

The onboard reader recognizes a G-SHIFT table when HID++ reports memory
layout 1 and the alternate button layout flag. Formats 1 through 5 support up
to 16 records per layer at offsets `0x20` and `0x60`. Formats 6 through 8
support up to 12 records per layer at offsets `0x30` and `0x70`. The newer
layout matches the published PRO X Superlight 2 format-7 capture and the
recovered format tables. Each profile sector passes the same checksum and
connection checks as the backup. In normal button records, the decoder matches
the function in the high nibble and the G-SHIFT opcode in the second byte. It
copies the four-byte alternate records intact
into optional `g_shift` fields. Short sectors and unknown layouts still export
their raw contents. This identifies existing firmware settings. G-SHIFT
configuration and live activation remain open.
[Solaar reference decoder](https://raw.githubusercontent.com/pwr-Solaar/Solaar/e7304c4c451cc9bb4f206a914844525e67856a28/lib/logitech_receiver/hidpp20.py)
· [OpenMouse format-7 capture and fixtures](https://github.com/OpenMouse-Project/mouse-protocol/blob/95f7226c16b68b509493c32992392b0ca5f9730a/src/drivers/logitech/onboard-profiles.test.ts)
· [Logitech's G-SHIFT behavior on the G600](https://support.logi.com/hc/en-au/articles/360023248894-Using-G-Shift-on-the-G600-gaming-mouse)

Rust checks cover the advertised geometry, both zero and nonzero low nibbles
on triggers, unknown action preservation and omission for unsupported layouts.
Synthetic desktop fixtures verify the visible summary and exact clipboard JSON
on X11 and Wayland.

A local offline replay verified the checksums in two published device captures.
The PRO X Superlight 2 format-7 sector exposes five alternate mouse button
records. The Superstrike format-8 sector has erased alternate records at the
same offset. The format-8 replay supplied synthetic geometry because the sample
contains the sector bytes. Neither replay required a connected mouse.

The desktop labels common click, keyboard, media and DPI actions. It uses
USB HID key positions for shortcuts, so displayed key names may differ from
the characters typed in a different keyboard layout. Unrecognized actions
remain visible as their original bytes. The exact four-byte records and
profile sectors are retained in the JSON copied to the clipboard.
[Button usage reference](https://github.com/pwr-Solaar/Solaar/blob/e7304c4c451cc9bb4f206a914844525e67856a28/lib/logitech_receiver/special_keys.py)
· [USB HID usage tables](https://www.usb.org/document-library/hid-usage-tables-15).

## Stage alternate actions

The editor uses the verified in-memory backup for one profile. It checks the
sector length and checksum again, then compares the decoded G-SHIFT records
with the raw bytes. The exported draft replaces the selected four-byte
records and recalculates the sector checksum. The editor uses the normal table for trigger changes
and the alternate table for shifted actions. It keeps the user directory,
other profiles and all unedited bytes. A new trigger uses `90 0b ff 00`.
Selecting the stored trigger preserves its original bytes. To remove an
existing trigger, choose a regular action for its slot. A new read
or a changed connection for that mouse invalidates the draft. A desktop
fixture verifies that the draft survives unrelated hotplug and is retired
when the same mouse reconnects with its existing device ID. The original
export remains available alongside the draft. The action choices follow the pinned
Solaar encoding for click, media, firmware function and no-action records.
[Reference encoding](https://github.com/pwr-Solaar/Solaar/blob/e7304c4c451cc9bb4f206a914844525e67856a28/lib/logitech_receiver/hidpp20.py).

Rust fixtures verify the sector checksum, exact unedited bytes and both
button table layouts. They reject invalid slots, mismatched records and a
trigger action assigned to the alternate table. Native desktop fixtures move
the trigger to another slot and change an alternate action in one draft on
X11 and Wayland. They independently recalculate the checksum and compare the
complete draft and stored clipboard exports. Physical write acceptance is
still open. A firmware commit uses a whole-sector transaction, even for one
changed action. [Onboard write verification](https://github.com/OpenMouse-Project/mouse-protocol/blob/95f7226c16b68b509493c32992392b0ca5f9730a/docs/logitech-onboard-profiles.md#the-write-sequence-is-verified).

## Replay a format-7 sector write

A Rust development fixture exercises the published PRO X Superlight 2
transaction against an emulated wired endpoint. It reads a checksum-valid
backup, moves the trigger from slot 2 to slot 1 and changes one alternate
action in a disabled profile. It compares the live directory and target sector with the backup and checks the
current profile and connection before writing. The emulator checks the
declared sector address and size, sixteen 16-byte chunks with an erased final
padding byte, one commit, and checksum-valid whole-sector readback. A separate
explicit edit restores the trigger and both affected actions and verifies the
original bytes.

The fixture verifies that matching settings skip the write. It rejects
an enabled or current profile, an unknown current address, changed memory,
unsupported geometry and changed connection before sending Begin. A lost
Begin, chunk or commit reply yields an unconfirmed outcome without a retry.
Silently ignored commits, corrupt readback, a changed directory and a
connection that changes before verification also yield an unconfirmed
outcome.

The trigger move and alternate action edit went through UHID and hidraw
inside disposable CachyOS 7.3.8, Debian 6.12.117 and Ubuntu 5.15.0 guests.
The unprivileged Rust test sent 36 write reports per run, restored the
whole backup exactly and removed the fixture on exit. The runner requires
the verification message, so a binary that runs no matching test fails
even if its process exits successfully. The existing assignment-read
guest test also passed with the updated runner. The published app offers
editing and backup export. Physical mouse verification is required before
publishing Apply.
[Published protocol transaction](https://github.com/OpenMouse-Project/mouse-protocol/blob/95f7226c16b68b509493c32992392b0ca5f9730a/src/drivers/logitech/hidpp.ts#L1969-L1989).

## Apply through the device service

The draft uses service protocol 33 for approvals and write requests. Reopen
the desktop to replace an older idle service before using these controls.
Saved profiles keep schema 11.

The development branch connects the editor to the service on a directly
connected USB `046d:c09b` PRO X Superlight 2 with the supported format-7
geometry. A fresh, checksum-verified read grants a one-use approval for that
connection and backup. A disabled slot with a known, different current slot
can be selected for writing. The app names the mouse and slot in its
confirmation. Cancel leaves the draft in the editor. Other layouts can still
be read, and editable layouts retain draft export.

The service compares the live directory, selected slot, connection and
whole target sector before Begin. If those checks use up the preparation
window, the service returns without sending Begin. A separate window gives
the write and readback time to finish. It verifies the complete edited sector and
unchanged directory after Commit. A draft matching the stored records sends
no writes. The app does not change the selected slot or the onboard directory.
Before Begin the service persists a pending record in the local state database.
An unconfirmed write withholds new approvals for the same physical USB
enumeration, even if the daemon restarts or the HID interface is rebound.
Unplug and reconnect the mouse, then obtain a new checksum-verified backup
before another attempt. The record protects attempts using this service state.
Keep other tools idle during the write.

The native synthetic fixture on X11 and Wayland cancelled one confirmation
without a request and sent one matching request after explicit confirmation.
Isolated CachyOS 7.3.8, Debian 6.12.117 and Ubuntu 5.15.0 guests used an
emulated UHID mouse, Linux hidraw and the normal Unix socket service. The
service changed a disabled profile, read the whole sector back, rejected a
replayed approval and restored the original backup. After the emulator
withheld the Begin reply, a new service process with the same database
allowed a verified backup and rejected a second write on that connection.
Replacing the HID child or hiding the USB device address kept the gate
closed. Replacing the USB parent allowed a fresh approval from a verified
read. The Rust fixture checked that expired preparation sends no flash
requests. Each guest saw exactly 73 write reports across the low-level and service
checks, including one unanswered Begin. Physical flash and the resulting
button behavior still require acceptance on the supported mouse.

After updating the draft to protocol 33, the synthetic X11 and Weston
fixtures again verified Cancel and one confirmed write request. The
disposable CachyOS guest replayed the full write and restoration through
the updated service and Linux hidraw, observing the same 73 write reports.
The onboard unit tests and daemon upgrade suite passed.

### Verification after updating the 0.62 development tree

The draft was rebuilt against the 0.62.0 development main at `e7bf2d75` with
service protocol 33. CachyOS 7.3.8, Debian 6.12.117 and Ubuntu 5.15.0 guests
each ran the unprivileged service against a generated wired mouse through
UHID and hidraw. The fixture observed 73 write reports while exercising
confirmed writes, exact restoration, replay and interrupted-write recovery.
Each guest removed its generated device on exit.

The native confirmation fixture also passed 20 commands each on X11 and
Weston Wayland. Cancel sent no write request. Confirmation sent one request
with the selected device and draft. The three guest checks and both desktop
fixtures passed again after integrating the camera Apply guard at `67638309`.
Physical verification on a wired PRO X Superlight 2 remains open.

### Verification against the 0.63 development tree

After integrating main at `6c591716`, the confirmation fixture passed 20
commands each on X11 and Weston Wayland. Cancel sent no request. Confirm
sent one request for the selected slot. The separate receiver pairing
fixture also passed all 38 actions on both desktops. Fifteen onboard tests
and fourteen service upgrade tests passed. The ordinary service verified
the edited slot and restored it byte for byte with the emulated mouse on
CachyOS 7.3.8 and 6.18.67 LTS. Each guest exercised interrupted writes and
observed 73 write reports. The write and restore still need verification on
a physical wired PRO X Superlight 2.

## Identify the selected onboard profile

After the directory and sector checks, the reader queries function 4 for the
selected address. It matches the returned big-endian address against the
verified user directory and records the one-based `selected_slot` in the
backup. The selection comes from the device response and is independent of
the raw directory flags and the desktop profile. If the read is unavailable
or the address is outside the user directory, the verified backup still works
and omits the field. The Device page shows the captured selection until the
next read or connection change. The read sends no profile write or mode change.

The transport fixture exercises the complete backup read with addresses in
the user and factory banks, an unknown address and an unanswered selection
request. It checks the raw directory and sectors in each case and verifies
that the JSON omits `selected_slot` for an unanswered or unmatched selection.
The desktop fixture verifies the captured label, clipboard export and its
removal after reconnect.
[Solaar's selected onboard profile read](https://github.com/pwr-Solaar/Solaar/blob/e7304c4c451cc9bb4f206a914844525e67856a28/lib/logitech_receiver/settings_templates.py#L563-L569).


## Bring the guarded write path into the current development tree

The existing format-7 transaction and journal were integrated with the
0.71 development service. The confirmation explicitly marks the write as
experimental and asks the user to keep the mouse connected until the final
verification. It still only authorizes a disabled, unselected profile on
the wired `046d:c09b` PRO X Superlight 2 with the established memory layout.
The combined development service uses IPC 59 for the new write request and
approval response.

The unprivileged kernel fixture replayed the low-level and service write and
restore transactions, changed identity, consumed approval and unanswered
Begin through hidraw on CachyOS 7.3.9-2, Debian 6.12.117, Ubuntu 24.04
6.8.0-155 and Ubuntu 22.04 5.15.0-208. Each replay observed exactly 73
write reports, including the deliberately unanswered Begin. No host device
was involved. Physical flash and button behavior remain unverified.

The native X11 and Wayland confirmation flows verify that Cancel leaves
one draft available and only explicit confirmation issues a write request.
The failure flows verify that the unconfirmed outcome leaves the original
backup available, a fresh read displays the reconnect gate, and another
write is unavailable. The six read-only backup and G-SHIFT inspection/draft
regressions retain their original behaviors. All ten workflows processed
240 commands and 122 requests without fixture errors, physical writes or
retained state. The workspace passed 1,330 tests (73 ignored integration
contracts), strict Clippy and the native and headless builds.

The combined IPC 59 build repeated the four kernel flash replays and all
four modern and legacy receiver kernel checks. Ten X11 and Wayland
workflows covered write confirmation, the reconnect gate, read-only drafts,
and the modern receiver protocol and inventory changes. They completed 244
commands and 145 requests, with no fixture errors, retained state or physical
writes. All 1,330 workspace tests, strict Clippy and both builds passed.
