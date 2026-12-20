# Linux wheel tuning controls

The new-lg4ff driver documents global gain as a 16-bit integer from zero to
65,535. It operates independently of a game's force-feedback gain. The
Logitech direct-drive/TRUEFORCE driver documents `wheel_strength`,
`wheel_damping`, `wheel_trueforce` and `wheel_sensitivity` as percentages.
Its raw `gain` alias can refer to the same strength. The independent Rust
adapter uses the percentage strength attribute when present and otherwise
checks the raw gain interface. The G923 Xbox experimental force engine
can use its documented strength control, while damping and TRUEFORCE controls are confined to the direct-drive bases.
Sensitivity is offered only on the native RS50 USB ID `046d:c276`. The pinned
driver documents unsupported response-curve writes on the compatibility IDs
`046d:c268` and `046d:c272`, even though a cached sysfs value may be present. The first tuning implementation required
an observed desktop mode because onboard setting writes can persist immediately.
The later native RS50 onboard implementation is described below.
[New-lg4ff gain](https://github.com/berarma/new-lg4ff/blob/2092db19f7b40854e0427a1b2e39eda9f8d0c3cd/README.md#gain) ·
[TrueForce sysfs API](https://github.com/mescon/logitech-trueforce-linux-driver/blob/3a1fceb63722a904cd95e203891f14fc07decb54/docs/SYSFS_API.md#wheel_strength).

The implementation only considers the existing allowlisted wheel model and
bound driver. Each observed file records its connection and baseline. The
write worker opens exactly the observed attribute, rechecks the full reading
and connection before writing the bounded raw value, then confirms readback.
Ambiguous multi-interface readings become read-only when equal and disappear
when conflicting. The driver's existing access policy controls who can apply values. The direct-drive driver packages include their own device-access rules. [Driver installation](https://github.com/mescon/logitech-trueforce-linux-driver/blob/3a1fceb63722a904cd95e203891f14fc07decb54/README.md#install).

Generated sysfs tests cover native 16-bit gain, percentage strength and its
raw alias, damping, TRUEFORCE, native RS50 sensitivity, unsupported driver attributes,
invalid values, stale baseline, replaced inode, onboard mode and ambiguous
interfaces. The real private daemon service also verifies the gain adjustment
and later snapshot. Physical wheel acceptance, motor behavior, firmware
storage and additional force-feedback controls remain open.

The referenced direct-drive driver returns cached driver settings from its show functions. The sensitivity field is explicitly a write-through cache because the hardware does not report that slider value. The Logilux receipt therefore confirms the driver state. Physical steering-response and motor-torque measurements remain open. [Pinned driver implementation](https://github.com/mescon/logitech-trueforce-linux-driver/blob/3a1fceb63722a904cd95e203891f14fc07decb54/mainline/hid-logitech-hidpp.c).

## Native editor verification

X11 and Weston Wayland each completed 42 commands with four verified tuning
requests, no profile saves or physical writes, and removal of the temporary
state. The fixture held an automatic background read while applying force
feedback strength, then confirmed that the independent damping draft remained
available. It applied damping, TRUEFORCE and sensitivity and checked the
read-only sensitivity state before enabling the synthetic permission. The
existing range, pedal and centering fixtures also passed on both backends.
The focused wheel tests passed 14 cases through the driver and service.

![Synthetic wheel tuning](../images/wheel-tuning/wheel-tuning.png)

The hosted X11 fixture recognized the correct damping confirmation as `RS5O`
when reading the model name. The screenshot assertion now allows that explicit
OCR alternative for the model glyph, while checking the full confirmation and
exact device ID for every adjustment request.

## Force feedback filter

The referenced driver documents `wheel_ffb_filter` as an integer level from 1
through 15. `wheel_ffb_filter_auto` is the distinct automatic-mode flag.
The implementation preserves the level when toggling automatic mode and
preserves the automatic flag when writing a level. The compatible G PRO
firmware path provides the level but its automatic setter is unsupported.
Logilux exposes automatic mode on the native RS50 ID only, and the level on
the documented direct-drive paths. Values are validated before writes and
follow the existing desktop-mode and exact connection checks.
[Driver sysfs API](https://github.com/mescon/logitech-trueforce-linux-driver/blob/3a1fceb63722a904cd95e203891f14fc07decb54/docs/SYSFS_API.md#wheel_ffb_filter) ·
[Driver implementation](https://github.com/mescon/logitech-trueforce-linux-driver/blob/3a1fceb63722a904cd95e203891f14fc07decb54/mainline/hid-logitech-hidpp.c).

Generated driver tests verify both controls, independent changes in auto and
manual modes, refusal of out-of-range values and writes outside desktop mode,
and absence of automatic mode from the compatibility path. Physical steering
response and motor measurements remain open.

The native X11 and Wayland fixtures each completed 37 commands and four verified
filter adjustments. They changed the level behind a held automatic read, toggled
automatic mode, adjusted the level again while it was enabled, and disabled it
while preserving the new level. The compatibility page showed the level with
no automatic-mode control. Both generated sessions removed their test state and
made no physical writes. The combined workspace passed 1,193 tests (71 ignored),
formatting and Clippy.

![Synthetic force feedback filter](../images/wheel-filter/wheel-filter.png)


## Onboard profile selection

The pinned direct-drive driver documents `wheel_profile` as 0 for desktop mode
and 1–5 for onboard slots. The `wheel_mode` value must correspond to the
selected slot. Its setter sends a mode request and updates the driver state,
then queues a refresh of dependent settings. `wheel_profile_names` reads slot
names from the wheel and can return `?` for an unavailable name.
[Driver profile API](https://github.com/mescon/logitech-trueforce-linux-driver/blob/3a1fceb63722a904cd95e203891f14fc07decb54/docs/SYSFS_API.md#wheel_profile) ·
[Pinned driver implementation](https://github.com/mescon/logitech-trueforce-linux-driver/blob/3a1fceb63722a904cd95e203891f14fc07decb54/mainline/hid-logitech-hidpp.c).

Logilux reads slot names separately on demand through the bounded wheel worker.
This avoids waiting on five profile-name queries during ordinary inventory
refreshes. The UI retains numbered slots when names are unavailable. A mode
change requires explicit selection and Apply, a matching observed file and
baseline, and driver readback of both the slot and corresponding mode. It is
rejected when selecting an onboard slot while automatic application-range
control owns that wheel. Returning to desktop mode is permitted so automation
can recover after an external mode change. Desktop
range and tuning drafts clear on confirmed mode changes or uncertain writes; a
definite pre-write rejection preserves them. Values update as the driver
refreshes them. Selecting a slot verifies the driver's state. Physical wheel
behavior and persistence remain to be verified.

Generated sysfs tests cover selecting a slot, returning to desktop mode, read-only
onboard tuning, invalid slots, inconsistent mode, replaced attributes and name
parsing. Native fixture checks exercise the names, dropdown, explicit Apply,
read-only state in onboard mode and restored desktop controls. Both X11 and
Weston Wayland completed 19 commands and two verified adjustments each; the
manual names refresh and initial read completed on both. The six native flows
including tuning and filter regression completed 196 commands and 78 requests
with no errors, physical writes or retained fixture state. The workspace passed
1,195 tests (71 ignored) and Clippy.

![Synthetic onboard profile selector](../images/wheel-profiles/wheel-profile-onboard.png)


## Onboard slot naming

The pinned driver's slot-name setter takes an explicit slot index and name.
The driver supports up to 14 transport bytes and the RS50 firmware accepts a
nine-character uppercase name. The setter persists the name immediately.
[Driver naming API](https://github.com/mescon/logitech-trueforce-linux-driver/blob/3a1fceb63722a904cd95e203891f14fc07decb54/docs/SYSFS_API.md#wheel_profile_names).

The Logilux editor is available when the names attribute can be opened for
writing and the selected name has a known baseline. The service validates the
slot, printable ASCII characters, maximum length, observed file identity and
fresh name. It writes one explicitly selected slot and verifies the returned
name. An identified RS50 uses uppercase normalization; the other supported
model uses the documented transport limit. The mode selector is independent,
so renaming a slot does not require making it active. If the operation is
uncertain, the UI requires a refreshed list before another write. The worker
honors the earlier of the client's deadline and its own bounded operation
window.

Generated tests verify uppercase conversion, a rename of an inactive slot,
unchanged active mode, stale and replaced file rejection, malformed and
oversized input and an expired client deadline. The workspace passed 1,213
tests (71 ignored), formatting and Clippy. The rename, slot selection and live
input fixtures completed on X11 and Wayland, with 122 commands and 110 requests
across six successful runs. Each rename fixture confirmed one explicit name
write without changing the active mode. The temporary state was removed.
Physical wheel verification and onboard tuning values remain open.


## Onboard brake force

The pinned direct-drive driver exposes `wheel_brake_force` as a 0–100% load-cell
threshold. The setter is accepted only in onboard mode. Its show function
returns the last cached value even in desktop mode. The compatibility firmware
for product IDs `046d:c268` and `046d:c272` rejects the setter after the mode
check. Logilux exposes this control on an identified native RS50 only.
[Driver brake force API](https://github.com/mescon/logitech-trueforce-linux-driver/blob/3a1fceb63722a904cd95e203891f14fc07decb54/docs/SYSFS_API.md#wheel_brake_force) ·
[Driver implementation](https://github.com/mescon/logitech-trueforce-linux-driver/blob/3a1fceb63722a904cd95e203891f14fc07decb54/mainline/hid-logitech-hidpp.c).

The native editor identifies the driver-reported onboard slot. The driver
can publish a new cached slot before its asynchronous settings refresh
completes, and the refresh can fail. The guarded plan includes the exact
attribute identity, reported slot and reported value, which is not guaranteed
to reflect the latest stored threshold. A change to that observation invalidates
the draft. Every explicit Apply first sends the synchronous driver slot-selection
command for the shown slot, then sends one absolute setting value. Both operations
are guarded by the observed driver connection; the service checks the reported
slot and value after the write. In desktop mode the last reported threshold is visible
with a prompt to select an onboard slot before editing. The driver has no atomic slot-indexed setting setter and its show functions
use cached values. A simultaneous hardware-menu slot change can redirect a
write without an immediately visible cache change. The UI explains the cached
values and explicit selection, and the receipt reports selection and driver acceptance. Firmware persistence
remains unverified. Refresh before retrying an uncertain operation. Physical pedal-force measurements and persistence remain
open.

Generated sysfs tests cover native and compatibility models, desktop and
inconsistent modes, distinct slots with equal values, a slot change before the
write, invalid ranges, replaced attributes and matching readback. The workspace
passed 1,214 tests (71 ignored), formatting and Clippy. The brake force,
slot selection, force-feedback tuning and filter workflows completed on both
X11 and Wayland. Eight runs processed 248 commands and 98 service requests
without errors, physical writes or retained fixture state. Both brake force
flows confirmed the selected slot, verified a 75% threshold, returned to
desktop mode and confirmed read-only cached state.

![Synthetic brake force editor](../images/wheel-brake-force/wheel-brake-force.png)


## Native onboard range and tuning

The pinned driver's protocol reference records a G Hub onboard settings capture
and per-slot readback for the native RS50. It identifies steering range,
force feedback strength, TRUEFORCE intensity, damping and both force feedback
filter values as stored fields of the selected onboard slot. Steering
sensitivity remains desktop-only. The compatible G PRO path has different
fallback behavior, including a rotation setter that takes effect in desktop
mode only.
[Onboard protocol evidence](https://github.com/mescon/logitech-trueforce-linux-driver/blob/3a1fceb63722a904cd95e203891f14fc07decb54/docs/PROTOCOL_SPECIFICATION.md#onboard-profile-authoring) ·
[Sysfs API](https://github.com/mescon/logitech-trueforce-linux-driver/blob/3a1fceb63722a904cd95e203891f14fc07decb54/docs/SYSFS_API.md#editing-an-onboard-slot).

The native RS50 editor permits independent onboard range, strength, damping
and TRUEFORCE adjustments when the driver reports a consistent slot and both
the setting and the slot selector are writable. Each plan binds the reported
slot, underlying attribute identity and cached value. Apply explicitly selects
the intended slot, then sends one absolute setting value. The driver reports
the cached mode and value, which can lag an external profile change; the
current API has no atomic slot-indexed setting write. The UI describes that
limit and reports selection and driver acceptance. The filter setters carry
both automatic mode and level in a shared payload, with the other field taken
from the driver's cache. The next increment added the [paired editor](#native-onboard-filter-pair).

Range values copied into application-linked profiles and automatic range control
use desktop mode. Returning to desktop mode remains available even when range
ownership is retained after an external slot change. Older drivers without the
slot attribute retain their desktop-mode path. A contradictory slot/mode reading
does not provide a writable desktop control.

Generated sysfs tests cover native and compatibility models, the three independent
force tuning fields plus range, identical baselines in different slots,
contradictory mode, desktop-only sensitivity, withholding independent filter writes,
and refusing application-range planning in onboard mode. Physical verification,
firmware persistence and onboard lighting remain open.
The full workspace passed 1,215 tests (71 ignored), formatting and Clippy.
The onboard tuning, brake force, application-range and desktop tuning
fixtures completed on X11 and Wayland with 326 commands and 115 requests
across eight runs. Both onboard flows selected slot 3, applied range and three
force tuning settings, verified the reported slot values, kept application-range
copying disabled and returned to desktop mode. No physical writes or retained
fixture state.

![Synthetic onboard tuning editor](../images/wheel-onboard-tuning/wheel-onboard-tuning.png)

## Native onboard filter pair

The pinned driver's `wheel_ffb_filter_auto` setter sends the requested automatic
mode and the cached level, with its explicit-level flag clear. Its
`wheel_ffb_filter` setter sends an explicit level and includes the cached
automatic mode. Both fields belong to the selected native RS50 onboard slot.
[Driver source](https://github.com/mescon/logitech-trueforce-linux-driver/blob/3a1fceb63722a904cd95e203891f14fc07decb54/mainline/hid-logitech-hidpp.c).

The paired editor binds the current reported slot, both writable attribute
identities, and both cached values. It sends a single adjustment request with
both intended values. The worker explicitly selects the slot, sets automatic
mode first, checks the cached automatic value and observed connection, and then
sets the explicit level. It confirms both cached values and the reported slot.
The worker has a six-second service budget, bounded by the request deadline.
An incomplete update produces a refresh prompt. The driver has no atomic
slot-indexed pair setter, and its asynchronous cache refresh or a concurrent
hardware-menu slot change can affect what the driver reports. Physical
verification and firmware persistence remain open. Classic independent desktop
filter controls and compatibility firmware restrictions remain in place.

Generated sysfs tests check bounds, wrong slot, changed automatic baseline,
mismatched attribute identity, conflicting HID interfaces, both target values, compatibility exclusion and desktop
mode. A second matching HID interface withholds the paired editor in both identical and conflicting readings; conflicting levels are omitted. The stale paired request is rejected without writes. The stateful sysfs fixture checks explicit slot selection before automatic mode and level writes, and injects a stale automatic cache, a slot change, a failed level write and a final cache mismatch. Each intermediate failure prevents the level write and each partial change returns the refresh warning. The native fixture checks that editing the two values sends no request
until Apply, and that the paired request targets the selected device and slot. The native fixtures on X11 and Wayland completed 122 commands and 45 requests, with no errors, physical writes or retained fixture state.

![Synthetic onboard filter editor](../images/wheel-onboard-tuning/wheel-onboard-tuning.png)

## Steering centre calibration

The pinned driver's write-only `wheel_calibrate_here` action is documented for
RS50 and G PRO. The driver reads the raw physical encoder from HID++ feature
0x812C on the wheel subdevice, then sends that exact value back as the new
centre. Its documentation describes persistent firmware storage and no stored
centre value in the driver. [Driver action](https://github.com/mescon/logitech-trueforce-linux-driver/blob/3a1fceb63722a904cd95e203891f14fc07decb54/docs/SYSFS_API.md#wheel_calibrate_here) ·
[Implementation](https://github.com/mescon/logitech-trueforce-linux-driver/blob/3a1fceb63722a904cd95e203891f14fc07decb54/mainline/hid-logitech-hidpp.c).

Logilux exposes the action for a supported direct-drive interface when the
attribute is writable. The desktop confirmation binds the selected device,
connection epoch and observed attribute identity. The service refuses a stale
or ambiguous target, an expired request, or an active application range owner.
The adjustment worker sends one `1` write to the observed attribute and checks
that the interface still identifies the same wheel afterward. The receipt
reports acceptance of the command. No motor or stored-centre value is inferred
from the receipt. Physical centre and firmware persistence remain unverified.

The input panel also accepts a consistent reported onboard mode and slot for
read-only steering and buttons. A slot change during sampling rejects the
sample. Where the pedal mode in onboard use is unknown, the panel withholds
separately labelled pedal readings.

Generated sysfs and service tests check the correct direct-drive target,
unsupported models, stale attribute identity, a second matching interface,
expired requests and application ownership. The input fixture checks steering,
buttons, slot changes and contradictory mode. The worker regression checks that a connection change during calibration invalidates the response. The desktop workflow checks cancel, leaving the page, the explicit confirmation request and the steering panel. The calibration, wheel-input and onboard-tuning workflows passed on X11 and Wayland. All six fixture runs completed 220 commands and 147 requests with no errors, physical writes or retained fixture state. The workspace passed 1,220 tests (71 ignored), formatting and Clippy; the additional hotplug regression passed separately. No physical wheel was calibrated.

![Synthetic centre calibration confirmation](../images/wheel-calibration/wheel-calibration-confirmation.png)

## Direct-drive combined pedals

The pinned driver's `wheel_combined_pedals` attribute uses a live HID++ GET
and SET for the desktop-mode combined accelerator/brake flag. Its documentation
records RS50 input behaviour with a centred combined `ABS_RX` axis and the
separate brake axis inactive when combined mode is enabled. The setter is
Boolean. The code checks for the corresponding feature at runtime.
[Driver API](https://github.com/mescon/logitech-trueforce-linux-driver/blob/3a1fceb63722a904cd95e203891f14fc07decb54/docs/SYSFS_API.md#wheel_combined_pedals) ·
[Driver implementation](https://github.com/mescon/logitech-trueforce-linux-driver/blob/3a1fceb63722a904cd95e203891f14fc07decb54/mainline/hid-logitech-hidpp.c).

Inventory checks for a readable attribute on one matching direct-drive
interface in desktop mode, without issuing the live GET. Opening the Device
page or refreshing the wheel schedules its bounded read; an edit submits the selected Boolean using
the existing pedal-mode draft workflow. The service re-reads the baseline,
checks device and attribute identity, rejects an unsupported accelerator/clutch
mode, writes the requested value, and verifies a fresh live read afterward.
An uncertain update requires refreshing the pedal mode.

The input service remembers the successful mode for up to three seconds,
validates its observed attribute identity and retires it when the profile
changes, an operation fails or the sample detects a mismatch. The desktop
refreshes every two seconds while the input panel is visible, including after
a transient failed read. A retry sends a read-only request. The unverified
state continues to suppress the individual pedal meters. This avoids
issuing a live HID++ GET on each steering sample. The recorded mode can lag
an outside application changing the device until the next refresh. When the
mode is combined or unknown, only steering and wheel buttons are shown. Older
direct-drive drivers without this read API cannot establish independent pedal
axes. Physical driver and pedal acceptance remain open.

Generated sysfs and service tests check native and compatible recognition,
invalid mode values, desktop-only access, stale expected mode and attribute,
expired requests, conflicting interfaces, unsupported clutch combination and
readback. A deterministic write fixture also checks a driver returning the old mode after an accepted write, a short write, and a mode switch before final readback; each produces the refresh warning. Input tests exercise mode expiry, slot changes and attribute replacement.
The native fixture verifies the initial read, edit without writes, explicit
Apply, a combined pedal sample and an outside mode change refreshed while the
panel is visible, including recovery from a single transient mode read failure. Both native backends passed the direct-drive, existing pedal mode and wheel input workflows. Six runs completed 162 commands and 171 requests with no errors, physical writes or retained fixture state. The workspace passed 1,226 tests (71 ignored), formatting and Clippy. After the retry correction, both direct-drive fixtures additionally passed 52 commands and 81 requests, including the failed read and automatic recovery. The full workspace and Clippy passed again.

![Synthetic direct-drive pedal draft](../images/wheel-combined-pedals/wheel-combined-pedals-draft.png)
![Synthetic combined mode input panel](../images/wheel-combined-pedals/wheel-combined-pedals-live.png)

## Wheel lighting brightness and effects

The pinned driver's `wheel_led_brightness` attribute is the global 0–100
brightness control for feature 0x8040. The setter is independent of steering
sensitivity and handles feature availability at runtime. The driver's native
RS50 onboard profile authoring evidence includes LED brightness and effect
values. The app binds native onboard adjustments to the reported slot and
explicitly selects it before writing. The driver reports a cached brightness
with updates from its brightness-change event. Global and per-custom-slot
brightness are distinct attributes. [Driver API](https://github.com/mescon/logitech-trueforce-linux-driver/blob/3a1fceb63722a904cd95e203891f14fc07decb54/docs/SYSFS_API.md#wheel_led_brightness) ·
[Driver source](https://github.com/mescon/logitech-trueforce-linux-driver/blob/3a1fceb63722a904cd95e203891f14fc07decb54/mainline/hid-logitech-hidpp.c).

The RGB effect editor is restricted to the native RS50 and identified RS50
G PRO compatibility enumeration. The pinned driver's identity notes describe
RS50 using the G PRO product IDs and retaining its RS50 product string. The
app recognizes that exact documented string with USB IDs 046d:c268 and
046d:c272. A real G PRO uses a different, level-based rev-light protocol.
The effect selection labels follow the decoded G Hub quick-effect command in
protocol section 9.3.2: 1 inside-out, 2 outside-in, 3 right-to-left and 4
left-to-right. The separate per-zone RGB direction encoding uses different
values. [Effect protocol evidence](https://github.com/mescon/logitech-trueforce-linux-driver/blob/3a1fceb63722a904cd95e203891f14fc07decb54/docs/PROTOCOL_SPECIFICATION.md).

Desktop mode can select the four animations or one of the five stored custom
RGB slots. The driver treats effect 5 as the selected custom slot, so the app
resolves that alias using the reported `wheel_led_slot`. A contradictory
reported effect and slot withhold the effect editor until consistent. Custom 2–5 select the corresponding raw `wheel_led_effect` values 6–9, which
update the driver slot index and repaint without uploading RGB. Custom 1 uses
`wheel_led_slot` because writing raw effect 5 aliases the active custom slot.
The latter action reapplies the driver’s stored RGB configuration. The driver
can continue with a cached configuration after its lazy query fails, so the
app exposes the action’s cache limitation in the editor and cannot independently
verify preserved RGB values. The service uses
one guarded driver command and waits for bounded matching readback of effect
and selected slot; it reports uncertainty if the driver does not confirm the
requested selection. No additional write is issued to obtain confirmation.
Native RS50 onboard mode allows built-in animations and brightness. Selecting
custom RGB slots invokes a driver color-upload sequence documented for desktop
LIGHTSYNC, so that action remains desktop-only. Independent per-slot
brightness remains open. See [custom RGB slot configuration](#custom-rgb-slot-configuration) for the name and pattern editor.

Generated driver tests check model scoping, bounds, C268/C272 compatibility,
independent brightness and effect, stale slot/attribute guards, the effect-5
alias, exact custom slot selection and unconfirmed readback. The service test
confirms both brightness and animation through the normal adjustment request.
The native fixture exercises desktop brightness and both Custom 1 and Custom 5,
onboard brightness and animation, return to desktop and the real G PRO
control surface. Together with combined-pedal and onboard-tuning regression
fixtures, six X11 and Wayland workflows completed 290 commands and 172
requests without errors, physical writes or retained fixture state. The full
workspace passed 1,229 tests (71 ignored), formatting and Clippy.
Driver acceptance and cache readback remain distinct from physical LED response
and persistent firmware verification. No physical wheel was modified.

![Synthetic desktop effect selection](../images/wheel-lighting/wheel-lighting-desktop.png)
![Synthetic onboard effect selection](../images/wheel-lighting/wheel-lighting-onboard.png)

## Custom RGB slot configuration

The [pinned driver source](https://github.com/mescon/logitech-trueforce-linux-driver/blob/3a1fceb63722a904cd95e203891f14fc07decb54/mainline/hid-logitech-hidpp.c)
exposes the active desktop custom slot with `wheel_led_slot_name`,
`wheel_led_direction` and `wheel_led_colors`. Name uses the 0x0C SET_NAME
command with the driver's selected slot and up to eight printable ASCII bytes.
The direction enum is 0 left-to-right, 1 right-to-left, 2 inside-out and
3 outside-in. It differs from the built-in effect numbers. Colors are ten
ordered RGB triplets. Both direction and color writes upload the whole
slot configuration with the driver's cached sibling field.

Logilux accepts only a consistent selected custom effect and slot in desktop
mode on the identified RGB-equipped RS50. It reads all ten colors and the
direction as a pair, validates exact attribute identities and checks the
selected slot before applying. Rename writes the explicit printable name.
Pattern Apply writes a changed direction, checks the intermediate cache when that write occurs and
then writes all ten explicit colors. A stale selection or intermediate mismatch
stops further writes, and a partial or unconfirmed update requires a refresh.
A color-only edit leaves the direction setter untouched and verifies the unchanged direction with the ten explicit colors. This avoids an unnecessary upload from the driver’s cached colors. The name and pattern actions reuse the observed active slot, avoiding an
additional slot-selection command that can upload cached RGB before the edit.
The driver does not expose a cache validity bit or atomic slot-targeted sysfs
transaction, so an external concurrent change may still race a setter.
A complete driver cache match does not establish physical LED response or
persistent firmware readback. The apparent per-slot brightness setter sends
the global brightness command and updates a driver cache; independent
per-slot brightness persistence is unverified.

The synthetic tests cover bounded names and exact RGB parsing, successful
paired writes and rename, rejection of stale plans and replaced attributes,
slot change between writes, second-write errors and unconfirmed readback, plus the normal service request.
Both native display backends exercise RGB edits, independent rename and
pattern Apply, a slot switch, return to onboard mode and a non-RGB G PRO.
The full workspace passed 1,232 tests (71 ignored), formatting and Clippy.
Together with the existing lighting regression, four native runs completed
192 commands and 76 requests without errors, physical writes or retained
fixture state.

![Synthetic desktop RGB slot editor](../images/wheel-rgb-slot/wheel-rgb-slot.png)

## Desktop pedal response curves

The [pinned TrueForce driver implementation](https://github.com/mescon/logitech-trueforce-linux-driver/blob/3a1fceb63722a904cd95e203891f14fc07decb54/mainline/hid-logitech-hidpp.c)
exposes the throttle, brake and clutch response curves on base feature 0x80A4,
axes 1–3. The driver gates each pedal operation on successful pedal-unit
discovery; a base feature alone does not establish pedal presence. The source
also describes the hardware experiment that found uploading to the pedal MCU
accepted curve data without changing the reported physical axis. The supported
`wheel_<pedal>_sensitivity` and `wheel_<pedal>_deadzone` generators instead
write the base axis. A non-neutral setting uploads 64 points, while sensitivity
50 and zero deadzones revert to the built-in curve. Deadzone values are lower
and upper percentages with a combined maximum of 99. Editing requires
reported capacity for at least 64 points.

Each generator writes the same single device curve. The driver's cached
sensitivity and deadzone values are independent historical settings, so Logilux
exposes them as alternative actions, displays the live loaded/max point count
and never infers which generator is active from an old slider cache. Apply
checks the observed desktop driver, axis attribute identities, live count and
cached baseline. It sends one explicit generator command even when the new
value equals the driver cache, because another generator may have replaced
the active curve. Confirmation checks the updated cached setting, unchanged
sibling cache and expected live count. Driver rejection or unconfirmed
readback requires a refresh. The service uses the same bounded wheel worker
as other wheel operations; initial inventory opens attribute identities without
issuing live curve requests. The Device page reads available axes automatically. A six-second read window
accounts for the driver’s five-second HID++ reply timeout. If the shared wheel
worker is still occupied, a dedicated busy reply defers the next automatic axis
read using 250 ms, 500 ms, one-second and then two-second backoff. An actual
read failure remains visible and Apply remains explicit. A topology-invalidated
write produces an uncertainty notice rather than accepting stale data. The service delivers read-only curve replies asynchronously, allowing unrelated dispatch while the wheel worker has one read in flight. The desktop tracks automatic curve reads independently from foreground actions, and the per-axis widget scope preserves keyboard focus when rows appear. The worker distinguishes a topology change before a write from a discarded reply after dispatch. Driver discovery may require reconnecting the wheel base with pedals attached. A topology-invalidated read uses bounded backoff while inventory recovers, and general refresh waits for the current automatic axis read. Once a result arrives the service releases the shared worker before replying. A caller timeout retains the read until the driver returns. Shutdown stops script-owned input first, skips waiting when there is no range to restore, and waits only within the two-second restoration budget for a busy wheel. Independent device controls are restored before waiting for a shared wheel read; an unsuccessful restoration is logged. A timed-out pedal write explicitly reports that the curve may already have changed and directs the user to Refresh wheel.

The driver does not expose curve samples for readback, so the count and cached
slider match establish the command's reported result. The pedal curves are
stored on the base, and the exposed interface does not identify a particular
attached pedal set independently. Physical travel and firmware persistence
remain open. The unit test exercises built-in reset, replacing the same curve
with each generator, reapplying a previously cached slider value, invalid
deadzone bounds, replaced attributes and stale desktop mode. The service test
verifies per-axis requests and the desktop worker fences a hotplug mutation.

The full workspace passed 1,238 tests (71 ignored), formatting and Clippy.
The initial four native pedal-curve and combined-pedal regression workflows
completed 118 commands and 103 requests. Two reviewed X11 and Wayland pedal
curve fixtures then completed 80 commands and 33 requests, exercising a busy
axis read, repeated selection of the same generator, individual read-only
values and a held Apply without an old confirmation. All completed without
errors, physical writes or retained fixture state. After deferring read-only socket replies and separating the foreground request queue, 1,239 workspace tests passed with 71 ignored. Two further X11 and Wayland fixtures completed 80 commands and 33 requests without errors or retained state. The existing synthetic screenshot matched byte for byte. Final Clippy passed with the pedal-specific accessible Apply names. The further review validated releasing completed read ownership before replying, a bounded wait before restoring an application-controlled range, and topology-invalidated replies retrying without caching a driver error. The exact workspace passed 1,241 tests (71 ignored), formatting and Clippy. Four native pedal and RGB workflows completed 178 commands and 68 requests across X11 and Wayland, with no errors, physical writes or retained state.

![Synthetic pedal response editor](../images/wheel-pedal-curve/wheel-pedal-curve.png)

## Racing accessory mode and actuation

The [pinned TrueForce driver source](https://github.com/mescon/logitech-trueforce-linux-driver/blob/3a1fceb63722a904cd95e203891f14fc07decb54/mainline/hid-logitech-hidpp.c)
reports cached accessory names through `wheel_accessory` and schedules a
rate-limited presence rescan when that attribute is read. The live
`wheel_accessory_mode` read queries feature 0x1B30 fn2 on the RS Shifter &
Handbrake. The returned mode values map to sequential shifter (0), analog
handbrake (1) and digital handbrake (2). The names may also contain an RS
H-Shifter or Racing Adapter; these have no documented mode controls in
this interface. Logilux never infers an editable mode from a listed name.

Sequential and digital actuation are 1–100 through the driver’s 0x80B1 banded
axis feature. Its sequential setter writes both bands and the show handler
reads only the negative band's magnitude. The digital setter uses the full
signed 32-bit actuation position. The driver documents the vendor's 16-bit
wrap above roughly 69% and deliberately retains the full monotonic mapping
through 100%. Analog handbrake sensitivity uses the base response curve
feature 0x80A4, with 64 uploaded points and a revert at 50. Its slider read
is cached while the loaded/max point count is read from the wheel.

The service reads the current switch mode around its setting read, validates
exact driver attribute identity, rechecks desktop mode and live switch mode
before an explicit Apply and verifies the returned setting and analog point
count. An attempted shifter adjustment is sent even when the displayed band
already matches, because it may need to update the other direction. A mode
change or unconfirmed write requires refresh. The driver can reject or
partially execute a multi-command adjustment, and its interface does not
expose independently addressable accessory connection identities or both
sequential bands to the frontend. The app reports driver confirmation and
records physical travel, independent band verification and persistent curve
content as open. Reads are issued from Device, not inventory or axis polling;
visible idle controls refresh every two seconds to follow the physical switch.
Periodic reads pause for a changed draft and Apply still rereads mode. The
worker allows a 16-second read window for up to three live mode/setting queries
and a bounded 24-second change window, retaining the operation owner if a
driver call outlasts the caller’s deadline. The service delivers read-only accessory replies asynchronously through the same wheel worker used by pedal response, while the desktop permits one foreground action before the next automatic read. Busy and topology-invalidated reads retry after one second. A timed-out accessory write explains that the setting may have changed and names Refresh wheel. A driver mode or value change during an edit retires that stale draft and displays a review notice.

The synthetic tests cover all three mode-specific actions, repeated actuation,
analog curve reset, mode changes, replaced attributes, invalid bounds, partial
or unconfirmed feedback and read-only onboard access. The service verifies
normal mode-specific requests and the desktop worker fences hotplug changes.

The full workspace passed 1,242 tests (71 ignored), formatting and Clippy.
Four final accessory and pedal curve workflows completed 164 commands and
79 requests on X11 and Wayland without errors, physical writes or retained
fixture state. The accessory fixtures verify automatic mode updates, a quiet
changed draft, all three adjustment modes, an analog reset and stopping
accessory polls on leaving the device. After review, the value editor is disabled during pending Apply. Updated X11 and Wayland fixtures attempt to enter a second value during a held 55% write and confirm the draft stays at 55%. They completed 98 commands and 48 requests without errors, physical writes or retained fixture state. The integrated workspace passed 1,243 tests (71 ignored), formatting and Clippy. The deferred-read version passed 1,245 tests (71 ignored), formatting and Clippy. Two further desktop fixtures completed 118 commands and 54 requests. The held automatic read accepted one queued range Apply before the busy accessory reply was retried. They also confirmed mode changes and all three write modes, without errors, physical writes or retained fixture state.

![Synthetic sequential shifter settings](../images/wheel-accessory/wheel-accessory-shifter.png)
![Synthetic analog handbrake settings](../images/wheel-accessory/wheel-accessory-handbrake.png)

## Direct-drive wheel firmware versions

The [driver’s identity ABI](https://github.com/mescon/logitech-trueforce-linux-driver/blob/3a1fceb63722a904cd95e203891f14fc07decb54/docs/SYSFS_API.md#wheel_firmware) exposes installed main and motor firmware versions on the read-only `wheel_firmware` attribute. The [pinned implementation](https://github.com/mescon/logitech-trueforce-linux-driver/blob/3a1fceb63722a904cd95e203891f14fc07decb54/mainline/hid-logitech-hidpp.c#L14150-L14193) reads DeviceInfo at driver initialization and uses a question mark for a missing component. The service uses this path on an identified, currently bound direct-drive driver, checks the selected wheel and exact attribute identity before and after the read, and rejects multiple candidates and malformed reports. The ordinary HID++ firmware request remains available when the attribute is absent. The desktop and the existing `logilux firmware DEVICE_ID` command share the read-only result. The inventory discovers the readable attribute without querying firmware and checks all currently bound direct-drive interfaces, including those without a steering-range control. Ambiguous or replaced attributes retire the cached firmware report; an unchanged attribute preserves it. A partial result leaves the other component visible. Refresh after reconnecting the wheel to update the driver's cache. Physical RS50 or G PRO firmware readback and firmware installation remain open.

The parser tests preserve firmware version text (removing the separator space produced by the driver for an unnamed component), individual unavailable components and reject oversized or malformed data. It validates the fixed hexadecimal version suffix and the optional three-byte component name against the [pinned formatter](https://github.com/mescon/logitech-trueforce-linux-driver/blob/3a1fceb63722a904cd95e203891f14fc07decb54/mainline/hid-logitech-hidpp.c#L9118-L9131). The service test reads two different synthetic physical wheel connections without raw HID access, then verifies ambiguity when a second interface reports an identity. The full workspace passed 1,245 tests (71 ignored), formatting and Clippy. Two native fixtures completed 28 commands and 12 requests without errors, physical writes or retained fixture state. After integrating the current release and wheel-read fixes, 1,247 workspace tests passed with 71 ignored and Clippy passed. Four further native X11 and Wayland flows completed 86 commands and 44 requests, including the existing headset/camera firmware scenarios. The desktop identifies the driver’s startup cache, and the parser rejects a truncated report without a final newline.

![Synthetic wheel firmware versions](../images/wheel-firmware/wheel-firmware.png)
