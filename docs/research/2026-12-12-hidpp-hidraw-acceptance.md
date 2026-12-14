# HID++ assignment reads through Linux hidraw

The published Logilux 0.25.0 daemon ran as UID 1000 in three RAM-only QEMU/KVM
Linux guests. A UHID transport exposed a small, emulated G502 X wired button
table with two known control IDs. The daemon found the input through normal
sysfs discovery, opened the actual guest hidraw device and read both controls
through the existing `AssignmentControls` request. `AssignmentReporting`
returned the correct control and its existing mapping after four synthetic
pressed-state notifications arrived ahead of the command reply.
[Logilux 0.25.0](https://github.com/jonasthim/logilux/releases/tag/v0.25.0)
· [Linux UHID protocol](https://docs.kernel.org/hid/uhid.html)
· [HID++ button reports](https://lekensteyn.nl/files/logitech/x1b04_specialkeysmsebuttons.html).

| Guest kernel | Button inventory and interleaved reply | Separate readers and removal |
|---|---|---|
| CachyOS 7.3.8 | Pass | Pass |
| CachyOS LTS 6.18.67 | Pass | Pass |
| Debian 13 6.12.117 | Pass | Pass |

On Debian, the fixture resolved generic HID and UHID against the kernel's
module index. Both depended on the same core HID module, which the fixture
loaded once before either consumer.

A separate test step opened two file descriptors for the same hidraw node.
Both received the five frames in order, including all four pressed-state
reports and the requested reply. Both woke on device removal. The guest had
no network, disks or host input devices attached. The fixture wrote no HID++
configuration commands and used no physical mouse.

## Rust button-event reader

The Rust reader discovers the feature index and receives unsolicited
pressed-state reports from its own hidraw connection. It produces presses
and releases by comparing control IDs across reports. Reordering or
repeating a held list produces no new edge. A command reply, mouse motion
or report from another slot cannot produce a button edge. A malformed
matching list leaves the last held state available for cleanup.

The unprivileged observer ran on all three guest kernels. It observed four
press and release transitions, then another press whose button remained held
as the virtual device disappeared. Removing the device interrupted the
read, and the observer returned the held button for cleanup exactly once.
The fixture used ordinary UHID notifications and made no configuration
changes. It ran the existing assignment commands separately on the actual
published daemon.

## Temporary reporting

The Rust diversion API reserves one advertised button on a recorded
connection. It reads the original reporting flags and remap target, verifies
them again before writing, and changes only the temporary reporting bit.
Primary clicks and controls already reporting to software are rejected. A
physical button can trigger playback when it advertises temporary diversion.
Logilux command sessions take an advisory lock on the shared hidraw interface.
The event reader releases the lock after resolving its feature index and
continues to receive unsolicited reports on its own descriptor. The receiver
probe replaces a failed session after dropping its old descriptor. A
regression fixture requires the old session to close before reopening.
The daemon also closes the write session before refreshing software mode.
The guest checks the probed mode after switching to software and back to
onboard control through the normal daemon request.
The reservation
retains its baseline after an unacknowledged write so it can
reopen the same verified connection and restore the old state. Restoration
checks the full reporting state and leaves conflicting settings alone.
[HID++ temporary reporting](https://lekensteyn.nl/files/logitech/x1b04_specialkeysmsebuttons.html).

On all three guest kernels, the Rust fixture preserved the existing remap
and extended reporting flags through enable, readback and restore. It also
restored after the emulator applied a write with no acknowledgement, blocked
a second reservation attempting to activate concurrently, and refused to
restore after a competing remap. A scripted transport also rejects a changed
acknowledgement, flags, or remap target.
A separate unplug and replug test reused the same hidraw node name for an
identical virtual mouse. The old reservation rejected the replacement and
left its reporting unchanged. Only the simulated device was configured.

## Daemon and CLI playback

The candidate daemon enables temporary reporting after it records the
original connection and settings in SQLite. An isolated reader receives
button events while the daemon runs the saved macro through its ordinary
uinput worker. Stop ends the macro, joins the reader and restores the
button. Changing or deleting the saved macro stops its armed session.

In the same three guest kernels, the CLI armed an emulated mouse and the
daemon delivered exact key events for Once, Count, While held and Toggle.
Releasing the button stopped While held playback immediately. Toggle
remained armed after the second press stopped playback and responded to a
third press. Explicit Stop verified restoration of the original report.
Unplugging the emulated mouse during playback released held Ctrl. A
separate SIGKILL removed the old virtual keyboard, and on restart the
daemon restored the button on the same connection without arming it
again. Deleting a playing macro released held Ctrl and verified the restored
mapping before removing the definition. A corrupted Stop acknowledgement
left restoration pending even though the fixture applied the write. A retry
read back the original flags and cleared the record. The macro-service
fixture's trigger advertises diversion only. No physical peripheral was
attached or written.

Assignments and the CLI each arm one saved macro for the current session.
Native X11 and Wayland fixtures covered reading the trigger button, arming
with the saved macro revision, stopping from another page and retrying a
failed restoration. Both desktops discarded an active mapping read when Stop
was issued from another page. In all three guests, the daemon rejected a stale macro
revision and a fabricated button observation while keeping the original
diversion flags. It armed successfully with a fresh observation and the
current revision.

## Receiver slots and recovery

The candidate also exercises two HID++ slots on one emulated receiver. Slot
notifications share a hidraw node and a feature index. Only the armed slot can
start playback. A separate identity check leaves the passive reader free to
release keys while another command owns the interface. In the guest, a busy
interface delayed playback until the device could be verified again. A button
released during the wait produced no late playback.

Replacing the armed unit in the same slot released its generated key and left
the replacement's flags untouched. When the original unit returned, **Restore
button** completed the stored recovery. In the direct-device case, two failed
restoration writes during repeated deletion kept the macro definition and
recovery record. The third request verified restoration before deleting it.

## Recovery with more than one outstanding button

Logilux records the original mapping separately for each armed control.
A pending restore blocks another attempt on that same control until its
state can be verified. Other eligible controls can still be armed. Stopping
an active macro restores its own control. Retrying without an active macro
attempts pending controls independently within one command deadline.
Each attempt gets a share of the remaining time. An interface with a held
command lock cannot use the entire deadline ahead of other records.

On CachyOS 7.3.8, CachyOS LTS 6.18.67 and Debian 13 6.12.117, the fixture
armed and stopped a button in slot 2 while slot 1 held a pending restore.
Deleting the blocked macro left slot 2 playing. A failed restore then left
both records pending across a daemon restart. Retrying restored slot 2
while the replacement still occupied slot 1. When the original unit
returned, Logilux restored it and cleared the remaining record. The
replacement's reporting flags stayed intact. The X11 and Wayland fixtures
also verified that Assignments still shows the arming controls during a
pending restore.

The guest fixture also holds the command lock on the first of two pending
records on independent interfaces while retrying. It checks that the second
button returns to its original flags during the same retry and that the
first record remains pending until its own verified restore.

Release review added two cases. With the receiver locked, a full probe
returns a timeout within the client request window. A failed deletion
while the affected macro is playing manually releases its generated Ctrl
key, leaves the restore pending and preserves the definition. A subsequent
request restores the button and deletes the definition. Both cases failed
on the preceding build and passed on CachyOS, CachyOS LTS and Debian 13.

Profile-driven activation and physical device and receiver acceptance remain
open, including firmware behavior across unplug and power cycles.
[Repeat the guest verification](../../CONTRIBUTING.md#kernel-level-macro-playback).
