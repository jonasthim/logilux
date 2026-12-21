# Native desktop design

The native Rust desktop follows the project owner's supplied [design handoff](superpowers/specs/2026-12-07-design-handoff.md) in Rust/egui. The earlier slate/cyan prototype is superseded.

The window defaults to 1280×800 and supports 940×640. A 48 px custom title bar, 68 px global rail and 232 px device pane stay fixed while content panes scroll. Profiles and macros use a 300 px list pane. The theme uses near-black chrome, layered dark cards and a lime accent. Inter and JetBrains Mono fonts, original device SVGs and icons are bundled; runtime loading does not require a CDN.

Save stores a profile. Apply separately writes its supported saved hardware settings. The dock distinguishes dirty, saved/pending and completed states; it hides when idle, except on Profiles. The Device identity page also exposes an explicit Apply saved settings action. Hardware Apply waits for a current device and a completed inventory refresh. The same device check covers lighting control mode changes. [Device refresh checks](research/2026-12-13-device-action-hotplug.md). Microphone effects never use hardware Apply: saved changes offer Restart microphone while capture is running. Restart retains the exported input. The desktop checks that the worker reports an active session on the requested input and confirms the requested profile, device and saved revision before clearing the pending changes. A different input or an unsuccessful replacement leaves the saved changes available for retry. Automatic input keeps the requested source after a mismatch. A successful Start clears an earlier Start error. The service reports pending microphone settings for the running profile and device, so the same Restart action appears after reopening the window. Another profile can be edited and saved while the current session runs. Global Stop remains available during a pending restart and removes the export without queuing a fresh capture. An automatic device read keeps Restart available and the restart runs when the read finishes.

Gear tells users that devices appear automatically after connection. **Refresh**
is available for an immediate inventory check. [Empty Gear](images/automatic-gear/empty.png) ·
[Detected BRIO](images/automatic-gear/detected.png).
On a fresh launch, private X11 and Wayland desktops displayed verified
readings for a physical StreamCam and PRO X 2 without a manual refresh.
[Physical Gear check](research/2026-12-16-physical-automatic-gear.md).

When a USB event subscription is interrupted, the desktop invalidates the device
readings and continues periodic discovery. A new subscription triggers a fresh
inventory read. A connect or disconnect during an automatic read invalidates
queued device adjustments until inventory refresh. Playback Stop stays
available. [Device-event recovery checks](research/2026-12-13-device-action-hotplug.md#restore-the-device-event-subscription).

The Overview, Image, Headphones and HID++ device controls accept one manual
refresh while an automatic read runs. The worker finishes the current read
before it reads the requested device or receiver. The refresh control is
disabled while the manual request is queued or running.

Headphones retains verified settings after a partial PRO X 2 refresh. An
unavailable battery replaces the old percentage, and **Headset read details**
shows the diagnostic. **Use live values in draft** copies the readable
sidetone and sleep values and is disabled when neither is available.
[Synthetic Headphones screenshot](images/headset-partial-read.png).

Microphone Start waits for matching readiness from the paired native capture and
virtual-source helpers. Restart replaces only raw capture and retains the source
node and recorder; a failed replacement leaves current processing intact. The
source continues accepting processed audio without a recorder. Stop retires both
helpers without Pulse export-control queries. These backend changes add no
controls or layout. [Application acceptance](research/2026-12-09-native-voice-source-integration-acceptance.md)
covers current and older private audio stacks; worker Stop bounds do not establish
service/GUI end-to-end latency or physical audio acceptance.

The all-feature release candidate also passes the graph/mode flows on both
private backends and sizes, plus installed-package UI smoke checks on four
distributions. [Local delivery acceptance](research/2026-12-09-headphones-delivery-acceptance.md)
records those boundaries; the layout and synthetic documentation images remain
unchanged.

Profile selection in the title bar and Profiles list opens an editor. Selecting
the same profile keeps its draft. Changing profiles with unsaved edits opens a
Save and switch / Discard and switch / Keep editing dialog. Keep editing has
initial focus; Escape or clicking outside keeps the draft. Save and switch waits
for the exact successful save response. Failures, conflicts, removed destinations
and edits arriving during a save preserve the editor and show an inline error.
Save controls and navigation shortcuts are guarded while the dialog is waiting.
Make active remains the separate activation action. [Dialog screenshot](images/profile-scripting/profile-switch.png).
Save profile in the dock and on the disconnected-device card shares its
eligibility check with Ctrl+S.
An automatic device read lets one save queue from the dock, card or switch
dialog. The dock shows an unsaved draft and the dialog shows a pending save
until the service confirms the submitted revision and content.
**Discard and switch** also accepts the click during an automatic read. It
still waits for any camera restoration before opening the destination editor.

Explicit successful reads replace hardware observations and their timestamps.
Failed reads, observed disconnection or changed USB/HID identity retire cached
values and verified proof, keeping the prior read time and a persistent reason.
Reconnect and snapshot polling cannot restore proof. Receiver invalidation is
scoped to its children; a child failure leaves siblings intact. An empty camera
reply replaces old controls and shows a retry. Saved preferences and dirty drafts
stay intact. [Empty result](images/v0.8.4/camera-empty-940.png),
[read failure](images/v0.8.4/camera-read-failed-940.png) and
[reconnected device](images/v0.8.4/camera-reconnected-automatic-940.png) use synthetic
fixtures. Support labels distinguish verified reads, implemented paths, saved
preferences, recognised and unconfirmed models, and unbuilt features. The catalogue includes 150 peripheral and ten receiver definitions. Live device
reads indicate which controls work. Newer HID++ DPI, report-rate, receiver and
zone-lighting controls remain available even though they were absent from the older handoff.

After a DPI read, the Sensitivity slider follows the mouse’s supported steps.
Extended DPI uses the complete range reported for each axis.
The number field accepts those same values. A saved stage the mouse cannot
apply stays visible with a button to use the closest advertised value. Adding
a stage uses a value from the reported list. On two-axis mice, the slider,
value field, replacement and **Use current DPI** require a value supported on
both axes. Apply sends the selected saved stage to the mouse. If the paired device
changes during Apply, the report keeps the settings already confirmed and
asks you to refresh the device.
[Sensitivity with an unavailable saved stage](images/advertised-dpi/dpi-unavailable.png) · [Two-axis mouse fixture](images/advertised-dpi/dpi-dual-axis.png)

A failed **Enable software control** or **Return control to device** reports
whether the previous control mode was restored. When a legacy device
acknowledges the change and lacks readback, the desktop reports its
acknowledgement and marks lighting ownership as unverified. If the command
completed and the refresh failed, the notice says whether the device
acknowledged the change or Logilux verified it. **Read live settings** can
refresh available controls. Lighting ownership remains unverified on devices
that lack readback. A disconnect during recovery keeps the recovery result in
the notice. If the service cannot safely reuse a command ID, the error asks you to reconnect
the receiver or the directly connected device. Restarting the service keeps
the affected IDs reserved on the same connection. Logilux checks the original
unit after lighting readback and refreshes only the requested endpoint. Other
paired devices stay visible. If automatic reads use up their separate command
IDs, the last reading stays visible. When an automatic read fails, Logilux marks
that reading as stale and requires a fresh read before using it as hardware
proof. Use **Read live settings** for a manual refresh or reconnect the
receiver to resume automatic reads. The same
physical connection has one Linux account owner for tracked HID++ commands.
After an account switch, reconnect the receiver or directly connected device
when Logilux reports that the first account owns the connection.

Lighting shows the reported zone count. **Shared settings** applies to all
zones without an override. Select an individual reported zone and choose
**Customize zone** to edit it, or **Use shared settings** to remove its
override. The effect menu uses the capabilities of the selected zone or
shared zones. A saved unavailable effect stays visible until replaced.
Only settings used by the selected effect appear in the editor. Wave has a
saturation control and a device cycle or one of four explicit directions.
Cycle shows saturation if the selected zones advertise the saturation-capable
variant. If a saved reduced saturation is unavailable, the editor keeps it
visible with the option to restore 100%. The schematic preview animates the
selected effect's colour, brightness, period, saturation and explicit direction.
Breathing varies intensity, Cycle changes hue and Wave moves colour across
its accents. Off leaves the accents dark. The illustration previews the
selected effect and does not establish physical LED placement.

Save the profile and choose **Apply to device** to write the saved zone
settings. The device's reported layout is checked before any RGB write.
If a location changes, review the stored settings and choose **Remove
unavailable overrides** to clear those entries. The Overview lighting
shortcut reports how many zone overrides the profile has saved.
[Synthetic zone 1 Cycle](images/lighting-zones/zone-1-cycle.png) ·
[Synthetic zone 2 Breathing](images/lighting-zones/zone-2-breathing.png) ·
[Zone settings at 940 × 640](images/lighting-zones/zone-2-compact.png) ·
[Overview with a saved zone override](images/lighting-zones/zone-overview.png).

The preview gets shorter at the minimum window width to keep the controls in
view. [Lighting at 940 × 640](images/lighting-effects/lighting-static-940.png) ·
[Cycle across two synthetic zones](images/lighting-effects/lighting-cycle.png) ·
[Wave on a synthetic mouse](images/lighting-effects/lighting-wave.png) ·
[Wave at 940 × 640](images/lighting-effects/lighting-wave-940.png).

The Litra Lighting page shows white-light power, brightness and color
temperature after an automatic or explicit device read. Each slider uses the
reported range, step and effective brightness maximum where available. If a
stored value is above the available range, choose **Use available values** to
stage a valid value. Save and Apply work through the same fixed footer,
which stays visible while adjusting a light. The live reading stays separate
from the saved draft. Devices that expose RGB zones also show their existing
RGB controls.
[Full-size synthetic Litra Lighting](images/litra-light/litra-white-light.png) ·
[Compact Litra Lighting](images/litra-light/litra-white-light-compact.png).

Catalogue keeps search and the result count visible while the model list fills
the available height. The count uses high-contrast proportional text at the
normal body size. Tab and Shift+Tab bring the focused model into view.
Enter opens its details. Search and device-type changes start at the first
matching result. The detail pane scrolls independently, including at the
minimum window size. The type filter, result rows and details use names such
as **Racing wheel** and **Charging pad**. Search accepts these names alongside
the catalogue codes, USB IDs and recorded product names such as **BRIO 4K
Stream Edition**. The Receiver category identifies known USB receiver models and their documented pairing family. The model detail displays a required receiver USB ID when declared, and POWERPLAY compatibility when explicitly present. The search also accepts the family code. On a connected receiver, Device displays that family alongside the live pairing capacity when reported. For peripheral models with a recorded pairing descriptor, Catalogue and Device show the physical activation action and pairing family. The Catalogue family search includes those peripherals. These details help identify the target before selecting a receiver; actual receiver compatibility is determined separately.
[Ten receiver results](images/receiver-catalogue-count.png) ·
[Synthetic receiver catalogue](images/receiver-catalogue.png) ·
[Synthetic receiver identity](images/receiver-identity.png) ·
[Restricted G305 receiver](images/pairing-target-restricted.png) ·
[POWERPLAY-compatible G703](images/pairing-target-powerplay.png).
[Pairing target catalogue details](images/pairing-target-catalogue.png) ·
[Pairing target Device details](images/pairing-target-device.png).

![Keyboard focus on BRIO 505 before opening its details](images/catalogue-keyboard-focus.png)

The **Device** page shows **Model unconfirmed** when the USB connection
is visible and the exact catalogue model is unresolved. The device overview's
**Open catalogue** button searches all device types for its USB ID.
[Shared USB ID example](images/shared-usb-model-identity/shared-usb-device.png)

A catalogue USB audio device can appear in Gear through its ALSA card.
Choose **Microphone**, **Headphones** or **Speakers** for the relevant software controls.
The input chooser selects an associated PipeWire source when one compatible
source matches. Processing still starts when you choose **Start microphone**.
[Synthetic Yeti microphone](images/usb-audio-discovery/yeti-microphone.png)

Standalone microphones offer the voice processing shortcut on Overview. A
speaker offers stereo playback EQ, and its sidebar and workspace use the
Speakers label. Both open the associated USB audio route.
[Synthetic Yeti Overview](images/audio-overview/yeti-overview.png) ·
[Synthetic G560 Overview](images/audio-overview/g560-overview.png) ·
[Synthetic G560 playback](images/audio-overview/g560-playback.png).

G FITS earbuds use these same pages for stereo software EQ and microphone
processing. A unique compatible output or input associated with the selected
USB device is chosen automatically. No onboard EQ or surround format selector
is shown for G FITS. Saved non-stereo settings can be corrected with
**Use stereo**.
[Synthetic G FITS playback](images/earbuds-audio/g-fits-playback.png) ·
[Synthetic G FITS microphone](images/earbuds-audio/g-fits-microphone.png).

![Catalogue results in a tall window](images/catalogue-viewport/catalogue-tall.png)

[Catalogue at 940×640 with the details scrolled](images/catalogue-viewport/catalogue-compact.png).

On a connected G29, G920, G923, G PRO or RS50, **Device** shows the steering
range when the bound Linux driver exposes it. For G29 and PlayStation G923,
the pedal label shows separate axes, accelerator and brake combined, or
accelerator and clutch combined when the driver reports a mode. The panel
marks missing observations as unavailable and offers **Refresh wheel**.
[Synthetic PlayStation G923](images/wheel-driver-coverage/g923-playstation.png)
· [Synthetic RS50](images/wheel-driver-coverage/rs50.png)

With writable driver access, **New range** edits a value within the driver
limits. **Apply range** sends it and reports the verified driver reading.
The panel preserves read-only access when writes are unavailable.
[Synthetic wheel range editor](images/wheel-steering-range/wheel-range-control.png)

When the G29 or PlayStation G923 driver grants write access, choose a **Pedal
mode** and press **Apply pedal mode**. The current mode above the editor
updates after the driver confirms the request. The extended pedal option
appears when the driver exposes the corresponding interface.
[Synthetic pedal mode](images/wheel-pedal-modes/wheel-pedal-mode-confirmed.png)

Each Apply keeps the other control's draft while the same connection and
driver reading remain valid. Applying a pedal mode can leave a new range
staged with its **Apply range** button still available. The range, pedal and
spring editors stay usable during automatic device reads. Each Apply accepts
one click and sends the adjustment when the read finishes. The confirmation
still requires driver readback from the same wheel connection.
[Confirmed pedal mode with a staged steering range](images/wheel-pedal-modes/wheel-independent-drafts.png).

Expand **Wheel inputs** to view the current steering and pedal travel. The
meters refresh while the panel is visible. The service keeps the verified
read-only input open across polls and releases it after one second without
sampling. It checks access again before each reused read. The accelerator,
brake and clutch appear when the driver reports separate axes. In combined mode, the panel
shows steering and prompts the user to select separate axes to test each pedal.
[Synthetic live inputs](images/wheel-inputs/wheel-inputs-live.png)

Hold a wheel button or D-pad direction to check its live state. The panel
shows the held controls and clears them after release. Button numbers
follow the driver’s advertised game-controller order.
[Synthetic wheel button check](images/wheel-inputs/wheel-buttons-held.png)


For drivers that expose centering, the Device page shows the current spring
strength. **New spring strength** edits a draft. **Apply spring strength**
writes that setting and updates the current value after the driver confirms
it. Wheel confirmations name the device whose setting changed. A driver that
allows reads only shows the value without an editor.
[Synthetic centering spring](images/wheel-centering-spring/wheel-centering-spring.png)

When the bound driver advertises force feedback or steering tuning, the Device
page adds **Force feedback and steering**. Each visible value uses its own
percentage editor and Apply action. The service verifies the underlying
attribute, connection and baseline before applying, and returns the readback.
Editing one adjustment does not clear unrelated drafts whose readings still
match. Read-only values remain visible without editable fields. The editor follows
the wheel’s verified current mode and slot.
[Synthetic wheel tuning](images/wheel-tuning/wheel-tuning.png)

Direct-drive wheels also show the force feedback filter level from 1 to 15.
On the native RS50, **Automatic filter** has its own draft and Apply action.
Changing the level preserves the automatic setting, and changing automatic mode
preserves the level. Compatible G PRO paths show the manual level independently.
[Synthetic force feedback filter](images/wheel-filter/wheel-filter.png)

When the driver exposes a consistent active wheel profile, the Device page
shows the current desktop mode or onboard slot. Use the dropdown and **Apply
wheel profile** to switch modes. Slot names are loaded independently; refresh
names if they change on the wheel. The selector stays available in onboard
mode. Native RS50 onboard range and supported tuning editors identify the
slot, and desktop-only controls stay read-only. Switching
slots clears dependent drafts because the driver can load different settings.
A mode change rejected before a write preserves those drafts; an uncertain
write clears them until the wheel can be read again.
[Synthetic onboard wheel profile](images/wheel-profiles/wheel-profile-onboard.png) ·
[Synthetic desktop wheel profile](images/wheel-profiles/wheel-profile-desktop.png)

**Rename onboard slot** expands an editor for independently selecting a named
slot. The current name is the draft baseline. **Write slot name** performs one
explicit write to that slot and refreshes the names. The driver reports the
stored name. The editor stays on the selected slot after a successful rename.
[Synthetic slot name editor](images/wheel-profile-rename/wheel-profile-rename.png)

On a native RS50, **Pedal tuning** shows the last reported brake force when the
wheel is in desktop mode. Select an onboard slot to edit the 0–100% threshold.
The row identifies the driver-reported slot and **Apply brake force to slot**
selects that slot explicitly and writes the new setting immediately. A slot or
baseline change invalidates the old draft and widget drag state. Driver values
can lag a hardware slot change; the receipt reports selection and driver acceptance.
[Synthetic brake force editor](images/wheel-brake-force/wheel-brake-force.png)

Native RS50 onboard range, strength, damping and TRUEFORCE editors identify
the reported slot. Apply explicitly selects that slot and writes its value.
The page explains that onboard values persist immediately and driver reports
can lag a slot change. The onboard filter editor displays level and automatic mode together. It requires both writable attributes and a writable slot selector. **Apply filter pair to slot N** sends both selected values and checks the driver cache. Refresh after a failed update because the two driver writes may complete partially. The application-range draft
remains independent, and copying an onboard range into it is disabled. Steering
sensitivity remains desktop-only. [Synthetic onboard tuning](images/wheel-onboard-tuning/wheel-onboard-tuning.png)


Supported RS50 and G PRO drivers expose **Calibrate wheel centre** after the
steering range controls. A separate confirmation identifies the wheel and
instructs the user to close the game and hold the desired physical centre.
**Confirm centre calibration** invokes the driver's current-encoder action.
The receipt reports driver acceptance. **Wheel inputs** can display steering
and button readings in a reported onboard slot as well as desktop mode. Onboard
pedal readings are withheld when the mode is unknown. [Synthetic calibration](images/wheel-calibration/wheel-calibration-confirmation.png)

For a direct-drive wheel exposing the driver's desktop combined-pedal setting,
**Pedal mode** automatically reads the current hardware state. The separate
and accelerator/brake options use the same draft and explicit Apply workflow
as the older wheel pedal controls. **Refresh pedal mode** rereads the hardware.
When the input panel is visible, the app refreshes the state periodically and
withholds separate pedal meters if the setting is combined or unknown. [Synthetic pedal editor](images/wheel-combined-pedals/wheel-combined-pedals-draft.png) ·
[Combined mode input panel](images/wheel-combined-pedals/wheel-combined-pedals-live.png)

**Pedal response** appears on a compatible desktop-mode wheel and reads each
available driver axis on opening Device. An unsupported or absent pedal has no
editable row. Each available row shows the live point count, cached sensitivity
and the selected generator. Sensitivity and deadzone are mutually exclusive
actions on that axis because both driver operations replace its only curve.
The **Apply sensitivity curve** and **Apply deadzone curve** actions use the
reported connection and baseline even if the cached value already matches.
Values stay in the draft until Apply. Refresh and mode changes invalidate
stale reads; an unconfirmed update requires a refresh. When another wheel
operation owns the worker, automatic axis reads retry with bounded backoff.
Read-only cached values remain visible alongside a writable generator.
Clicking the selected generator keeps its draft. Each pedal has a stable widget scope, and the Apply action’s accessible name includes the pedal. Automatic reads allow one user action to queue behind the current read, before querying the remaining axes. Input sampling and combined-pedal mode polling wait for the in-flight response. A successful matching axis read dismisses that axis’s earlier uncertain-write notice. Apply reports the driver’s point count and cached values; the active generator and individual curve points are unavailable. Refresh wheel and Refresh pedal response wait for an in-flight pedal read so a fresh request cannot be replaced by an old reply.
[Synthetic pedal response editor](images/wheel-pedal-curve/wheel-pedal-curve.png).

**Racing accessories** appears when the direct-drive driver exposes accessory
inventory. The Device page automatically reads it and the RS Shifter &
Handbrake's active switch position. The visible editor refreshes periodically
while idle and pauses periodic reads during a changed draft. Automatic polls use deferred replies and let a foreground action queue before the next wheel read. Input sampling and combined-pedal mode polling wait for the pending accessory read. A busy read retries after one second. Sequential and
digital modes show the appropriate actuation value. Analog mode displays the
handbrake sensitivity and live curve point count. Apply uses the exact mode and
connection observed by the editor; changing modes replaces the draft with the
newly reported controls. Onboard mode allows readback only. Refresh settings
or leave and reopen Device to recover after an interrupted request.
The value editor is disabled while Apply is pending so a confirmed driver reply cannot discard a newer edit.
[Synthetic shifter editor](images/wheel-accessory/wheel-accessory-shifter.png) ·
[Synthetic analog handbrake editor](images/wheel-accessory/wheel-accessory-handbrake.png).

**Wheel lighting** shows the driver's global brightness and, on recognized
RGB-equipped RS50 devices, the current effect. Desktop choices include four
animations and five stored custom slots. Native onboard profile choices include
the four built-in animations and global brightness. Apply is explicit, and the
reported profile is shown beside onboard values. Selecting Custom 2–5 uses the direct effect command. Custom 1 uses the driver
slot action and explicitly identifies its cached RGB reapply. Both check the
reported effect and slot. The selected desktop custom slot displays its reported name,
direction and ten LED swatches with exact hexadecimal fields. Rename and pattern
Apply are separate actions. Color edits stay in the draft until Apply, and the
pattern remains editable after an independent successful rename. A color-only edit sends the colors with the unchanged direction verified in readback. The name, direction and individual LED inputs have accessible labels. Starting another RGB action clears the previous confirmation. If the driver
reports a different slot, mode or attribute, the draft refreshes against the
new reading. The editor identifies driver-cached values.
[Synthetic desktop lighting](images/wheel-lighting/wheel-lighting-desktop.png) ·
[Synthetic onboard lighting](images/wheel-lighting/wheel-lighting-onboard.png) ·
[Synthetic RGB slot editor](images/wheel-rgb-slot/wheel-rgb-slot.png)

**Use range in profile** copies the range editor's value into the selected
profile draft, including during an automatic device read. The wheel's live
reading stays visible while you edit and
save. **Apply saved settings** sends the saved revision. Application-linked
profiles can apply the saved range while a game has focus and restore
the range saved in the desktop fallback.
[Synthetic wheel profile](images/wheel-range-profiles/wheel-range-profile-draft.png)

When a connected HID++ device reports onboard mode, **Device → Onboard
memory** offers **Read onboard profiles**. A verified result shows the number
of profiles and enables **Copy backup JSON**. When the firmware reports a
selection in the user directory, the result also shows the onboard slot
selected at the time of the read. After a read failure or device reconnect,
read again to copy a fresh backup.
[Onboard memory with a synthetic mouse](images/onboard-profile-backup/onboard-profiles.png)

In onboard control mode, a fresh read offers a button for another selectable
user slot. Choosing it verifies the saved profile and selected address, then
refreshes the backup and device settings. A failed selection retains the last
verified backup and requires a fresh read. The existing **Return control to
device** action enables onboard control.

![Synthetic verified onboard profile selection](images/onboard-profile-selection.png)

On the verified wired format-7 PRO X Superlight 2 and format-2 G502 Core, Spectrum and HERO and format-3 G502 LIGHTSPEED on USB,
**Enabled onboard profiles** lists
selected, enabled and disabled slots from the verified directory. Enable or
disable an inactive slot, then confirm the change. The service verifies the
new directory and preserves the selected slot. A fresh read offers selection
of the newly enabled slot. The selected slot cannot be disabled from this
control. The same reconnect requirement applies after an unconfirmed write.

![Synthetic directory change confirmation](images/onboard-enable-confirm.png)

![Synthetic verified newly enabled slot](images/onboard-enabled-profile.png)

For a validated format-7 PRO X Superlight 2 profile, **Onboard profile
settings → Edit onboard settings → Stored sensitivity** opens polling rates,
five DPI stages with X/Y and lift-off values, and default/shift stage choices.
The two stage selectors require enabled stages. DPI fields use the supported
50-DPI grid. Turning a draft stage off and back on restores its previous X/Y
and lift-off values. A recognized stored bunny-hopping
timeout is editable in the same panel using an enable checkbox and the
100–1000 ms range. The timeout slider is named for assistive technology.
Never-configured profiles can enable the feature. Unknown
timeout values remain untouched. Edit onboard settings also exposes a recognized
stored profile name, including an unnamed slot, with a 23-character limit.
Wireless PRO X Superlight 2 name drafts can be exported using the same editor.
Invalid values prevent applying
the draft. Alternate actions and Trigger buttons remain available in the same
draft when a verified button table is available. The editor offers settings
and JSON export even when the button table is unavailable. A combined change
writes one verified eligible sector. Copy the original using **Copy backup
JSON** before confirming a write if you want to retain it. Successful writes
clear the backup and require a fresh read. Sensitivity writes require an eligible wired model and verified user slot.
Enabled slots also require a verified read in onboard mode.

![Generated stored sensitivity and polling-rate draft](images/onboard-sensitivity.png)

![Generated settings export when the button table is unavailable](images/onboard-sensitivity-export.png)

![Generated combined bunny-hopping draft](images/onboard-bunny-hopping.png)

![Generated stored name draft](images/onboard-profile-name.png)

The stored name and G-SHIFT layers are also editable for the verified
wired format-2 G502 Core, Spectrum and HERO and format-3 G502 LIGHTSPEED.
These layouts provide eleven button slots and 256-byte or 255-byte sectors,
respectively. With verified live scalar DPI and report-rate options,
**Stored sensitivity** offers the single wired rate and five scalar DPI
stages, including default and shift stage selectors. The advertised DPI grid
varies by mouse. Enabled stages must be consecutive, and the draft preserves
previous stage values through temporary disablement.
The same scalar editor supports the independently captured format-4 G203/G102
LIGHTSYNC endpoint `046d:c092`, with one user slot and six button records.
The only slot can be edited in verified onboard mode. Its enable/disable and
profile selection controls are unavailable because there is no alternate slot.
The original PRO X SUPERLIGHT on direct USB `046d:c094` uses a five-slot
format-4 layout with five button records and scalar DPI stages. The editor
uses the live advertised scalar limits for stored changes.

![Synthetic G502 HERO onboard profile draft](images/onboard-g502-format2.png)

![Synthetic G502 Spectrum onboard profile draft](images/onboard-g502-spectrum.png)

![Synthetic scalar G502 sensitivity draft](images/onboard-scalar-sensitivity.png)

![Synthetic direct USB G502 LIGHTSPEED settings draft](images/onboard-g502-lightspeed.png)

![Synthetic single-slot G203 LIGHTSYNC stored sensitivity draft](images/onboard-lightsync-sensitivity.png)

![Synthetic original PRO X SUPERLIGHT scalar sensitivity draft](images/onboard-superlight-scalar.png)

![Synthetic original PRO X SUPERLIGHT name and alternate button draft](images/onboard-superlight-draft.png)

![Synthetic active onboard profile write confirmation](images/onboard-active-write-confirmation.png)

![Synthetic reconnect requirement after an unconfirmed active-slot write](images/onboard-active-unconfirmed.png)

![Synthetic enabled onboard profile write confirmation](images/onboard-enabled-write-confirmation.png)

A supported G-SHIFT layout adds **G-SHIFT bindings** or **Onboard profile
settings** to the same verified result. It lists the onboard trigger slots and the alternate action
for each button. Common actions have a label with the original bytes in its
tooltip. Other actions show their original bytes in the list.

![G-SHIFT bindings from a synthetic onboard profile](images/onboard-g-shift.png)

**Edit G-SHIFT** or **Edit onboard settings** opens the draft for one profile. **Trigger buttons** shows
normal button actions and lets you assign a trigger or replace an existing
trigger with a regular action. **Alternate actions** shows the bindings used
while a trigger is held. Tab moves focus between the layer controls and
Enter selects the focused layer. The draft updates its trigger list and keeps
both layers when you switch between them. **Copy edited backup** exports the
draft and **Copy backup JSON** exports the original read. **Discard G-SHIFT
draft** or **Discard onboard draft**, a new read or reconnecting the selected
mouse clears the draft.
Connecting or disconnecting other devices preserves it.

![Staged G-SHIFT alternate action in a synthetic onboard profile](images/onboard-g-shift-draft.png)

![Staged G-SHIFT trigger change in a synthetic onboard profile](images/onboard-g-shift-trigger-draft.png)

The loaded onboard backup can be edited and copied while a read-only automatic
device refresh is in flight. A new onboard read discards the draft, and a
connection change invalidates the previous backup.
[Opening the editor during a held generated read](images/onboard-background-read/edit-during-read.png).
**Apply G-SHIFT draft** or **Apply onboard draft** (when stored settings
change) appears for an eligible user profile on a supported wired model
after a verified read. Editing an enabled or current profile requires onboard
mode. The confirmation names the mouse, slot and its selected or enabled state,
and asks you to keep the mouse connected and leave the selected profile
unchanged until verification finishes. Copy the original backup first if you
want to retain it. The operation has emulated acceptance and is marked
experimental.
**Write G-SHIFT to mouse** or **Write onboard settings to mouse** starts the
write. **Cancel write** returns to the
same draft. After verified readback, the app clears the draft and prompts you
to read onboard profiles again. A verified change to the selected profile
also triggers a fresh read of the device’s controls. An unconfirmed current-slot
write clears previous live values and triggers the same read-only refresh. The
cached backup and **Read onboard profiles** remain available if that refresh
fails or returns no onboard mode. If
confirmation of the write is lost, the
app asks you to reconnect the mouse before another write. You can still copy
a verified backup when the firmware returns valid sectors.
[Write verification scope](research/2026-12-11-onboard-profile-backup.md#apply-through-the-device-service)

![Write confirmation for a disabled profile on a synthetic wired mouse](images/onboard-gshift-write-confirmation.png)

[Unconfirmed write and reconnect gate](images/onboard-gshift-write-recovery.png).

The microphone graph calculates the draft high-pass/peaking-filter response at 48 kHz. Since 0.34.0, three-band EQ follows noise reduction and the gate/compressor. EQ boosts leave the gate’s input level unchanged. [Signal verification](research/2026-12-13-native-voice-eq.md). Headphone graphs show band gain guides, without claiming measured acoustic response. Cleanup shows six stages and one advanced strip at a time. The noise-reduction Release control adjusts gain recovery around the measured reference. Maximum attenuation sets an upper limit. The microphone transport shows up to 34 ms of signal cleanup delay at 48 kHz when noise reduction, gating, compression, band cleanup and limiting are enabled. Direct effects convert 16, 24, 32, 44.1, and 96 kHz graphs to the microphone chain’s 48 kHz rate. [Capture format verification](research/2026-12-13-microphone-capture-formats.md). Direct stereo processing keeps the left and right outputs separate and applies shared gate, compressor and limiter gain. [Stereo microphone measurements](research/2026-12-13-linked-stereo-microphone.md). [Noise-reduction measurements](research/2026-12-13-native-voice-noise.md). Ctrl K searches pages, devices, macros and voice presets, and only navigates.

![Microphone delay shown on the Character panel](images/microphone-character-latency.png)

The PRO X 2 and G522 **Device** pages show **Headset offline · will retry
automatically** when the USB receiver confirms the headset has disconnected.
The desktop clears the previous live controls and retries every 30 seconds
while the receiver stays connected. This includes a disconnect partway through
a read and an offline result from **Refresh headset** after retries have stopped.
A successful read restores the controls and dismisses the status. The receiver's own microphone settings remain
available under **Microphone** when Linux exposes them. [Device page during an automatic retry](images/headset-automatic-retry/device-offline.png).

The G522 LIGHTSPEED, connected through its wireless receiver or directly by
USB, shows the last read battery percentage and charging status in Gear. The Headphones inspector shows the reported
battery, sidetone, auto-sleep and battery saver. **Refresh headset** repeats the read.
Verified sidetone and auto-sleep values enable their saved-profile sliders.
The observed battery-saver state is shown in the same inspector. Enable
**Include battery saver**, choose the state, save the profile and select
**Apply hardware**. The device state is refreshed after the write. If the feature later becomes unavailable, **Remove saved battery saver** clears the profile choice without a device write. The **Microphone LED** menu shows the reported indicator state and supports Follow device, Enabled or Disabled. Apply verifies the included setting; a saved unavailable choice can be removed. The **Audio prompts** section reads the current prompt frequency and the reported sound types. Choose **Follow device** to omit a setting from a profile, or save a specific frequency and sound. Apply verifies each included setting independently. A saved unavailable choice can be removed.
The wired device has the same controls when its direct Centurion features
report the expected values. Receiver-only connection recovery applies to
wireless mode. The **Lighting** page reads the all-device cluster and
shows its current fixed color, animated effect settings or an unsupported
effect ID. Enable **Include when applying** and choose an advertised Off,
Static, Breathing, Cycle, Wave or Signature effect. The available parameters include
color, brightness, period, saturation and supported wave directions. Signature uses two colors and brightness, and its preview illustrates the two colors. **Use
current color** or **Use current settings** copies the last verified
readback into the draft. The preview reflects the draft settings. For Wave,
the preview and direction selector share the first advertised direction when
the draft has none saved. Logilux
saves the cluster identity with the included effect and verifies its
parameters during Apply. Removing the inclusion clears that saved lighting
setting. Saved overrides can also be removed if the cluster is no longer available. When advertised, **Custom** selects the existing headset-stored pattern and displays its device-reported name. The draft preview explicitly reports that the stored pattern cannot be displayed. Color, brightness, and period controls are omitted for this stored selection. Creating or uploading custom patterns and synchronized effects remains open.
The separate **Startup, shutdown and passive effects** cards appear for
reported lifecycle selectors. Include an effect to store its enabled state,
two colors and brightness. If the device does not advertise complete color
and brightness support, those controls stay disabled while the enabled
state can still be saved. Readback shows the device's current state and
brightness. **Use device values** restores the last successful reading in
the draft. Save the profile, then apply to verify every included effect.
Removing an inclusion leaves that device effect out of subsequent applies.

![Synthetic G522 static lighting draft](images/g522-lighting-static.png)

![Synthetic G522 lighting off readback](images/g522-lighting-off.png)

![Synthetic G522 wave draft with direction and saturation](images/g522-lighting-wave.png)

![Synthetic G522 Signature draft with both colors](images/g522-lighting-signature.png)

![Synthetic G522 breathing effect readback](images/g522-lighting-breathing.png)

![Synthetic G522 startup and passive effects applied](images/g522-lifecycle-lighting.png)

![Synthetic G522 stored custom effect](images/g522-stored-custom-lighting.png)
Auto-sleep supports 0–90 minutes; 0 keeps the headset on. **Apply hardware**
applies the saved controls, preserves the lighting inactivity timers and
refreshes the live readings without waiting for the normal 30-second interval.
Onboard EQ supports a successfully read active custom slot from the G522’s ten-band parametric feature. Enable **Include when applying**, drag a band horizontally for frequency and vertically for gain, or edit frequency, gain and Q directly. Focused graph handles expose their band, frequency and current gain to accessibility software; Up/Down adjusts gain. **Flat** resets gains, and **Use current bands** restores the last read settings in the draft. Save the profile before applying to the device. The active slot is displayed above the graph. Use the slot menu to choose a named factory or custom slot and save and apply the selection before editing. Names come from the headset, with slot numbers retained for identification and as a fallback. Factory curves remain visible and read-only. If the device is on a factory slot while a saved custom curve is still included, **Remove saved custom curve** removes it from the draft, even when the factory bands cannot be read. **Follow device** clears the saved slot choice. Unsupported slot layouts leave the controls unavailable.

![Synthetic G522 parametric EQ](images/g522-parametric.png)

![Synthetic wired G522 with factory preset](images/g522-wired.png)

![Synthetic factory preset with saved custom curve](images/g522-factory-preset.png)

![Synthetic active custom slot after selection](images/g522-custom-preset.png)

![Synthetic G522 auto-sleep readback on Headphones](images/g522-sleep.png)

![Synthetic G522 battery-saver profile applied](images/g522-battery-saver.png)

![Synthetic G522 audio prompts applied](images/g522-audio-prompts.png)

![Synthetic G522 microphone LED applied](images/g522-mic-led.png)

When a headset omits one of these features, its slider remains disabled and
the other verified controls remain applicable. G522 Apply skips controls whose
fresh discovery confirms they are absent, while a failed write or readback
remains visible as an error. A verified battery alone does not enable
hardware Apply.

![Synthetic partial G522 headset read on Headphones](images/g522-sidetone.png)

The **Microphone** page shows hardware input gain and capture mute when a
unique USB capture mixer exposes the corresponding controls. The PRO X 2 uses
**Receiver microphone**; other supported devices use **USB microphone levels**.
G522 also displays the reported headset mute state and last read time, independently
of the **USB capture** mixer state. **Refresh headset** updates that state; an
unavailable reading clears the value.
[Synthetic G522 headset mute state](images/g522-mic-mute.png).
**Apply input gain** sends the selected level to all exposed mono or stereo
channels, including when unequal stereo levels already average to that value. **Mute input** and **Unmute input** update capture switches. A mixed
stereo mute reads **Input partly muted**. An unavailable gain or mute control
has its own status. A click can queue behind a background device read. A
failure clears the displayed readback and offers a refresh. Reconnects and
device switches cannot transfer readings or pending gain edits to another
microphone. [Synthetic receiver microphone](images/headset-microphone-mixer/receiver-microphone.png) ·
[Synthetic Yeti stereo levels](images/usb-microphone-levels/yeti-stereo-levels.png) ·
[Synthetic G FITS gain-only controls](images/usb-microphone-levels/g-fits-gain-only.png).

The microphone picker shows the input associated with the selected USB
device when there is exactly one compatible source. It prompts for a choice
when the association is unavailable or ambiguous. A manual choice belongs to
its device page and follows the selected PipeWire instance. If that instance
disappears, the picker shows **Selected input unavailable** until the user
chooses again or selects **Automatic input**.
Automatic selection stays bound to its USB device during processing.
**Start microphone** stays available during automatic device reads and starts
the selected input after the read finishes. Pending profile writes still block
the start.
If its PipeWire input reconnects while processing is still active, the dock
offers **Restart microphone** for the current connection. If the device has
no unique compatible input, the picker asks for a choice. Another device
page shows its own choice. Visiting it leaves the running audio alone.
These screenshots use synthetic audio sources and devices.
[Automatic microphone input](images/associated-microphone/automatic-microphone.png) ·
[Manual input unavailable](images/associated-microphone/manual-microphone-unavailable.png) ·
[Restart after a reconnect](images/associated-microphone/microphone-reconnected.png) ·
[Another device while processing](images/associated-microphone/microphone-device-scope.png).

## Microphone routing

Direct effects depend on the live PipeWire graph and the installed audio
component. The development build supports 16, 22.05, 24, 32, 44.1, 48,
88.2, 96, 176.4, and 192 kHz graphs. The converter keeps more high-frequency
detail at the four rates above 48 kHz. Your regular microphone can stay
selected in other apps when the graph supports direct effects. On PipeWire
1.6.0–1.6.8, the development build verifies the applied effects through the
loaded Logilux component. If an earlier component is still loaded after an
update, the virtual microphone status includes the setup instructions.
With direct effects ready, the Microphone page shows **Waiting for audio**
and the title bar shows **Mic ready**. **Processing** and **Mic live** appear
when the selected input has an active recording link and a verified effects
graph. When that graph reports levels, the Microphone page uses the existing
meter and peak readout for the signal sent to the recorder. The readout clears
when recording closes, processing stops or activity becomes unknown.
While the Microphone page is visible, the live readout updates about four
times a second and yields to queued device and profile actions.
**Activity unknown** appears while Logilux checks the connection or
restores the effects graph, including between recordings and after a
WirePlumber restart. Once the replacement policy is visible, Logilux begins
recovery on the same input. It can retry for up to four seconds. Stop stays
available in all three states and cancels recovery. While a Stop is pending,
the title bar shows **Mic stopping** and the page shows **Stopping**. Both
Stop controls wait for the same reply. A failed reply makes Stop available
again when cleanup is still needed.

![Microphone page and title bar during a pending Stop](images/microphone-stop-pending.png)
The title bar shows **Virtual mic** when the Microphone page points to
**Logilux Microphone** as the input to select in the other app. Automatic routing
prioritizes the regular microphone. The virtual route reports its capture
level. If the WirePlumber component was missing when processing started, the
page tells native package users who installed or updated Logilux to sign out
and back in, then start direct processing again. After Stop, the page keeps
these instructions visible and explains that they refer to the last Start.
In the development AppImage, **Open direct audio setup** opens the Settings
card while the virtual microphone is running or after it stops.
When a running session carries unprocessed audio, its
status shows **Bypassed**. Turning off every Blue VO!CE stage and setting
Character to **Off** also shows **Bypassed** once the saved settings take
effect. The direct microphone passes through the graph samples at their
current rate. **Stop microphone** ends either route from the same controls.
For a direct input, the service waits for the retirement receipt before
reporting the microphone stopped. The Stop reply updates microphone status
while the normal background refresh updates the audio device list.

![Synthetic direct microphone ready for a recording app](images/in-place-microphone/microphone-waiting-for-audio.png)

![Synthetic microphone processing and level meter on an existing input](images/in-place-microphone/microphone-in-place.png)

![Synthetic microphone activity status after the check times out](images/in-place-microphone/microphone-activity-unknown.png)

![A synthetic live microphone with effects bypassed](images/in-place-microphone/microphone-bypassed.png)

![A synthetic live microphone with all cleanup and character effects off](images/in-place-microphone/microphone-all-effects-off.png)

For native packages, **Restart audio session…** is available from the
missing component message. The confirmation explains that the running audio
session can be interrupted. After restarting, Logilux checks the previous
devices and their default selection before prompting the user to start the
effect and check direct routing. If a virtual endpoint or dummy device was
the default, the check waits for every previously observed regular device
in that direction. The notice directs the user to sound
settings if a device is missing or the default selection changed. The
AppImage opens Settings so the user can check or update the staged files
before restarting.

[Synthetic virtual microphone with the direct audio component missing](images/in-place-microphone/microphone-policy-missing.png) ·
[Reload instructions after stopping the synthetic microphone](images/in-place-microphone/microphone-policy-stopped.png)

![Audio restart confirmation in the synthetic microphone fixture](images/in-place-microphone/restart-audio-session.png)

![Sound settings notice after a synthetic change of the default audio input](images/in-place-microphone/audio-default-changed.png)

[Sound settings notice after only some of the synthetic devices return](images/in-place-microphone/audio-restart-devices-pending.png)

[Synthetic AppImage microphone fallback with the Settings shortcut](images/in-place-microphone/appimage-microphone-direct-setup.png)

[Restart stays available after an input mismatch in the synthetic microphone fixture](images/microphone-restart/restart-input-mismatch.png)

[Saving another profile while the microphone runs in the synthetic fixture](images/microphone-restart/other-profile-no-restart.png)

See the [acceptance record](research/2026-12-08-design-handoff-acceptance.md) for native screenshots, reproducible fixture checks and verification boundaries.

Draft recovery exports serialize the current editor locally, without service
access. Export draft copy uses a new profile identity, revision0 and no persistent
override; Import restores a separate recovery profile. Export saved retains the
stored-profile path. Both dialogs are read-only; a delayed saved-export response
cannot replace a local draft backup. Invalid or oversized drafts preserve the
previous buffer and edits. The **Import profile** button accepts one click during
an automatic device read. The import runs when the read finishes, and the dialog
closes when the service confirms it.

Save edited copy submits a fresh profile identity from the current draft. It uses
expected revision0, preserves the original and persistent override, and waits for
the matching snapshot. The saved body must match the submitted copy before the
editor can switch. Newer edits, different selection, changed/missing responses
and failures keep the editor intact. The action accepts one click during an
automatic device read. The original editor stays open until the service
confirms the copy. A second click or Ctrl+S during that wait sends no competing
write.
An edited copy can store the current camera values. The source editor retains
the camera preview history and can still restore the original settings.

![The synthetic copy opens after saving, and the original profile stays active](images/edited-copy-background-read.png)

Settings offers Share diagnostics with a read-only JSON preview and explicit
Copy/Refresh/Close actions. Preview data is frozen until Refresh; it comes from
the last received service snapshot, not an active probe. An allowlist formatter
includes only versions, counts, public catalogue names/IDs, validated USB IDs and
HID++ field-presence flags, with a64-device limit. It excludes all profile/macro
contents and personal names/paths/raw diagnostic text. Save/navigation shortcuts
pause while data/report dialogs are open. Notices sit above the bottom dock so
an error cannot cover header recovery actions.

The native desktop enables eframe clipboard support. Actual X11 selection reads
verify JSON/report copying; enabling a button alone is not clipboard acceptance.
Private Weston/Pixman acceptance also verifies a real native Wayland connection,
rendered content, UTF-8 clipboard copy/paste and external profile import at both
window sizes. These checks use actual `wl-copy`/`wl-paste` clients on the private
socket; the synthetic IPC fixture checks intent without touching hardware.
[Draft at minimum size](images/wayland-2026-12-08/draft-940.png),
[external import](images/wayland-2026-12-08/import-940.png) and
[redacted support report](images/wayland-2026-12-08/report-940.png) are synthetic.
See the [acceptance record](research/2026-12-08-wayland-acceptance.md) for tool
versions and compositor-specific limits.

## Save confirmation quality iteration

Profile and macro saves require exact persisted content and next-revision
confirmation. Save macro and Ctrl+S share a guard that can queue one dirty
macro draft behind an automatic read. Deleting
an assigned macro reports a saved profile that still uses it. The user can
remove the assignment and save the profile before trying again. Clean
shortcuts do not write. The existing controls and layout are retained; native
checks cover held acknowledgements and edits made while saving. See the
[save-integrity acceptance](research/2026-12-08-save-integrity-acceptance.md).

**Record** temporarily switches the Macro editor to a visible recording
panel. **Finish recording** and **F11** append the captured steps to the
draft. **Cancel recording**, **F12** and window focus loss discard the
capture. Save and playback are disabled while recording.
[Synthetic macro recording](images/focused-macro-recording/macro-recording.png)

**Run saved macro** shows a three-second countdown to switch to the target app.
**Cancel start** clears the queued start. **Stop playback** stays available
and also stops a running macro. The desktop defers automatic device reads
during the countdown and sends the saved revision at the deadline if the
Logilux window has lost keyboard focus.
A changed revision, profile, or connection cancels the queued start. The
service checks the saved revision before opening an input device.
![Macro playback countdown](images/macro-playback-focus/countdown.png)

**Run saved macro** stays available during an automatic device read. If the
read is still running when the countdown ends, playback cancels and the editor
asks the user to retry. New automatic reads wait through the countdown.

![Macro playback canceled while a device read is still running](images/macro-playback-focus/device-read-canceled.png)

Use **+ Text** in the steps card to add a multiline text field. On X11
the same countdown applies to a saved macro with **Text** steps.
The service checks the active X11 layout against the virtual macro keyboard
and reports the first character with a differing or unavailable keystroke.

On KDE Wayland, **Allow text playback** asks the desktop for keyboard access
before the countdown. The Run control becomes available after approval. During
the prompt, **Cancel permission request** closes it. After approval, **Remove
keyboard access** stops text playback and withdraws access. The editor
explains when permission is required and when a text step follows a key that
is still held. The service reports unavailable characters in its diagnostics.
On other Wayland desktops, use recorded key steps.

![A saved macro awaiting keyboard permission on KDE Wayland](images/macro-text-wayland.png)

![A saved macro with a multiline text step on X11](images/macro-text-x11.png)

[Macro countdown verification](research/2026-12-12-macro-playback-focus.md) ·
[X11 text verification](research/2026-12-14-x11-text-macros.md) ·
[KDE Wayland text verification](research/2026-12-15-kde-wayland-text-macros.md).

## Character voice control design

Keep the supplied handoff's existing near-black/lime palette, Inter UI type and
JetBrains Mono for latency values. Add Character beside Equalizer and Signal
cleanup inside Microphone. The input/Start/Stop strip remains above the panels;
characters use the full content width so940x640 does not gain another sidebar.

```text
Microphone   [Equalizer] [Signal cleanup] [Character]
[Processing] [Input]                  [Start] [Stop]

Character voice
Robot is applied
[Off / Natural voice, existing cleanup stays]
[Giant / Lower pitch]  [Chipmunk / Higher]
[Robot / Metallic]     [Radio / Narrow voice band]
Save and restart to hear the selected voice.
```

Left-align names and short sound descriptions, with restrained selected-state
accent and visible keyboard focus. Use current card/spacing tokens and compact
rows, without new imagery or animation. Show extra delay on pitch presets so
users can choose knowingly. Controls change the existing draft. The Character
heading shows the effect reported by the running service, including when a
different card is selected in the draft. It updates after the service accepts a
replacement. It hides while the recording connection is uncertain and after
Stop. Processing bypass reports Character Off. Saved changes use the existing
restart workflow.

If Restart refuses saved settings before they change, the page reports the
reason and keeps the previous applied effect. The saved update can be applied
with Restart once the original input has recovered.

![Robot is applied while Chipmunk is selected in the saved profile](images/character-applied-voice.png)

Character native acceptance covers all choices, persisted payloads, unchanged
cleanup/bypass, explicit restarts and global Stop. Selecting a factory voice
preset through Ctrl K leaves Character for Equalizer, where its preset row is
visible; navigation itself does not change settings or start audio. The pitch-delay note stays
above the choices at 940x640. [Wide controls](images/v0.12.0/character-voices.png),
[minimum-size controls](images/v0.12.0/character-voices-940.png), and
[explicit restart state](images/v0.12.0/character-restart.png) use synthetic fixtures.

Input-only changes also show the Restart dock without making the profile dirty.
The picker initializes from the running input, preserves an unavailable selection
and disables capture/restart until an available input is chosen explicitly.
[Input switch at minimum size](images/v0.8.1/input-changed-940.png) and
[unavailable selection](images/v0.8.1/input-unavailable.png) use synthetic sources.
Confirmed Stop replaces older restart/error feedback with its own status; cleanup
failures remain errors. If PipeWire 1.6.2 still hosts a legacy microphone, the
service reports that it retained the export and advises signing out and back in.
Current native microphone sessions use the existing Start, Restart and Stop
controls. Switching direct inputs during Restart completes after the previous
graph is detached and the replacement graph responds. The pending Restart
clears when the service confirms the requested input.

## Event-driven attachment refresh (0.8.4)

The desktop worker subscribes to processed udev USB/hidraw/video4linux events
before its first discovery snapshot. Interface bursts coalesce for150ms, bounded
by500ms under continuous events. Device events and user requests wake the same
worker through pollable descriptors; no background monitor retains its request
sender after closing the window. Manual commands retain priority. Periodic
three-second service status refresh remains for audio/battery/wireless state and
missed-event/monitor failure recovery. This alone does not grant hardware-read
proof or start capture. Supported getters are scheduled automatically as
described below.

## Service replacement (0.9.0 development)

Before showing gear or profile creation, an unavailable or mismatched service
shows a connecting/upgrade state. Older idle services upgrade automatically.
Microphone processing, playback EQ, macros, reserved camera previews or unknown work require an explicit
Restart action explaining that it stops processing. The development app queues
the restart with the peer this window inspected. Earlier queued requests and
periodic status reads use their usual service calls. Newer services are
preserved. Device-read failures from a reachable service do not mark it
unavailable, and version recovery never replays a failed settings write.

![Synthetic active service upgrade](images/v0.9.0/service-upgrade-active.png)

![Synthetic matching service after Restart](images/v0.9.0/service-upgrade-complete.png)

These images record the 0.9.0 flow with private fake inventory, not user devices
or profiles. The current fixture follows the source IPC version (10 in 0.10.0)
and starts as a published0.8.4/IPC8 peer; newer-only activity fields are omitted
for that older peer. Native X11/Wayland verification is rerun for final preview
integration. The current camera controller is described below.

## Settings audio output

The Audio output card shows the level reported by the audio server and
holds a user edit until Apply. The slider follows the reported level when
there is no edit. A missing or replaced output clears the previous edit from
any page, even if the replacement keeps the same name. The slider follows the
latest reading. Settings asks for an available output while the selection is
missing and displays the level alone if the audio server reports no usable
output identity.

![Settings audio output with a synthetic speaker and verified current level](images/settings-audio-volume.png)

## Camera preview (0.10.0 development)

For a BRIO, including MX Brio 705, that reports the field-of-view extension,
**Image → Framing and power** shows a menu with 65°, 78°, and 90°. The app uses the current camera
angle on first read. Choosing an angle uses live adjustment and readback.
Discard restores the previous angle. Use defaults skips the setting if the
camera provides no default.

![Field-of-view menu on a synthetic BRIO camera](images/brio-field-of-view/angle-menu.png)

[BRIO field of view verification](research/2026-12-11-brio-field-of-view.md)

For MX Brio and Brio 500 with the matching Video Pipe extension, the same
card includes the **Show mode** switch. Mode changes allow time for the
camera's framing adjustment and reread the current zoom and angle. The live
edit history restores the mode before the affected framing values on Discard.
The operation uses the usual current-value checks and leaves preview running.
When Show Mode is on, the visible Image page checks the camera every second
between edits. Untouched values display the latest observed framing. If the
camera's framing differs from a user's edited setting, the row shows the
current camera value below the draft. Leaving Image restores the normal read
cadence. A stale restoration attempt shows the existing confirmation dialog.

![Show mode and framing values with generated MX Brio video](images/mx-brio-show-mode.png)

![Current camera angle displayed alongside the edited angle](images/mx-brio-show-mode-current.png)

[Show Mode verification](research/2026-12-21-camera-show-mode.md)

**Image processing** appears when the driver reports wide dynamic range,
image stabilization or a sensor HDR mode. The switches and menu use the
camera's reported values and the same live readback and Discard flow as the
rest of Image. Switches show **On** or **Off** and expose the camera control's
name to assistive technology. Long driver-provided names wrap within the
control row. The HDR menu uses options provided by the driver. On a StreamCam
with the supported extension, the same section shows **Image stabilization**.
When the camera reports a change to zoom after toggling stabilization,
Discard restores zoom after restoring the previous mode.
StreamCam, Reach, BRIO, BRIO 4K Stream Edition, Brio 500, 501 and 505,
MX Brio and MX Brio 705 show a binary **HDR** switch when the camera reports
the matching backlight compensation control and no separate standard HDR or
wide dynamic range control. The ordinary backlight setting is retained for
other devices and ranges.

The MX Brio also shows Tint and Vibrance under **Image**,
Exposure compensation under **Exposure**, and White balance warmth under
**White balance and focus** when their measured extension controls are present.


![Driver-advertised image processing controls with a synthetic camera](images/camera-processing.png)

![Live stabilization and zoom readback with a synthetic StreamCam](images/streamcam-stabilization.png)

![Live HDR control with a synthetic StreamCam](images/streamcam-hdr.png)

![Live HDR control with a synthetic BRIO 4K Stream Edition](images/brio-hdr.png)

![MX Brio extension sliders with generated video](images/mx-brio-image-controls.png)

[Wrapped StreamCam control names with generated video](images/camera-control-labels.png)

The preview card offers **Mirror** and **Grid** beneath the image. They work
before or during capture and store per-camera interface preferences. Mirror
flips the displayed texture horizontally. Grid draws two vertical and two
horizontal guides within the fitted image, including a letterboxed compact
preview. Neither control requires starting a new camera session or saving a
hardware profile. The resolution menu defaults to **Auto resolution**. An
explicit choice uses the selected advertised size, restarts an active preview
after releasing its previous lease, and is remembered independently for each
camera. An unavailable remembered choice can be replaced with Auto or an
available resolution. After choosing a size, the **Auto fps** menu offers that
size’s advertised frame rates. An explicit rate is remembered with the size,
and changing the size resets the rate to Auto. Changing either setting during
capture reopens the owned preview. The control pane remains independently
scrollable.

![Generated preview with an explicit 60 fps choice](images/camera-preview-frame-rate.png)

![Generated preview at an explicit 640 × 360 resolution](images/camera-preview-resolution.png)

![Mirrored generated preview with framing guides](images/camera-preview-mirror-grid.png)

![Framing guides within a compact preview](images/camera-preview-mirror-grid-compact.png)

Image places a preview card beside independently scrollable camera controls on
wide windows. At 940×640, a compact card pairs preview identity/actions with a
128px letterboxed stage above an independent control scroll pane. Start/Stop,
video and the header's Retry camera read stay visible while scrolling to lower
camera controls. With a profile selected, Image keeps the save dock present so
the first edit does not shift a slider during a drag.
The card appears even without a profile, successful control read or any returned
controls. Ordinary settings operations do not queue preview Start/Stop.
A control read error appears in the controls pane while the preview and header
stay in place. Retry clears the error after a successful read. Reconnecting
retires the prior connection's error and triggers a new read. When the read
confirms a new camera connection, Image clears the old frame and closes the
preview. The user can retry after the previous session finishes stopping.
If the preview worker confirms the USB connection changed before the desktop
gets a controls reply, the preview card also clears the old frame and offers
**Retry preview**.

![A generated preview stays live while a camera control read error is visible](images/camera-read-error.png)

![Retry preview after the fixture reports a new camera connection](images/camera-preview-controls-reconnect.png)

An unconfirmed mode write asks for **Retry camera read**. Discard then verifies
the previous mode and compares the stable writable settings with the camera's
pre-write values. A complete match clears the draft and keeps preview open.
The restoration notice remains when those original values are unavailable or
a setting still differs.

![Generated camera preview after Discard verifies restoration following an unconfirmed mode edit](images/camera-mode-discard-recovered.png)

When a driver enumerates a control without returning its current value,
Image shows **Value unreadable** in that row. The count shows how many
current values were read. **Use defaults** skips unreadable rows and modes
that depend on an unreadable manual value. The mode row names the value to
read first. **Refresh controls** retries the missing values. Independent
controls can still be edited and restored.

![A synthetic camera with readable contrast and an autofocus switch waiting for a focus read](images/camera-values-unreadable.png)

Start begins one owned session. Starting and Live expose Stop; Stopping disables
another Start until the worker has joined. Off/Error exposes Start/Retry.
The preview shows the same busy message if the driver denies opening the
camera, negotiating its format, allocating buffers or starting capture.
Close the other app using the camera and choose **Retry preview**. The preview
control keeps its visible keyboard focus as it changes between Start, Retry and
Stop. Enter and Space activate the current action.

![Keyboard focus on Retry preview after a synthetic StreamCam reports busy](images/camera-preview-busy.png)

Each new attempt uses a new UUID and generation. Only a complete validated latest RGB
frame reaches an egui texture; errors, Stop and navigation clear it. Subscription
waits until a route/snapshot change and its preview reconciliation finish, so a
delayed response cannot start capture midway through navigation. The device
name and preview status identify the current session. A transient truncated
frame or an MJPEG frame at an old resolution leaves the current image visible
until a valid frame arrives. Sustained frame loss reaches the existing Error
and Retry state.
[Preview recovery tests](research/2026-12-13-camera-payload-recovery.md).

Start also records the current USB connection. If the camera reconnects before
capture opens, the preview reports that the connection changed. Refresh devices
and choose **Retry preview**. The next attempt records the new connection.

![Preview Retry after reconnecting a synthetic StreamCam](images/camera-preview-reconnected.png)

[Preview reservation verification](research/2026-12-13-preview-connection-reservation.md).

When a running preview loses its capture device, the disconnect error clears
the image. Reconnect the camera and use **Retry preview** if Image is still
open, or open Image and choose **Start preview** again.

![Retry after disconnecting a generated webcam preview](images/camera-preview-disconnected.png)

[Disconnect recovery verification](research/2026-12-15-camera-preview-disconnect.md).

Starting preview picks a rate from the Linux driver's advertised intervals
for the negotiated format. Drivers without interval enumeration use their
own rate. [Camera preview negotiation](research/2026-12-11-preview-frame-intervals.md)

The selected camera must actually remain in the snapshot; the disconnected
device display fallback cannot retain capture. Leaving Image, disconnect, close
intent and the custom minimize button stop preview without saving/discarding a
draft or changing microphone state. Logic also reconciles reported viewport
visibility while hidden. If a compositor withholds redraws without reporting
visibility, the development build allows three seconds before stopping preview.
A visible, unfocused window can keep preview running while redraws continue.
Restoring the window or cancelling a dirty close dialog leaves preview Off until
explicitly started. The draft stays open when you cancel the dialog.
[External minimize verification](research/2026-12-16-camera-preview-external-minimize.md).

**Discard and close** accepts the click during an automatic read. The app
waits for camera restoration before closing and offers recovery if restoration
fails.

![The synthetic camera restoration dialog while closing during an automatic read](images/camera-restore-before-close.png)

Release 0.12.1 keeps preview running through recoverable flagged/empty driver
buffers within the original frame deadline, with a 32-consecutive-buffer limit.
Discarded payloads are not displayed or counted as valid frames. Hard metadata,
mapping, decode and I/O errors still retire capture. See [recovery acceptance](research/2026-12-10-camera-frame-recovery-acceptance.md).
The layout and existing synthetic screenshots are unchanged. Image settings
require Save/Apply in published 0.12.1. Development 0.13.0 adds the reversible
live adjustments described below.

![Synthetic moving preview at wide size](images/v0.10.0/camera-preview-wide.png)

![Synthetic preview while editing a lower control at minimum size](images/v0.10.0/camera-preview-940.png)

These images contain generated video and synthetic devices/profiles. They are
not camera captures. [UI acceptance](research/2026-12-10-camera-preview-ui-acceptance.md)
records native input, changing pixels, recovery and cleanup boundaries.

## Headphones (0.9 candidate)

Headphones opens Playback EQ beside Onboard EQ. The former Software equalizer
destination opens this same mode. Original presets appear inline and in Presets;
microphone-only devices keep their microphone workflow. Speakers do not receive
headset-only inspector controls. The graph shows fixed-frequency gain guides,
with vertical0.1dB dragging, focused Up/Down edits and numeric entry.

Save, Start and Update are separate actions. Output selection is explicit and
excludes Logilux playback exports. The running profile/revision remains visible
through draft edits; acknowledgements must match the frozen saved owner/revision
and gains. Late startup replies cannot clear a pending Stop. The header offers
Stop EQ across navigation, failures and pending startup; both microphone and EQ
Stop controls fit at940px. The profile chooser narrows and busy feedback stays
beside the logo to preserve their space.
When the virtual playback route is active, a slow successful server inventory
keeps its running status and output. The monitor allows one second for each
check and retries a timeout; a consecutive timeout appears in the existing
error status while the owned route is cleaned up.

The sticky footer keeps Save and Start/Update available while the body scrolls.
Ten numeric controls fit one row at1280px and two rows below the graph at940px.
Onboard and sidetone/sleep badges remain explicitly read proof. Last hardware
attempt is historical feedback; it does not prove the current revision applied.
In development0.11.0, hardware Apply requests name the intended saved revision.
Only a response matching profile, device and revision can confirm the operation;
newer saved revisions or dirty drafts retain their pending settings. The existing
layout and historical-result label are unchanged.
The Onboard graph explicitly labels saved profile gains and offers Use current
gains to copy the last device read. Headset requests recheck the receiver
connection. After a reconnect, the Gear entry waits for a new battery reading.
[Receiver connection checks](research/2026-12-13-pro-x2-connection-verification.md).

![Synthetic running Headphones at1280px](images/v0.9.0/headphones-wide.png)

![Synthetic running Headphones at940px](images/v0.9.0/headphones-small.png)

![Synthetic Stop during startup](images/v0.9.0/headphones-pending-stop.png)

[Saved revision awaiting Update](images/v0.9.0/headphones-update-ready.png) ·
[Onboard read/profile distinction](images/v0.9.0/headphones-onboard-small.png)

With the Logilux WirePlumber component loaded, stereo Playback EQ displays
“EQ is active on your selected output” beside the output name. The routing
instructions stay above the graph at the minimum window size. Bands at or above half the running sample rate
keep their saved values and take effect when the rate rises. A running
virtual route displays the guidance for selecting Logilux Headphones.
When stereo EQ starts while the component is
unavailable, the same Output section tells the user to reload the audio session
after setup and restart EQ. This guidance clears on Stop.
The virtual output stays selectable in apps while WirePlumber gives the
regular output priority for automatic playback.

During direct stereo EQ recovery, Headphones shows **Restoring EQ on the
selected output**. The output stays pinned and **Stop EQ** remains available.
Save can still record profile edits. Applying a curve waits until the original
output has a verified graph again. The fixture uses synthetic devices.

![Headphones showing stereo EQ recovery on the selected output](images/headphones-eq-recovering.png)

If the processing route fails, Headphones shows **Stopping EQ** and the
reported failure while it releases the route. Once cleanup finishes, the
page shows **EQ stopped after an error**, keeps the cause visible and offers
**Start EQ** for a compatible output. If cleanup is pending, **Stop EQ**
retries it. Direct EQ on an idle headset verifies cleanup after the output
wakes, so **Start EQ** stays unavailable until that check succeeds. The Headphones page shows Start and Update confirmation with the
running revision.

![Headphones stopping after a synthetic route timeout](images/headphones-eq-stopping.png)

![Headphones ready to restart EQ after a synthetic route timeout](images/headphones-eq-stopped-error.png)

The development build can start 5.1 and 7.1 on the regular headset before
an application starts. **Use Logilux Headphones** under **Output** selects
the multichannel export before Start. That option is specific to the selected
headset and only appears for a surround format while stopped. Both routes
use the same format, profile, Update and Stop controls. The regular output
requires installed and loaded audio components that match the renderer.
Automatic selection falls back to the multichannel export when the previous
policy is still loaded. The **5.1 surround**
selection accepts streams with side or rear surround channels.

![Surround output choice with a synthetic headset](images/spatial-playback/headphones-surround-output.png)

The **Room preset** menu selects Gaming, Entertainment or Sports while a
surround format is selected. Gaming is the default. Its independent baseline
uses measured broad speaker voicing while retaining the public directional
filters. Entertainment and Sports
apply the measured relative channel balances. Room and independent speaker
levels share the saved playback revision and Update control.

![Synthetic headset room selection with Sports active](images/surround-room-presets/surround-room-presets.png)

For Stereo, the headset lists **Stereo presentation** beside the format. Off, Super Stereo Front, Super Stereo Wide and Traditional are saved with the profile. Save and Update EQ changes the selected presentation through the active playback route; switching the format still requires Stop and Start. [Synthetic stereo presentation](images/stereo-presentation/stereo-presentation.png).

The speaker controls appear below **Playback format** for 5.1 and 7.1.
The numeric field and slider edit the same saved level. The scale uses 0
for mute, 10 for the original channel level and 11 for a small boost.
Reset restores the visible speakers only; the two side levels remain saved
while the 5.1 or stereo format is selected. Save and Update follow the
existing playback revision behavior. The LFE slider controls the centered bass
response before the stereo mix. Its frequency shaping follows independent
measurements of the existing surround reference at supported graph rates.

![Synthetic 7.1 headset speaker level controls](images/surround-speaker-levels/surround-speaker-levels.png)

Headphones shows **Waiting for a matching surround stream** before the first
stream arrives or after it leaves the selected output. A stereo stream can
stay on that output while Headphones waits. **Checking the surround connection…**
appears if Logilux temporarily cannot verify the policy’s receipt. While waiting or
checking, the selected output stays pinned and **Stop EQ** stays available.
Save can still record profile edits. **Update EQ** becomes available when a
matching stream returns and the graph is verified. If the stream moves
mid-update, the page keeps the last verified running revision and leaves the
saved curve available for another Update. If the pinned headset output
disappears, Headphones shows the disconnect. Verified release returns
the controls to **Start EQ** so a reconnected output can be selected.

![Synthetic Headphones waiting for a matching surround stream](images/in-place-playback/surround-waiting.png)

Native CI runs the surround lifecycle on X11 and Weston Wayland. The direct
5.1 fixture starts while waiting for the first stream, then checks that a saved
EQ update keeps the selected output and advances the running profile revision.
The export fixture selects **Use Logilux Headphones**, changes the saved format
from 5.1 to 7.1 and checks the new format after Stop and Start.

![Synthetic stereo EQ running on the existing output](images/in-place-playback/headphones-in-place.png)

![Synthetic stereo EQ using Logilux Headphones while the direct audio component is unavailable](images/in-place-playback/headphones-policy-missing.png)

When the AppImage falls back to Logilux Headphones because the direct audio
component is unavailable, **Open direct audio setup** opens the Settings card
without changing the running EQ or the playback device. Native packages
include the sign-out and sign-in instructions for installs and updates.

![AppImage Headphones showing the direct audio setup button with synthetic device data](images/in-place-playback/appimage-headphones-direct-setup.png)

![Synthetic 5.1 EQ running on the existing output](images/in-place-playback/headphones-surround-in-place.png)

These use private fake inventory and IPC. The
[Headphones acceptance](research/2026-12-09-headphones-ui-acceptance.md) records
exact saved values, explicit request counts and the separate audio evidence.

## Installed firmware versions

The Device tab reads installed versions on first visit for StreamCam,
eligible HID connections and direct-drive wheels whose Linux driver exposes
firmware identity. A wheel shows **Wheel base** and **Motor unit** independently, using the driver’s cached versions from its initialization. G522 LIGHTSPEED shows both receiver and headset components over wireless USB, and only the headset over wired USB. An unavailable component has an individual message. **Refresh versions** queues one retry for the
selected connection if an automatic device read is in progress. StreamCam
reports its camera application version. The PRO X 2 lists USB
receiver and headset responses independently, including loss of headset
contact. **Hardware revision · Device code** displays the raw hexadecimal
value from Device Information when available. A connection change
invalidates the displayed result. Wheel driver attribute identity changes also retire the displayed version. A second firmware-reporting interface invalidates the displayed version even if that interface has no range control. [Synthetic wheel firmware versions](images/wheel-firmware/wheel-firmware.png).

On eligible direct USB devices, **Check for updates** reads fwupd’s current
inventory and upgrade metadata. The button for that device shows
**Checking…** while the lookup runs. Other desktop controls and daemon
commands stay available. Cameras and audio devices can use this check without
a HID interface. It shows available versions, an empty result, or why the
device could not be matched. If fwupd changes the matching entry or installed
version during the lookup, run **Check for updates** again. Select an offered
version to open the review, even during an automatic device read. Review the
device and both versions, then choose **Confirm firmware update** after any
ongoing read finishes. New automatic reads wait while the review is visible.
**Back** dismisses the confirmation and resumes normal reads. The title bar shows **Updating
firmware** while the background service runs the operation. The service keeps
status available during the update. Device operations and service restart wait
until the update finishes. A verified result shows the installed version. A
staged result asks you to check the version again after any requested restart
or reconnect. Instructions from fwupd appear when the device requires manual
update mode. A lost installation reply shows **Lost the response from fwupd**
and keeps **Updating firmware** in the title bar until the original fwupd
process exits. Physical firmware installation and recovery remain open.

[Synthetic lost reply](images/firmware-inventory/camera-firmware-waiting.png) ·
[Synthetic installed versions](images/firmware-inventory/receiver.png) ·
[Synthetic StreamCam version](images/firmware-inventory/streamcam.png) ·
[Synthetic MX Brio version](images/firmware-inventory/mx-brio-firmware.png) ·
[Synthetic G522 receiver and headset](images/firmware-inventory/g522-firmware.png) ·
[Synthetic wired G522 headset](images/firmware-inventory/g522-wired-firmware.png) ·
[Synthetic lookup in progress](images/firmware-inventory/checking.png) ·
[Synthetic headset lookup](images/firmware-inventory/updates.png) ·
[Synthetic BRIO lookup](images/firmware-inventory/camera-updates.png) ·
[Synthetic firmware confirmation](images/firmware-inventory/camera-firmware-confirm.png).

## Stored receiver pairings

Modern USB HID++ receivers that identify as receivers and advertise feature
`0x1894` display their reported **Pairing capacity** on the Device page after
an automatic read. The value is **Unspecified** when the receiver reports
zero. The receiver remains selectable alongside discovered child endpoints;
a reconnect retires the old reading. **Observed paired devices** lists the
stored name, slot and wireless product ID for responding endpoints and
additional slots announced by receiver notification feature `0x1895`.
The normal receiver read fills this inventory. An announced slot beyond
address 6 is also queried as a separate child device. If its identity and
live settings can be read on the same connection, Gear presents the child
with its own name, type and settings. Sleeping or unavailable children remain
in the receiver's observed-pairing list when their stored record can be read.
Ordinary disconnection notices retain an announced pairing for stored-record
verification. Explicit removal notices retire the earlier slot and the corresponding Gear endpoint
from the current receiver read. For receivers with a USB ID
associated with both protocols, the Device page follows the protocol confirmed
by the inventory response and uses the live HID++ feature when advertised.
Existing rows remain visible during a refresh. **Refresh pairings** performs a new receiver scan with child
pings and requests arrival announcements when supported. On entry and reconnect,
the page also requests the full slot records for removal eligibility. The
**Unpair** and explicit **Confirm unpair** buttons appear for eligible slots.
If another read changes the observed slots while confirmation is open,
Logilux closes the outdated confirmation, refreshes the eligible records, and
resumes automatic device reads.
The page shows removal progress, the receiver's slot-specific acknowledgement,
the outcome of the follow-up slot read and any observed remaining devices.
**Refresh pairings** obtains a fresh inventory and confirmation.

When the observed slots and capacity admit a target, **Pair a device** or
**Pair a second device** opens a model chooser. The standard list follows the
receiver family, device role, declared receiver USB restriction and 2 kHz
compatibility requirement. POWERPLAY offers declared compatible LS1 and LS2
mouse models when it advertises the modern pairing feature. The scrollable
model chooser can display longer candidate lists. The dual list on eligible
LS2 keyboard receivers contains LS2 mice. Selecting a model presents its
activation action and asks the user to confirm receiver compatibility. The
POWERPLAY confirmation also asks the user to disconnect the mouse's original
receiver.
It also explains that an unobserved sleeping pairing may be replaced.
**Back** dismisses the selection. **Start pairing** revalidates the receiver,
and the progress state repeats the selected model's action once the window
is open. **Cancel pairing** or the title-bar **Stop pairing** closes the
window. After confirmed closure and a fresh identity read, the page shows
the selected device if it was observed. An uncertain result requires a
refresh. Complete stored-slot enumeration and physical acceptance remain
open.
[Synthetic receiver capacity and observed inventory](images/modern-receiver-capacity.png) ·
[Modern slot confirmation](images/modern-receiver-confirm.png) ·
[Modern removal acknowledgement](images/modern-receiver-removal.png) ·
[Modern target confirmation](images/modern-pair-confirmation.png) ·
[2 kHz receiver model choices](images/modern-high-rate-candidates.png) ·
[Model-specific activation](images/modern-high-rate-confirmation.png) ·
[POWERPLAY model choices](images/powerplay-candidates.png) ·
[POWERPLAY confirmation](images/powerplay-confirmation.png) ·
[Modern pairing window](images/modern-pair-window.png) ·
[Selected device observed](images/modern-pair-observed.png) ·
[Modern protocol on an overlapping receiver ID](images/modern-receiver-overlap.png) ·
[Announced slot 7 in Gear](images/announced-endpoint-gear.png) ·
[Announced keyboard's Device page](images/announced-endpoint-device.png).

Open a supported legacy LIGHTSPEED receiver in Gear and choose **Device**.
The page reads the pairings when it opens and after the receiver reconnects.
Each record shows the stored slot, the available name or reported device
type, and its wireless product ID. An empty inventory reports **No paired
devices reported**. A failed read clears the old records. Use **Refresh
pairings** to reread or retry. The initial inventory read waits for an
idle worker. With an inventory already loaded, Pair and Unpair remain
available while an automatic read finishes. The Device page shows the
queued action until the service responds. New automatic reads wait while
the confirmation is visible or a pairing operation is active.

An empty legacy receiver offers **Pair a device**. Where compatible model
descriptors are available, select the model from the menu. The confirmation
shows its activation action. **Start pairing** confirms opening the 15-second
window. Follow the displayed activation instruction when the page reports
that the window is open. If the receiver saves a different wireless PID or
device type, the page reports the mismatch and offers a fresh inventory. **Cancel pairing** on the Device page
or **Stop pairing** in the title bar closes the window. The Device page shows
when the service is closing the window and verifying the saved slot. It shows the
stored device after the service verifies the slot. If the receiver reports a
rejection and the slot check finds no saved device, the page shows the reason
and offers **Refresh pairings**. A reconnect requires a new read before pairing
again.

For an occupied receiver, eligible slots offer **Unpair**. **Confirm unpair**
disconnects the named device from its slot. **Back** dismisses the confirmation.
While Logilux verifies removal, the Device page shows progress. On success it
shows the removed slot number and the remaining pairings. When the receiver
provides extended identities for those pairings, Logilux verifies they still
identify the same devices. **Refresh pairings** rereads the receiver after
an unverified removal. Slots without a usable extended device identity are
read-only. If removal is blocked by a
button macro or automatic mapping, use **Stop macro**, **Restore button**,
or turn off automatic button mappings as prompted, then retry.

[Synthetic pairing inventory](images/pairing-inventory.png) ·
[Pairing at 940×640](images/pairing-window.png) ·
[Legacy model confirmation](images/legacy-target-confirmation.png) ·
[Legacy selected model verified](images/legacy-target-verified.png) ·
[Legacy POWERPLAY confirmation](images/legacy-powerplay-confirmation.png) ·
[Confirming slot removal at 940×640](images/unpair-slot.png) ·
[Supported receivers](research/2026-12-12-lightspeed-pairing-reference.md#legacy-receiver-inventory).

## Device buttons in Assignments

The Assignments page reads the button table on a compatible HID++ mouse
or keyboard when opened, including before a profile exists. The page shows
the number of physical controls the device marks as reprogrammable.
Expand **Reported physical controls** for IDs, default tasks and capabilities.
Choose **Read current mapping** on a row to see its remap target and active
temporary or persistent diversion, raw movement diversion and raw wheel
reporting. The mapping is read-only while any of these modes is active. A failed
mapping read stays on its row so the physical control list remains available.
**Refresh buttons** retries a failed read. A reconnect invalidates readings
from the previous connection. When a compatible native action is available,
choose it from the row and select **Apply button mapping**. The row shows
the target read back from the device. Select **Use default action** and apply
to restore it. Primary and secondary click can only be restored to their
defaults.
[Verification and limits](research/2026-12-11-assignment-controls.md)

![Assignments page with a native mapping read back from a simulated HID++ device](images/assignment-native-remap.png)

![Read-only assignment on a simulated HID++ control using raw wheel reports](images/assignment-raw-wheel.png)

With a profile open, choose an available action and select **Save mapping to
draft**, then **Save profile**. The **Profile button mappings** card lists
targets for the selected device. Profiles includes the device and counts its
saved mappings. **Apply saved button mappings** becomes available after Save.
It applies the saved revision and reports verified changes and errors together.
**Remove mapping** edits the draft. To restore a hardware mapping, choose
**Use default action** on the control row and apply it.

![Saved profile button mappings on the synthetic G502 X](images/assignment-saved-native-map.png)

![Profile summary with a single native mapping on a synthetic G502 X](images/profile-native-mapping-summary.png)

In **Profiles**, **Apply saved button mappings when active** opts that profile
into automatic native mappings. Save to enable it. Profile changes release
prior mappings on the same device connection. A manual mapping or macro
cannot take a button currently reserved by an automatic mapping. Automatic
macros and native mappings can share a profile when they use different
buttons.

![Automatic button mapping option in the synthetic profile](images/automatic-button-mappings.png)

## Arm a saved macro from Assignments

Choose **While held** in the macro editor for a sequence that stops when you
release its trigger. Save it before arming in Assignments. Select an eligible
control and a compatible saved macro under **Button macro**.
The app enables **Arm button macro** after **Read trigger button** confirms the
mapping for that connection. The service checks that the mapping and saved
macro revision still match before it changes the button. The panel names the
armed macro and button after the service confirms the session. On KDE Wayland,
grant keyboard access in **Macros** before arming a macro that contains text.
Ending that permission stops text playback and restores its trigger buttons.
Key-only macros can stay armed on the same device. Use **Restore
button** in the panel or **Stop macro** in the title bar, including after
leaving Assignments. A restore requested during an automatic device read runs
when that read finishes. If restoration fails, the panel offers **Retry restore**.
Stopping or observing a changed session clears the displayed mapping. Read the
button again to see the restored settings. Arming lasts for the current session.
If the original receiver slot no longer identifies the armed unit, restoration
waits for that unit to return. Assignments keeps the arm controls available
while another button is awaiting restoration. The title bar offers **Restore
button** when no macro is armed. A failed deletion refreshes the header with
the current restoration status. Retrying deletion also retries that macro's
pending restores.

[Assignments during a pending restore](images/button-macro/pending-restore.png).

[While-held repeat mode in the synthetic macro editor](images/button-macro/while-held.png)

[Read and arm a macro in the synthetic desktop fixture](images/button-macro/setup.png)

![Armed button macro in the synthetic Assignments fixture](images/button-macro/armed.png)

### Save and activate profile button macros

Choose a control and compatible macro under **Button macro**, then select
**Add to profile draft**. The device's **Profile button macros** card shows
the draft assignments. Choose **Save profile** to persist them or **Discard**
to restore the saved entries. **Remove button macro** stages a removal. In
**Profiles**, enable **Arm saved button macros when active** and save. The
Assignments panel lists the armed controls for this device. **Stop macro**
restores the buttons and pauses the active saved revision for the current
service session.

![Saved button macro on the synthetic G502 X profile](images/button-macro/profile-draft.png)

![Automatic arming enabled in the synthetic Desktop profile](images/button-macro/profile-activation.png)

## Capture keys in saved assignments

On **Gear → device → Assignments**, choose **Capture input** or **Capture
output** and press a key while the capture dialog has focus. For a chord,
choose **Capture chord**, hold Ctrl, Shift or Alt, then press a key. Press
Escape or choose **Cancel** to keep the prior field value. Leaving the window
also cancels capture, even if focus quickly returns. Use the number row and
left-side modifiers in the capture dialog. Enter keypad and right-side modifier
codes in the numeric fields. Click **Save binding to draft** before saving the
profile. While capturing Ctrl+S or Ctrl+K, the shortcut stays suppressed until
you release its key.

![Chord capture on a synthetic assignment profile](images/assignment-key-capture.png)

[Verification and limits](research/2026-12-11-assignment-key-capture.md)

## Automatic controls (0.8.4)

Connected supported camera, Centurion headset and HID++ devices read automatically, selected
first, with one request in flight after user actions. A successful read schedules
refresh after30seconds; ordinary snapshots cannot renew that deadline or proof.
Failures retry after2s and5s, then leave Refresh available. Persistent device error
reasons replace recurring automatic toasts. Manual controls say Refresh; blank
states explain unavailability/ongoing reads instead of requiring an initial click.
Connection epochs retire old replies, including a repeated old reply while a new
read is pending. Actual receiver-child observations avoid redundant child reads.
No capture, hardware settings writes or saved/draft replacement occurs.

![Automatic camera controls](images/v0.8.4/camera-automatic.png)

![Automatic reconnect preserving a dirty draft](images/v0.8.4/camera-automatic-reconnected-940.png)

## Frameless native resizing (0.8.4)

Five-point edge strips and ten-point corner regions request native resizing with
directional cursors. Maximized/fullscreen windows suppress the grips; title-bar
buttons stay interactive. The minimum remains940×640, including interactive
Wayland resize when a compositor ignores minimum hints. One-point native
increments keep free resize behavior while enabling the pinned window backend's
minimum constraint. A small bottom-right mark makes the interaction discoverable.

Actual pointer drags pass seven checks on private Openbox/X11 and Weston desktop
Wayland: edge, both opposite corners, minimum, maximized suppression, Restore and
Close. These checks do not substitute XConfigure for a user drag. Wayland logs
contain exactly four native resize requests and committed client dimensions.
KWin's private Wayland session also passed pointer-driven resizing and the
title-bar actions at 100% and 125%. At fractional scale the window waits
for logical monitor dimensions before correcting its startup size. The
correction runs once, before ordinary manual resizing. In a private KWin
session the same window kept its logical size across moves between 100% and
125% outputs. Native resize, maximize and restore worked on the new output.
[KWin resize evidence](research/2026-12-12-kwin-fractional-resize.md).
Private GNOME 46 and 50 Wayland sessions also passed the resize and title-bar
button checks at 100% and 125%. [GNOME resize evidence](research/2026-12-13-gnome-resize-and-pro-x2-routing.md#gnome-wayland-resizing).

![Actual private Wayland resize at minimum](images/v0.8.4/window-minimum.png)

At startup Logilux requests one paint even if eframe considers the window
hidden. Eframe can then show the main window after rendering its first frame.
After one second without a visible X11 window, Logilux checks whether its
own window is still unmapped and retries the map once. The request respects
minimize and close requests and leaves focus to the window manager.

Device access setup appears in Gear when Logilux's own policy is missing or
outdated, and always remains inspectable in Settings. **Set up device access**
opens administrator authentication in a separate local job, outside device RPC.
Cancellation leaves drafts, queued device work and live microphone processing
intact. Success refreshes inventory and automatic getters; it never applies
profile settings or restarts audio. Administrative masks are shown with their
path for review. The GUI and session service stay unprivileged.

Opening or refocusing Gear or Settings refreshes the installed policy status.
Gear's **Refresh** checks policy along with devices. **Set up device access**
checks again before asking for authentication so a package installed in the
meantime clears the setup prompt. **Repair device access** remains available
for reapplying a current policy.

Synthetic setup screens: [Gear](images/v0.8.4/device-access-gear.png),
[Settings at 940×640](images/v0.8.4/device-access-settings-940.png) ·
[Settings after refreshing an installed policy](images/device-access-current.png).

Settings also offers **Repair device access** to reapply an installed policy
after deferred activation, with explicit administrator authentication. A
deferred activation appears as a warning after setup. For HID++ ownership,
the warning names the systemd step that failed. A missing ownership socket
produces a setup or repair message when a tracked command is requested. If
another account owns that connection, the message asks the user to reconnect
the device or receiver. Both reuse the existing setup and error surfaces.

![Deferred HID++ activation warning in a synthetic setup fixture](images/device-access-deferred.png)

The AppImage offers **Set up direct audio** in Settings. It installs
the bundled PipeWire and WirePlumber component for the current user
in a local job. The same card reports whether the staged audio files
match this AppImage. It checks in the background when Settings opens or
the window regains focus. If a staged file is missing or different, it asks
the user to update the setup. When a different system-installed policy
takes precedence, the card asks for a matching native package before
signing out. The update confirmation keeps the native-policy warning visible
after the staged files match. When the latest read reports matching files
and no conflicting native policy, the card can offer **Restart audio
session…**. The confirmation names the audio services and explains the
interruption. It reloads the user configuration before restarting PipeWire
and WirePlumber, including PipeWire’s PulseAudio service if it is running.
Users can sign out and back in to load changes on other desktops or after
removing the setup.
Headphones and Microphone report the route actually used by the running
effect.

![AppImage direct audio setup in Settings](images/appimage-audio-setup/settings-direct-audio.png)

![AppImage confirmation before restarting PipeWire and WirePlumber](images/appimage-audio-setup/restart-appimage-audio.png)

## AM microphone preset

**AM** loads the measured noise recovery in **Signal cleanup**. Open
**More** on Noise reduction to see its 270 ms Release. Saving stores
that value in the profile. The existing microphone restart applies the
saved settings when processing is running. Native X11 and Wayland
fixtures verified the displayed value and saved preset with generated
device state.

![AM noise reduction release](images/microphone-am-release.png)

## Measured voice-stage timing in 0.12.0

The existing microphone transport note now states that noise reduction,
gate/compressor and limiting add up to 20 ms of buffering/processing delay.
Processing compatibility includes the newly compared factory gate/compressor
component while retaining the distinction from full-chain equivalence. Controls,
profile fields and explicit Save/Restart behavior are unchanged. Updated [wide](images/v0.12.0/character-voices.png) and
[minimum-size](images/v0.12.0/character-voices-940.png) synthetic captures show
the new note; two 50-command native flows pass on X11 and Weston Wayland.

The downloaded 0.12.1 AppImage passes 22 generated desktop flows/450 commands on
private X11/Wayland, including all nine preview flows on each. Frame recovery adds
no layout changes; existing synthetic preview screenshots still describe the
interface. [Published acceptance](research/2026-12-10-0.12.1-release-acceptance.md)
distinguishes these checks from physical camera/compositor acceptance.

Version 0.13.0 previews camera slider, toggle and menu edits immediately,
coalescing gestures for 75 ms and sending one checked command at a time. Untouched
rows show current hardware values; a newer edited value stays visible while an
older readback updates hardware metadata. Automatic/manual flags refresh after
successful writes. Use current values changes only the profile draft; Use defaults
previews writable defaults with manual values before automatic modes.

The dock distinguishes previewing from saving. Save commits only matching history
after its exact acknowledgement. Discard, Discard and switch, and Discard and close
restore camera values in reverse order before clearing edits or leaving. A visible
restoration dialog offers Keep editing, refresh/retry, and an explicit choice to
leave camera changes when restoration fails. It keeps Stop preview available.
Discard opens the restoration dialog during an automatic device read or a
live camera write. Restoration waits for the request to finish and reverses the
confirmed edits before clearing the draft.
[Discard during a camera write](research/2026-12-16-camera-discard-during-write.md).
Restoration checks the last previewed value, preserves detected external changes,
and never sends an old connection's queued writes to a reconnected device. A crash
or power loss cannot guarantee restoration; the camera may retain its last value.
Automatic-mode changes preserve fresh manual baselines, including values never
edited directly. Save clears only its submitted display overrides; newer gestures
stay visible. Preview history belongs to its source profile: copy, delete and
switch cannot silently abandon it. An uncertain mode write with an unknown
dependent baseline reports incomplete restoration and requires an explicit leave
choice. Reads and writes use a bounded owned helper, and writes bind to the
connection observed by the read. This published 0.13.0 interaction uses IPC13.
[Design](superpowers/specs/2026-12-10-camera-live-controls-design.md).

![Generated camera image after a live slider edit](images/v0.13.0/camera-live-preview.png)

![Generated camera image restored by Discard](images/v0.13.0/camera-live-restored.png)

![Camera restoration waiting for a held background read in a synthetic Wayland session](images/camera-discard-background-read.png)

Saved camera Apply captures the connection from the most recent verified
camera read. It accepts one click during an automatic read, including a
refresh of the selected camera, and sends the request when the read finishes.
The refresh keeps the last verified controls and the Apply position in place.
A failed read retires the cached controls. If the camera reconnects before
the request runs, Apply reports the connection change and waits for a new read
before enabling another attempt.

![Saved settings Apply rejected after a synthetic camera reconnect](images/camera-apply-connection-refused.png)

These screenshots use generated frames, fabricated devices and private profiles.
The frame color follows the fixture camera's verified brightness; no user image or
physical camera state is included.

![Live camera controls with Stop accessible at minimum size](images/v0.13.0/camera-live-compact.png)


Published 0.13.1 stabilizes the live-camera footer. Save keeps a constant
button size and stays disabled while an Image control is being dragged or its
live writes are queued/in flight; releasing and confirming the write enables
Save once. Ctrl+S uses the same condition. Apply stays at a fixed position,
and its saved-revision/dirty-draft guards remain. The user confirms immediate
StreamCam edits and Discard restoration in 0.13.0, while reporting this footer
defect. [Reproduction and verification](research/2026-12-10-camera-footer-stability.md).


![Synthetic camera footer while a slider remains held](images/v0.13.1/camera-footer-held.png)

![Synthetic camera footer after release enables Save](images/v0.13.1/camera-footer-released.png)

These 0.13.1 source-build captures use generated frames and private synthetic
settings. Apply has the same position in both states; Save changes availability
once the drag and live writes finish. No user camera image is included.


![Synthetic camera footer at the minimum window size](images/v0.13.1/camera-footer-940.png)

Wide and minimum-width rendered checks keep Apply inside the viewport with fixed
bounds across live pending/idle states. All 26 native camera flows pass across
private X11/Wayland, including minimum-size controls.

The actual published 0.13.1 AppImage passes the core and footer flows on both
private backends (four flows / 82 commands), independently of the source-build
images above. See [published acceptance](research/2026-12-10-0.13.1-release-acceptance.md).

Logilux 0.14.0’s audio transport accepts bounded auxiliary layouts without
changing the Headphones/Microphone controls or effects. The selected physical
layout stays pinned through native formats and route verification; unsupported
layouts provide an early device-profile diagnostic. A unique compatible output
belonging to the selected headset is read-only and automatic. A picker appears
only for multiple compatible outputs belonging to it; unknown association and
unsupported layouts do not fall back to another device. Service Start repeats
ownership validation and retains the exact target identity into the worker.
Global Stop and the original running owner remain intact across navigation. [Evidence](research/2026-12-10-headset-audio-routing-acceptance.md).

![Synthetic Headphones with an automatic associated output](images/v0.14.0/headphones-wide.png)

![Synthetic Headphones at minimum size](images/v0.14.0/headphones-small.png)

![Synthetic unsupported output diagnostic](images/v0.14.0/headphones-unsupported.png)

These 0.14.0 captures use fabricated devices/settings and private
IPC. The six native flows / 258 commands pass on X11 and Weston Wayland, including
unique/multiple/missing/unsupported output selection and saved-revision EQ/Stop.
No user image, hardware state or physical audio is used.


While EQ is running, recovering or stopping, the output label uses the
original PipeWire identity. If the headset reconnects under the same name,
the old output shows as unavailable and **Stop EQ** stays accessible.
**Start EQ** asks the service to verify the identity shown when you clicked.
**Start EQ** and **Update EQ** stay available during an automatic device
read and run after the read finishes. Pending profile writes still block
these actions.
Stopped selection still chooses the only compatible output automatically
or asks you to choose among the device's outputs. The service also
rechecks the selected USB device's association before startup.

![Synthetic playback output after a same-name reconnect](images/headphones-output-reconnected.png)

The synthetic Running snapshot above represents the interval before the next
worker status arrives. It identifies the original target as unavailable and
keeps Stop visible; the live worker independently detects replacement and stops.

The 0.14.0 public AppImage repeats these six audio flows and the four camera
preview/footer flows across X11 and Wayland. The tests used synthetic device
data and private state.
[Published acceptance](research/2026-12-11-0.14.0-release-acceptance.md).


## Headphones surround format

The playback EQ Start and Update actions remain available while a read-only
device inventory snapshot is queued. Once the service reconnects, a Refresh
queued during restart also permits these actions. A pending profile save,
changed device topology or another foreground operation still waits for
reconciliation.

The Logilux Headphones export has low automatic routing priority and remains
selectable in the app that needs it.

Headphones places the saved playback format beside Reset curve. Stereo
keeps the existing playback path. The headset's optional 5.1 and 7.1
formats expose matching channels on Logilux Headphones and render them
to the same selected physical stereo output. The running format is
shown with the active profile revision. A compatible stream can stay on
the selected headset at PipeWire graph rates of 44.1, 48, 88.2, 96, 176.4
or 192 kHz. After a clock change, the direct surround status
follows the new graph's attachment and gain readback. A saved format
change asks the user to stop and start playback. Saved equalizer changes can still update a running stream
in the same format.

[Private audio and desktop verification](research/2026-12-11-spatial-playback-integration.md).


![Synthetic 5.1 playback through the selected headset](images/spatial-playback/headphones-surround.png)

The desktop flow saves 5.1 and 7.1 formats, confirms the running route
continues in its saved format, and checks the new format after Stop and Start.


## Active service upgrade notice

When a verified older service still holds work, Gear names the older
version and the specific active reservations. The explanation appears
on the upgrade screen. The explicit Restart action ends the named work
and the button shows progress during the handoff. The normal device
view and any required device access prompt return after a matching
service answers with an inventory.

If work starts between the initial idle check and the attempted shutdown,
Gear shows the same upgrade screen after the client reads the active work
from the older service.

When switching to an AppImage after removing a native package, the same
screen names any reserved work and explains that the running service's
executable was removed. An idle service hands off automatically.

![Synthetic upgrade notice showing a reserved microphone session](images/service-upgrade/active-microphone.png)

![Synthetic upgrade notice after a camera adjustment starts during the idle check](images/service-upgrade/late-camera-adjustment.png)

## Application profiles

When opening Image releases a linked camera profile, editing waits for a
fresh reading after an interrupted restore. The service verifies the
previous values before granting the editor control, or releases ownership
if it confirms a disconnect, replacement or outside change.

In Profiles, save an absolute executable path or a Steam App ID to link a
profile on X11, KDE Plasma 6 Wayland or supported GNOME Wayland versions.
**Steam library** searches the local
installation by title or App ID. Choosing a result updates the open draft.
Use **Save profile** to keep it. The picker can refresh its list and can be
cancelled without altering the draft.
The list and Gear show the active profile. Opening a profile in the editor
holds it through later focus changes. **Make active** sets the fallback,
and the persistent selector holds its profile through focus changes.
The service monitors configured links even while the desktop window is
closed.
The executable field reports when the desktop session lacks detection.
On KDE Plasma 6, the service uses the local compositor's Wayland window
events. The manually selected profile takes over while the compositor is
unavailable.
On GNOME Wayland, **Install GNOME integration** installs the bundled
per-user extension. The confirmation explains how to activate it after signing
in again. When the service detects foreground apps, the setup button is hidden.
[GNOME profile setup with synthetic data](images/gnome-foreground/gnome-setup.png)

Linked profiles offer **Apply device settings when active**. The checkbox
edits the draft. Save the profile to enable automatic changes to supported
HID++ mouse, keyboard and white light settings. Both profiles need saved
values for the device. A brief focus change leaves the hardware alone. HID++ settings and
saved steering range restore the desktop profile on the connection that took
the override. If that connection was replaced, an active linked profile can
apply its saved values after verifying the new connection.
If another tool changes the live steering range or white light during a linked
session, leaving the app or stopping the service keeps the other tool's setting.
An external light adjustment during a delayed retry also relinquishes the
override. An already matching light needs no restore operation.

**Use saved playback EQ when active** follows a linked profile on an already
running playback route for the same device and format. The playback status
identifies the linked curve. When the link loses focus, the route returns to
the last manually applied curve. A different input format needs an explicit
Stop and Start.

**Use saved microphone processing when active** changes the processing of
an already running microphone on the same saved device. The Microphone
page shows the linked profile. The transition keeps the current input
and virtual output while warming and crossfading the new processing.

**Apply to device** stays available during a read-only automatic refresh and
queues one saved-revision request. Duplicate clicks cannot queue another
Apply. The worker rejects requests if device topology changes before sending
them. On HID++ devices, Apply checks the current connection and returns
individual readback results. If a command times out, Apply only tries
the remaining settings after it confirms the same connection and checks control
mode again. A connection change stops the remaining writes. Refresh the device
before trying Apply again.

**Apply device settings when active** checks the same HID++
connection after the last reply for each automatic DPI, polling rate, RGB
lighting or white light change. If the device changed during the command, leaving the linked app
does not schedule a fallback write for the displaced device.

**Apply saved camera settings when active** uses the linked profile's saved
image settings. When you focus the Image page, the service releases the
automatic settings and refreshes the controls before enabling sliders.
Pending live edits keep the camera reserved for Save or Discard when the
desktop moves to another window. This also applies when preview is stopped. When a USB camera reconnects, the foreground
profile measures a fresh baseline for that connection before applying its
saved values. Changing an automatic mode requires a stable reading of the
manual control it can overwrite. A pending manual edit retains priority.
Profile Apply and restore check the relevant mode again before writing a
dependent setting. A readable, stable mode can guard the write even when the
driver marks the mode read-only. Independent settings can still apply if a
dependent setting loses its mode or manual baseline during profile Apply.
Restoration checks the recorded values before it starts. An outside edit
keeps the affected setting and any mode or manual control that depends on
it. Other settings can still return to their previous values. If a reading
fails during restoration, settings with verified readings can return first.
The Image editor waits while the unresolved settings are still being checked.
Diagnostics reports pending restoration and retained outside edits.

Camera **Apply to device** also uses one bounded device session. Camera mode
settings are applied before their dependent values. A final read checks the
whole batch, so a later control change can mark an earlier value as
unconfirmed. **Refresh controls** reports the current values after an
unconfirmed result.

![Active application profile with a synthetic executable](images/application-profiles/active-profile.png)

![Steam library picker with two synthetic installed games](images/application-profiles/steam-library.png)

### Profile Lua editor

**Add Lua script** is next to the profile name field. It creates a disabled
local template and scrolls the profile workspace to its source editor. **Edit Lua script** returns to the editor.
The code, enabled checkbox and Remove action are part of the current draft.
Only saving the profile changes the active script. The status and bounded log
show the service's running state for that profile. Imported or copied scripts
retain their source and require explicit enabling. The editor lists the supported
profile events, named macros, keyboard and mouse input, M-key banks, mouse-button state, logging and timing functions.
The **Gaming-key events** selector assigns a connected gaming keyboard to the
script, or leaves G/M key routing with the keyboard. The saved script status
shows when the G/M key reader is listening and reports routing failures.
Lua can read and select its current M-key bank. The selected keyboard's M-key
presses update the bank, and supported indicator commands use the same verified
connection as the reader.
The independent **Mouse-button events** selector enables physical callbacks for
one compatible connected mouse. Its status indicates whether the mouse reader
is listening and reports separate errors. Users can clear either selection
without changing the other. The mouse keeps its normal native button behavior.

![Lua editor and active script log with synthetic data](images/profile-scripting/active-lua.png)

![Gaming-key routing and active script status using a synthetic G915](images/profile-scripting/active-gaming-keys.png)

![Mouse-button and gaming-key routing with synthetic devices](images/profile-scripting/active-mouse-buttons.png)
