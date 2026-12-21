# Installed firmware versions

Direct receiver reads share the firmware operation's total deadline.
The receive timeout is bounded by the remaining operation time and a
reply arriving outside that time is rejected.

The Device page and `logilux firmware DEVICE_ID` use the selected live HID
connection. HID++2 reports Device Information through discovered feature
0x0003. The entity count and individual entity replies supply application,
bootloader and hardware revision values. A receiver child requires a stable
unit identity, checked before and after the read. The service revalidates the
HID interface against the discovery observation.

The PRO X 2 LIGHTSPEED uses Centurion Device Information 0x0100. Read the
USB receiver directly and the headset through its bridge. Return any
successful component with a separate issue for the other. The operation has
a three-second deadline. Feature versions below 6 get one unindexed
firmware query. Newer versions get a bounded series of indexed queries
that stops on a duplicate entity.

On the connected PRO X 2 (USB 046d:0af7), the independent direct getter
returned `01 02 00 02 00` for each queried receiver index. The app returned
one receiver bootloader entity, version 0.02. The powered-off headset
returned a bridge rejection, translated by the app to an offline headset
message. Both reads used discovery and getters. The application version of a
powered headset and broader HID++ hardware acceptance remain open.

The host's fwupd 2.1.10 did not list the PRO X 2 or StreamCam. Firmware
availability, flashing and recovery need separate verification. G HUB
documents LIGHTSPEED mouse and keyboard receiver pairing. Pairing needs
receiver-specific command and replacement validation.

References

- [Logitech HID++2 feature catalogue](https://github.com/Logitech/cpg-docs/blob/master/hidpp20/README.rst)
- [HID++ Device Information feature specification](https://www.lekensteyn.nl/files/logitech/x0003_deviceinfo.html)
- [Solaar Centurion component queries](https://github.com/pwr-Solaar/Solaar/blob/master/lib/logitech_receiver/centurion.py)
- [fwupd command reference](https://github.com/fwupd/fwupd/blob/main/src/fwupdmgr.md)
- [Logitech G HUB Device Pairing Tool](https://support.logi.com/hc/en-gb/articles/4410826049303-Using-the-Device-Pairing-Tool-in-G-HUB)

Private X11 and Weston Wayland fixtures each completed 12 commands. Both
verified an automatic firmware read, a failed refresh, successful retry and
zero settings writes. The desktop image uses fixture data.

## Powered PRO X 2 and version-specific requests

The pinned G HUB 2026.8.1032159 agent has SHA-256
`fee879d9c091fd0d585e68dbb1b044ec9c35d3805b7e82978eda33cfa4bac9fc`.
The firmware getter at image-relative address `0x1dd95c0` sends function
1 with an empty payload for Device Information versions below 6 and
adds the entity selector at version 6. The version comparison and payload
construction appear at `0x1dd97c0` through `0x1dd9823`.

The physical PRO X 2 receiver and powered headset both advertised version 5
of Device Information. The scoped comparison received `01 02 00 02 00`
from each with an empty payload or explicit entity zero. The revised Rust
CLI reported a single Bootloader 0.02 entry for each component with no issues.
Generated tests assert one unindexed request at version 5 and distinct
indexed requests with duplicate detection at version 6. Application
firmware version, update delivery and recovery remain open.

## Hardware revision code

The PRO X 2 reads Device Information function 0 on each available component
after reading both firmware inventories. The second byte of the four-byte
model and product header is the hardware revision field. Logilux displays
it as a hexadecimal device code and retains the firmware entries if this
additional read fails. Both reads share the original three-second budget.
[Solaar receiver query](https://github.com/pwr-Solaar/Solaar/blob/e7304c4c451cc9bb4f206a914844525e67856a28/lib/logitech_receiver/centurion.py#L93-L107) ·
[Solaar headset query](https://github.com/pwr-Solaar/Solaar/blob/e7304c4c451cc9bb4f206a914844525e67856a28/lib/logitech_receiver/centurion.py#L152-L163).

The physical USB receiver returned `1A FF 05 09` and still reported
Bootloader 0.02. The field value `0xFF` has no verified board-revision
mapping. The headset was powered off during this read. Generated X11 and
Wayland desktop fixtures exercise display, refresh and failure recovery
without sending settings changes.
The firmware update fixture scrolls past the installed inventory before
checking the offered versions. The same hosted executable passed all 63
update steps on X11 and Weston Wayland with the hardware code visible.
[Synthetic firmware offers](../images/firmware-inventory/updates.png).

## Linux update discovery

**Device → Check for updates** and `logilux firmware-updates DEVICE_ID`
query the system `org.freedesktop.fwupd` service. Logilux uses the USB
connection observed through HID, Video4Linux or ALSA. It derives fwupd’s USB
model GUID from the observed VID/PID and checks that one connected unit has
those IDs and exactly one matching fwupd entry. Receiver children and
Bluetooth devices are outside this lookup. The service rechecks the USB
connection and uniqueness before returning. It reads firmware versions
from fwupd’s current metadata without refreshing or installing anything.
Before returning the versions, the checker reads the fwupd inventory again
and requires the same device ID and installed version. A different ID or
installed version, or a vanished match, requires a new check. Duplicate IDs
or multiple matching entries produce an ambiguous result.
[fwupd D-Bus methods](https://github.com/fwupd/fwupd/blob/2.1.10/src/org.freedesktop.fwupd.xml) ·
[USB instance IDs](https://github.com/fwupd/fwupd/blob/2.1.10/libfwupdplugin/fu-usb-device.c#L1225-L1248) ·
[GUID generation](https://github.com/fwupd/fwupd/blob/2.1.10/libfwupd/fwupd-common.c#L421-L446).

An isolated D-Bus peer presented a matching GUID and a different USB model.
The CLI queried upgrades for the matched ID only. Repository regression tests
exercise that exact D-Bus query, the empty-inventory and empty-upgrade
`NothingToDo` responses, missing and ambiguous matches, and malformed IDs or
versions. Missing or ambiguous matches send no upgrade request. The Device
page uses the observed USB identity even if the device has no HID++ address.
The actual host's fwupd 2.1.10 returned **not listed** for the connected
PRO X 2. No hardware writes or metadata refreshes took place.
[fwupd empty-inventory response](https://github.com/fwupd/fwupd/blob/0d723778367b71dae69c403fe9d361017a2eb54f/src/fu-engine.c#L5678-L5697).

The BRIO `046d:086b` fixture had only a Video4Linux interface. It reached
the update lookup for its exact model and discarded the result when USB
enumeration replaced the camera on the same port. The audio fixture rejected
a replacement ALSA card on the same observed USB port. A desktop regression
also clears the result after a USB event when the inventory keeps the same
device ID and skips the intermediate unplug snapshot. The X11 and Wayland
fixtures passed the headset check, error and retry, ambiguous and empty
results, and an explicit BRIO lookup with distinct versions. The CLI queried
fwupd for the connected StreamCam using a separate Logilux state directory.
fwupd returned `not_listed`. A physical BRIO lookup and installing or
recovering firmware from Logilux remain open.
In the private D-Bus regression, released 0.44.0 showed an offer after fwupd
changed the matching device ID. The candidate discarded the offer when either
the fwupd ID or installed version changed, when the USB connection changed, or
when a second matching entry appeared. The next stable check succeeded. Macro
Stop stayed responsive while the private service held each iteration open.
The fixture used generated USB records and no physical firmware writes.

[Synthetic headset lookup](../images/firmware-inventory/updates.png) ·
[Synthetic BRIO lookup](../images/firmware-inventory/camera-updates.png).

## Install one fwupd upgrade

`logilux firmware-install DEVICE_ID INSTALLED_VERSION TARGET_VERSION --confirm`
reserves the Logilux service, stopping it only when idle. It uses the two
versions supplied by the user and fwupd’s current upgrade list. It accepts a
single direct USB connection and one fwupd entry. Composite updates belong in
the system firmware updater. Logilux follows the configured HTTPS mirror when
fwupd provides one. The cabinet needs a SHA-256 checksum, trusted metadata and
payload, and one matching release. The checker verifies the exact USB
connection, fwupd entry and upgrade again after download. It submits the open
file to the same fwupd process with interactive system authorization and no
install overrides. It only reports a verified result after a readback of the
selected version on the same connection. The USB connection is checked before
and after the final fwupd read. A staged update or connection reset requires a
fresh read. A fwupd `NeedsUserAction` reply preserves its update-mode instructions
and asks the user to check again before resubmitting. A client timeout cannot
cancel a submitted install. Logilux reserves the operation until fwupd replies.
If the reply is lost, the reservation waits for the original fwupd process to
exit using a Linux process descriptor. Where D-Bus cannot provide the descriptor,
Logilux obtains it on Linux 5.3 or later after checking the peer identity.
[fwupd D-Bus methods](https://github.com/fwupd/fwupd/blob/2.1.10/src/org.freedesktop.fwupd.xml) ·
[fwupd cabinet signing](https://github.com/fwupd/fwupd/blob/2.1.10/docs/only-trusted.md) ·
[fwupd update-mode handling](https://github.com/fwupd/fwupd/blob/2.1.10/src/fu-engine.c#L3229-L3245) ·
[Linux process descriptors](https://man7.org/linux/man-pages/man2/pidfd_open.2.html).

A private HTTPS server and D-Bus fixture exercised the actual CLI with a
generated USB camera. It checked the configured mirror and idle daemon handoff,
rejected an absent confirmation, a wrong download checksum, an untrusted
cabinet reply and a changed offer, and observed one installation request for
each successful or staged case. An independent Rust `zbus` probe used real
fwupd 2.1.10 and PolicyKit inside an isolated environment with only fwupd’s test
camera. It verified that the default trust policy rejects an untrusted cabinet
and that a locally signed synthetic cabinet installs 1.2.4 over 1.2.2. The CLI
verification and the real daemon rehearsal use different test devices. No
physical firmware was written. Physical installation and recovery remain open.

The Device page receives one-use approval for the observed USB connection,
fwupd device ID, and the SHA-256 hashes of eligible upgrades. The service
consumes approval only when the user confirms an offered version. A private
service fixture used the actual daemon, TLS and D-Bus to reject a wrong token,
a changed digest before download and after inspection, and a replacement on
the same USB port. Status remained readable while the fixture held the
installation. The daemon rejected duplicate starts and both shutdown methods
until completion. It verified the installed version and asked for a fresh read
when the same port re-enumerated after verification. Native X11 and Weston
Wayland fixtures covered opening and backing out of confirmation, installing,
checking again after a staged result and showing a verified result. Physical
device and desktop authorization behavior remains open.

The real-daemon fixture also runs the actual Logilux service, fwupd 2.1.10,
PolicyKit, and an HTTPS mirror together. It generates an isolated signing root,
a signed synthetic camera cabinet, and a private remote. fwupd identifies the
cabinet’s remote in the extra container-checksum record. The previous installer
rejected that record as a second firmware release. The revised installer
accepts the record when its SHA-256 matches the selected download. It still
rejects a second versioned release or a different cabinet checksum. The
Logilux service twice rejected shutdown during the test update, verified
1.2.4 afterward, and reported 1.2.4 with no pending upgrade on the next check.
In the `--drop-reply` rehearsal, the fixture stops the private bus during the
simulated write and holds fwupd's process alive. Logilux reports the lost
reply, keeps both shutdown requests and a second install blocked, and releases
the reservation after that process exits. The previous binary failed the same
check. The script creates no trust roots or update history on the host.
Physical installation and recovery remain open.
[fwupd cabinet detail construction](https://github.com/fwupd/fwupd/blob/2.1.10/src/fu-engine.c#L4978-L5018) ·
[Synthetic confirmation](../images/firmware-inventory/camera-firmware-confirm.png).

## Logilux 0.56.0 candidate

On CachyOS with fwupd 2.1.10, the candidate discovered a connected StreamCam
and PRO X 2 LIGHTSPEED. The read-only `firmware-updates` command returned
`not_listed` for both because fwupd supplied no exact match for either
observed USB model. The isolated Logilux service stopped cleanly after both
queries. Physical installation remains unverified.

The same optimized candidate passed both real-daemon fixtures under
Bubblewrap, using fwupd's synthetic camera and a local HTTPS source. The
normal path installed and read back version 1.2.4. The lost-reply path kept
the installation reservation active until the original fwupd daemon exited.

## Physical PRO X 2 reads with the public 0.62.0 AppImage

The executable extracted from the verified public AppImage had SHA-256
`507bede08293b70d5fca8569e68cb97cd4c77146b272f90e9431e4ca232a1e90`.
With a temporary service state directory, `logilux probe DEVICE_ID` read
battery, sidetone, sleep timer and all five onboard EQ bands from a connected
PRO X 2 LIGHTSPEED. `logilux firmware DEVICE_ID` reported Bootloader 0.02 and
raw device code `0xFF` for both the receiver and the powered headset.

The check used the connected USB receiver and did not write hardware
settings, capture audio or install firmware. The installed version of the
application firmware and physical firmware installation remain unverified.
[Published 0.62.0 AppImage](https://github.com/jonasthim/logilux/releases/tag/v0.62.0).

## StreamCam application firmware

The Device tab and `logilux firmware DEVICE_ID` read the installed version on
the StreamCam (`046d:0893`). The existing bounded camera helper uses a
read-only V4L2 file descriptor. It finds the Device Information extension in
the selected camera's active USB configuration and video-control interface,
checks the supported requests and length, and reads the four-byte version.
The selected USB instance is checked when opening capture and again before
the service reports the result.

The pinned G HUB agent's SHA-256 is
`fee879d9c091fd0d585e68dbb1b044ec9c35d3805b7e82978eda33cfa4bac9fc`.
REA inspected the PE resources under
`ev_e5cf94464f56547b7d99b056a02216bbec4ebf87bf3a04ef734511d7ef2d150e`.
Ghidra's analysis timed out on the full executable. The disassembly of
the Device Information getter at `0x1425a4960` identifies the four response
fields as minor, major and a two-byte little-endian build number. The agent's observed device mapping uses selector 11 on its newer
list of camera models. That selector reported a one-byte control on the
physical StreamCam, so the four-byte reader skipped it. The published legacy
UVC mapping assigns selector 1 on the Device Information extension to the
four-byte firmware response. The physical StreamCam advertised that exact
control and returned `00 01 d6 00`. Two normal Logilux CLI reads both
reported 1.0.214. Two more reads returned the same version during an
independent V4L2 capture, which completed all 120 frames. The camera kept
its capture format and frame interval. The test discarded the frames and
stopped the isolated service. All 22 commands passed on each of X11 and
Weston Wayland, including refresh, simulated permission loss, and retry.
The desktop fixture waits for each asynchronous firmware reply before
checking the rendered fields. It still requires exactly six version
requests and zero device-control writes for the complete scenario.
[Synthetic Device tab](../images/firmware-inventory/streamcam.png).
[Linux UVC query documentation](https://docs.kernel.org/userspace-api/media/drivers/uvcvideo.html) ·
[Legacy Logitech control mapping](https://github.com/llmike/v4l2-tools/blob/master/libwebcam-src-0.2.4/uvcdynctrl/data/046d/logitech.xml).

The public 0.63.0 executable also passed the real-daemon update fixtures
under Bubblewrap. The normal case installed and read back 1.2.4 on fwupd's
test camera. The lost-reply case kept the update reserved until the original
fwupd process exited. The fixture used its own signed cabinet, USB tree,
D-Bus and network namespace. The physical StreamCam check only read the
running version. Firmware readback on other UVC camera models and physical
firmware installation remain open.

## Addressed Centurion G522

G522 uses the same discovered Centurion Device Information feature 0x0100
over its addressed control endpoint. The pinned Windows Agent getter
described above selects the payload by the feature's own version. Logilux
reuses that getter and parser through the verified G522 USB transport.
It uses direct receiver requests and bridged headset requests in wireless
mode. In wired USB mode, the discovered endpoint is the headset itself
and the bridge query must report no bridge. The firmware and device-code
queries are consequently performed once, with a single headset component.

The generated addressed receiver test supplies independent receiver and
headset features, firmware and revision replies. Missing headset information
retains the receiver's reported version and device code. The wired test
supplies a version 6 feature with two indexed firmware entries, a duplicate
that terminates enumeration, and valid and incomplete revision replies.
The latter preserves both reported firmware entries with a separate issue.
Physical G522 firmware reporting and update delivery remain open.

## MX Brio application firmware

The independent MX Brio (`046d:0944`) physical capture identifies the Device
Information extension's selector 1 as a readable, four-byte firmware value.
Its snapshot records `01 01 8a 01` for version 1.1.394, with the read permission
set and no write permission. The unit is advertised in the active video-control
configuration of that camera.
[Register measurements](https://github.com/petrochen/brioctl/blob/1641d4aa6a45b577d1153049f73ded556767f703/docs/registers.md#device-info-unit-8) ·
[Measured snapshot](https://github.com/petrochen/brioctl/blob/1641d4aa6a45b577d1153049f73ded556767f703/tests/mxbrio-1.1.394.snap).

REA/Ghidra replayed nine instructions from the previously identified native
four-byte firmware getter at `0x1425a4960`. It extracts byte 1 before byte 0,
and combines bytes 2 and 3 into the 16-bit build with the third byte least
significant. These instructions confirm the existing application's decoder
order. The snapshot pins the camera-specific selector and value. The binary
SHA-256 is `fee879d9c091fd0d585e68dbb1b044ec9c35d3805b7e82978eda33cfa4bac9fc`.
The snapshot SHA-256 is `b8c19bd72b5b52f79d4daa49e42ae654f64e42c7b4d4bb3657d547e6466c0a9e`.

| Getter operation | REA evidence ID |
| --- | --- |
| Read byte 1 at `0x1425a49c2` | `ev_889442a98937d4eece5fc76fcfe8cf516f441b17f89703885d1f956e0ec50872` |
| Read byte 0 at `0x1425a49c9` | `ev_b2284394804109c7859016549c4d3e6faf627abb56f2d6df10d4da3422e1f13b` |
| Combine build bytes at `0x1425a49dd` | `ev_24c5982c51d0535ba705984a38541cfe9401cae5e441965efc0ab1a71fe93c66` |

The development build reuses the bounded camera helper for the exact MX Brio
USB ID and the existing StreamCam ID. Firmware discovery selects the active
USB configuration and selected video-control interface, verifies the extension
GUID, selector bit, read permission and four-byte length. The service verifies
the connection after reading. The report uses the ordinary application version
entry in Device and the `logilux firmware DEVICE_ID` command. No firmware write
is part of this operation. Other camera product IDs remain outside this
particular firmware getter until their wire layout is verified.

On disposable CachyOS 7.3.9-2 and 6.18.68-1 guests, generated USB camera
fixtures exercised the real kernel UVC query and unprivileged CLI/daemon.
The MX Brio returned 1.1.394 before preview, during preview and after closing
it. A separate generated payload returned 2.7.605 on the newer kernel, so
symmetric version bytes cannot hide a byte-order error. Invalid length and
absent read permission were rejected without issuing Get Current. Both the
measured-value and invalid-length MX Brio cases repeated on the LTS kernel.
The original StreamCam read also returned its expected synthetic 2.7.605
on the newer kernel. All seven guest runs retained the preview during the
firmware check, exited successfully and performed no control writes. Physical
MX Brio access in Logilux and firmware installation remain open.

The new Device-page fixture showed the application version automatically,
cleared it after an injected permission failure and restored it after Refresh
versions. Both X11 and Weston Wayland exercised the sequence. A separate X11
regression repeated the existing receiver and StreamCam refresh flows. All
three fixtures completed 53 commands and 33 requests, with no errors, physical
writes or retained private state. [Synthetic MX Brio Device page](../images/firmware-inventory/mx-brio-firmware.png).
