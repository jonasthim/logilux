# Logilux

An open-source Logitech device manager for Linux, written in Rust.

[Product website](https://logilux.thim.dev/)

Logilux is an independent project. G HUB is its compatibility target; this is not an official Logitech application. **Full device and feature compatibility is still in development.** The [support matrix](docs/parity.md) distinguishes working features, physical verification and unfinished work.

![Logilux Headphones](docs/images/stereo-presentation/stereo-presentation.png)

Headphones in development 0.14.0, using synthetic fixture data. See Downloads below.

## Available now

- Native Rust desktop interface based on the supplied design handoff, with device overviews, persistent Tile/List views, a searchable catalogue and Ctrl K navigation. Catalogue results use the available window height, show the matching model count in body-sized text and scroll independently of model details. Tab and Shift+Tab bring the focused model into view, and Enter opens its details.
- Search Catalogue by USB ID, displayed type such as **Racing wheel**, or a recorded product name such as **Logitech BRIO 4K Stream Edition**.
- When a USB ID belongs to several catalogue models, the **Device** page shows **Model unconfirmed** until Logilux can identify the model. The PRO Racing Wheel and RS50 base can be distinguished using their documented USB product names, including the Xbox RS50 in PC mode. **Open catalogue** on the device overview searches for the shared USB ID.
- Gear also discovers catalogue microphones, headsets, earbuds and speakers through the Linux ALSA sound card when their USB connection has no HID interface. Open **Microphone**, **Headphones** or **Speakers** to use the device’s software audio controls with a compatible PipeWire input or output. The Overview offers shortcuts to the relevant controls.
- Local profiles, duplication, offline draft backups, saving edited copies, JSON import/export, a persistent profile override and editors for every saved assignment type. Unsaved profile edits offer Save and switch, Discard and switch, or Keep editing.
- **Gear → device → Assignments** automatically reads the buttons reported by a compatible HID++ mouse or keyboard. Expand **Reported physical controls**, then choose **Read current mapping**. If the device offers native targets for that button, select an action and choose **Apply button mapping**. Choose **Use default action** and apply to restore the factory mapping for that button. Native mappings are temporary device settings. The mapping is read-only while the button sends diverted movement or wheel reports to software. [Button mapping and current limits](docs/research/2026-12-11-assignment-controls.md)
- To keep a native button mapping in a profile, choose an available action and select **Save mapping to draft**, then **Save profile**. The Profiles summary includes the mapping and its device. Choose **Apply saved button mappings** in the **Profile button mappings** card to send that saved revision to the connected device. Removing a stored mapping only edits the profile. To restore the device control, apply **Use default action**.
- To switch native mappings automatically, open **Profiles**, turn on **Apply saved button mappings when active**, and save. Logilux restores the previous mapping when the profile releases that button on the same connection. It keeps changes made by another app. Automatic native mappings and automatic macros need separate buttons in the same profile.
  Switch profiles or turn off automatic mappings before applying a manual change to the same button.
- Under **Gear → device → Assignments**, use **Capture input**, **Capture output** or **Capture chord** to enter a supported physical key without looking up its Linux code. Press Escape to cancel. Choose **Save binding to draft**, then save the profile.
- Shared HID++2 controls across devices advertising the implemented features: live battery, legacy/extended DPI, polling rates up to 8kHz, receiver slot identities and RAM-only zone lighting. [Protocol coverage and verification limits](docs/research/device-families.md).
- Sensitivity follows the mouse’s advertised DPI steps after a device read. On a two-axis mouse, stages use values shared by both axes. Extended DPI reads include all verified range pages and a DPI change preserves the current lift-off distance. An unavailable saved stage stays in the profile and offers the closest supported replacement.
- If a paired mouse or keyboard is replaced during **Apply**, Logilux stops writing and reports the settings it already confirmed. Refresh the device before applying to the replacement.
- Litra Glow, Beam and Beam LX expose their white-light settings when the device advertises HID++ illumination. Power, brightness in lumens and color temperature in kelvin use the observed hardware ranges and current brightness limit. Save and Apply to the device with verified readback. [Litra verification and remaining coverage](docs/research/2026-12-20-litra-light.md).
- In Lighting, **Shared settings** control all zones without an override. Choose a reported zone and **Customize zone** to set its effect, colour, brightness and period independently. **Use shared settings** removes that override. The effect menu follows the capabilities of the selected zone or zones, including both supported Cycle variants and Wave where advertised. Wave includes saturation and four explicit directions or the device cycle. Cycle includes saturation when every selected zone advertises the saturation-capable variant. A saved reduced saturation needs compatible zones or a return to 100% before a hardware write. Save the profile, then choose **Apply to device**. Apply checks all zone identities and selected effects before writing RGB settings; a changed layout leaves the saved overrides available for review. [Zone lighting verification](docs/research/2026-12-20-lighting-zones.md).
- A failed HID++ software control change tries to restore the previous onboard mode and lighting ownership on the same connection. If Logilux asks for a reconnect, reconnect the USB receiver for paired gear or reconnect the directly connected device. If automatic reads pause, the device page keeps the last successful read. Use **Read live settings** to read the device manually. After switching Linux accounts, reconnect the receiver or directly connected device before changing software lighting control.
- PRO X 2 LIGHTSPEED battery readings, sidetone, sleep timer and five-band active onboard EQ. The development build rechecks the receiver connection for each operation and clears the old battery reading on reconnect. The 0.14.1 build passed an 80 Hz gain change and exact restoration on one headset. Acoustic acceptance remains open. [Receiver connection checks](docs/research/2026-12-13-pro-x2-connection-verification.md) Logilux reports active charging only while the receiver reports an active charge. When the battery reply is unreadable, Gear and Headphones keep other headset settings that the receiver can still verify. [Battery verification](docs/research/2026-12-16-pro-x2-battery-state.md) · [Partial headset reads](docs/research/2026-12-16-pro-x2-partial-read.md).
- G522 LIGHTSPEED battery, charging status, battery saver, microphone LED, headset mute state, audio prompts, single-microphone sidetone, auto-sleep and ten-band onboard parametric EQ, over wireless receiver (USB `046d:0b18`) or wired USB (USB `046d:0b19`). Logilux selects the addressed Centurion control interface and discovers the feature indexes. Wired mode uses direct feature requests after learning the device address. Controls are enabled when the device reports the expected feature and settings. Apply skips absent G522 sidetone or sleep features after fresh discovery; failed device writes remain visible. The Headphones inspector can include the reported battery-saver setting in a profile. Save and Apply hardware to update it and read the actual device state. The Microphone LED menu in the Headphones inspector can follow the device or save an explicit enabled or disabled indicator setting. The Microphone page displays the last verified physical headset mute state, independently of the USB capture mixer, and includes Refresh headset. Audio prompts can follow the device or save a prompt frequency and any sound type reported by the headset. **Refresh headset** and `logilux probe DEVICE_ID` use the automatic getter. After a successful control read, edit the saved profile and use **Apply hardware**. Sidetone uses the device's gain steps. Auto-sleep accepts 0–90 minutes, with 0 keeping the headset on. The write preserves the two existing lighting inactivity timers and verifies all three values. A confirmed disconnect clears the previous live reading and keeps polling every 30 seconds while the receiver stays attached. In **Headphones → Onboard EQ**, a successful read of the active custom slot enables frequency, gain and Q editing. Drag the graph or edit the numeric fields, include the EQ in the saved profile and apply it to the device. The app reads the available factory and custom slots, including advertised host contexts. Choose a slot, save and apply it to the device to read its curve. Factory preset bands are read-only; active custom bands can be edited. The slot list displays device-reported preset names when available, with numbered factory/custom labels retained for identification. Names refresh automatically and with Refresh headset. In **Lighting**, the device reports its current settings and advertised effects. Enable **Include when applying**, choose Off, Static, Breathing, Cycle, Wave or Signature where supported, and save and apply. The selected effect exposes color, brightness, period, saturation and the device's supported wave directions as applicable. Signature includes two colors and brightness. A Wave setting without a saved direction defaults to the first direction advertised by the headset. Logilux rereads all parameters for the selected effect. The development build also reads the independent Startup, Shutdown and Passive effects. Include each effect to save its enabled state, colors and brightness when the headset reports the necessary capabilities, then apply to verify the settings. When the headset advertises Custom, the effect selector can activate the current stored pattern and displays its reported name when available. Creating or uploading a new custom pattern remains open. Physical G522 acceptance in both modes remains open. [Protocol evidence](docs/research/2026-12-21-g522-centurion.md).
- Installed firmware versions under **Gear → device → Device**, for StreamCam, MX Brio, both PRO X 2 LIGHTSPEED and G522 LIGHTSPEED receiver and headset, HID++ devices that report firmware entities, and compatible direct-drive RS50 and G PRO wheel drivers. The wheel page shows the base and motor versions separately from the driver’s startup cache. Firmware discovery checks all currently bound interfaces, including interfaces without a steering-range control, and clears cached versions if the attribute identity changes or becomes ambiguous. A missing component shows its own availability message. Use **Refresh versions** after reconnecting a component. If Logilux is reading device settings automatically, it queues the refresh. The receiver can report its bootloader version and hardware revision code while the headset is off. Some PRO X 2 components report only the bootloader firmware version. G522 wired USB shows only the headset component; wireless USB shows the receiver and headset separately. Physical G522 version acceptance remains open.
- On supported legacy LIGHTSPEED receivers, **Gear → receiver → Device** shows stored slots and wireless product IDs. The development build reads them when you open the page and after reconnecting. Use **Refresh pairings** to reread. Starting in 0.33.0, Logilux offers **Pair a device** for a verified empty receiver and **Unpair** for slots with a verified device identity. Where compatible model descriptors are available, choose the exact model and follow its activation instruction. Logilux verifies the saved wireless PID and device type against your selection. If a different device is saved, refresh the inventory to inspect it. The terminal `pairing-start RECEIVER_ID MODEL_ID --confirm` command uses the same service and model-specific verification. [Supported receivers](docs/research/2026-12-12-lightspeed-pairing-reference.md#legacy-receiver-inventory)
- On compatible modern LIGHTSPEED receivers, the development build selects the live HID++ pairing protocol, including for receiver USB IDs also associated with register-based pairing. The Device page shows observed pairings and offers **Unpair** after reading the selected slot identity. An announced device outside the legacy 1–6 address range appears in Gear after its own verified HID++ read; sleeping devices remain visible in the receiver's pairing inventory when their stored identity is reported. During a receiver read, ordinary disconnection notices retain the observed slot and explicit removal supersedes earlier observations. **Confirm unpair** sends one guarded request and displays its acknowledgement and follow-up observations. A missing acknowledgement retires that command ID on the receiver connection, including across service restarts. Refresh before explicitly retrying; reconnect if the available IDs are exhausted. [Modern receiver evidence](docs/research/2026-12-21-modern-lightspeed-receiver-info.md#selected-slot-removal). The development Device page also offers target-specific **Pair a device** or **Pair a second device** on eligible receivers. It shows the required activation action and checks that the selected model was observed after pairing. Modern pairing has synthetic acceptance and still needs physical receiver testing.
- Verified onboard profile backup under **Gear → device → Device** for HID++ devices that expose readable user profile memory. Choose **Read onboard profiles**, then **Copy backup JSON**. The backup contains the verified directory and referenced profile sectors. It also records the selected onboard slot when the device reports a matching user profile. When the device advertises a supported G-SHIFT layout, expand **G-SHIFT bindings** or **Onboard profile settings** to inspect its saved triggers and alternate actions. Common actions have names, and the original records are in the backup. [Onboard backup scope](docs/research/2026-12-11-onboard-profile-backup.md)
- In onboard control mode, **Read onboard profiles** also offers **Select onboard profile** for another firmware-reported selectable user slot. Changing the slot verifies the current mode, directory and saved profile, sends one selection request, and rereads the selected address. It refreshes the device controls afterward. Use **Return control to device** before reading if your mouse is in software control mode. If a selection cannot be confirmed, read onboard profiles again before choosing another slot. Physical slot switching remains unverified.
- Use **G-SHIFT bindings → Edit G-SHIFT**, or **Onboard profile settings → Edit onboard settings** on a profile with recognized stored settings, to open a draft. Use **Trigger buttons** to assign a trigger or replace an existing trigger with a regular action. Use **Alternate actions** to set what the buttons do while the trigger is held. **Copy edited backup** exports both changes as JSON. **Copy backup JSON** exports the original device read. Copy it before confirming a write if you want to keep the original; successful writes clear the backup and require **Read onboard profiles** again. The draft survives other devices connecting or disconnecting. Rereading or reconnecting the mouse clears it. The loaded backup remains editable during a background device read. For the verified wired format-7 PRO X Superlight 2 and format-2 G502 Core (`046d:c07d`), G502 Spectrum (`046d:c332`), G502 HERO (`046d:c08b`) and format-3 G502 LIGHTSPEED on USB (`046d:c08d`), plus the format-4 G203/G102 LIGHTSYNC (`046d:c092`) and original PRO X SUPERLIGHT on USB (`046d:c094`), the development editor offers a guarded write to a disabled, enabled or currently selected onboard profile. Enabled slots require a verified read in onboard mode. A write to the current profile also refreshes the device’s reported controls, including when its outcome cannot be confirmed. The connection-bound backup and read-only recovery controls remain available if that refresh fails or omits onboard mode. Choose **Apply G-SHIFT draft** or **Apply onboard draft** and confirm the named mouse and slot before writing. It verifies the complete sector and original directory afterward, and requires a reconnect after an unconfirmed write. This path has emulated hardware acceptance; a physical mouse write is still unverified.
- For verified wired models with multiple available slots, **Enabled onboard profiles** lets you enable an inactive slot or disable another enabled slot after confirmation. The directory, target sector and selected profile are verified before and after the operation. The selected slot and unknown flags cannot be changed through this control. Enable an edited spare slot, then select it after the refreshed read. Physical acceptance remains pending. [Directory evidence](docs/research/2026-12-21-onboard-profile-enable.md) · [G502 format-2 evidence](docs/research/2026-12-21-onboard-g502-format2.md)
- For a verified format-7 PRO X Superlight 2 onboard profile, **Edit onboard settings → Stored sensitivity** exposes the five stored DPI stages, X/Y values, lift-off distance, default and shift stages, independent wireless and wired polling rates, and the stored bunny-hopping timeout, including profiles where it has never been configured. DPI changes snap to 50-DPI steps, and temporarily disabling a stage retains its previous draft values. The same draft can rename a recognized stored profile to a name of up to 23 basic Unicode characters, including local name export over a wireless PRO X Superlight 2 connection. If the button table is unavailable, recognized settings can still be edited and exported. Renaming and both G-SHIFT layers are also available on the verified wired format-2 G502 Core, Spectrum and HERO and the format-3 G502 LIGHTSPEED on USB (up to eleven buttons), and the format-4 G203/G102 LIGHTSYNC (six buttons) and original PRO X SUPERLIGHT on USB (five buttons). Their **Stored sensitivity** editor uses the mouse’s advertised scalar DPI values and wired report rates when the live limits and stored profile validate. Enabled stages must be consecutive, and both selected stages must be enabled. **Copy edited backup** exports the combined draft. Applying a draft to an eligible wired slot writes its sensitivity, bunny-hopping, name and G-SHIFT changes together, checks the complete sector and original directory, and requires a fresh read before another write. The physical-device write remains unverified. [Stored sensitivity evidence](docs/research/2026-12-21-onboard-sensitivity.md) · [Bunny-hopping evidence](docs/research/2026-12-21-onboard-bunny-hopping.md) · [Stored name evidence](docs/research/2026-12-21-onboard-profile-name.md) · [Scalar sensitivity evidence](docs/research/2026-12-21-onboard-g502-scalar-sensitivity.md) · [Active write evidence](docs/research/2026-12-21-onboard-active-write-reference.md) · [LIGHTSYNC onboard evidence](docs/research/2026-12-21-onboard-g203-lightsync.md) · [Original SUPERLIGHT onboard evidence](docs/research/2026-12-21-onboard-pro-x-superlight.md)
- Live microphone processing with all 12 recovered PRO X 2 Blue VO!CE preset configurations: high-pass, three-band parametric EQ, stationary noise reduction, gate, compressor, de-esser, de-popper and limiter, including advanced controls.
- USB microphone gain and capture mute from the Linux mixer, including the PRO X 2 receiver and supported standalone USB microphones, earbuds and headsets.
- Character voices in the same microphone workflow: Giant, Chipmunk, Robot and Radio, with explicit Off, persisted settings and restart control.
- Headphones playback EQ with automatic output selection, draggable bands, saved revisions and an optional 5.1 or 7.1 binaural path. Stereo playback EQ keeps the bands the running sample rate can represent. Higher bands keep their saved values and take effect when the rate supports them. In the development build, playback EQ shows the reason for a route failure while it stops and releases the route.
- Webcam image controls using the actual V4L2 ranges and modes, with explicit live preview Start/Stop/Retry in0.10.0.
- Racing wheel controls under **Gear → wheel → Device**. When the bound Linux driver grants write access, choose **Apply range** or **Apply pedal mode** to update that setting and verify the result. The wheel Apply buttons accept one click during an automatic device read and send the change when the read finishes. Each Apply keeps the other setting's draft while its driver reading stays the same. G PRO and RS50 compatibility range editing is available in desktop mode. Native RS50 supports range editing in desktop mode and in a selected onboard slot. G29 and PlayStation G923 offer the pedal modes supported by their bound drivers. Use **Refresh wheel** to reread both settings. [Supported wheel drivers](docs/research/2026-12-11-wheel-driver-coverage.md) · [Pedal mode changes](docs/research/2026-12-11-wheel-pedal-modes.md)
- Expand **Wheel inputs** on the Device page to watch steering travel and separate pedal levels. Hold a wheel button or D-pad direction to check it in the same panel. The Linux driver must expose the wheel as a readable game controller. Logilux listens while the panel samples input, so it can check the wheel with the game closed. On a wheel with combined pedals enabled, select separate axes when testing each pedal. [Wheel input checks](docs/research/2026-12-15-live-wheel-inputs.md)
- On supported direct-drive RS50 and G PRO wheel drivers, **Pedal mode** reads the live desktop-mode accelerator/brake merging setting when the Device page opens. Choose separate or combined axes, then **Apply pedal mode** to verify the driver result. **Refresh wheel** and **Refresh pedal mode** reread the hardware setting. While **Wheel inputs** is open, it refreshes the mode periodically, retries transient read failures and withholds individual pedal meters when the mode is combined or unknown. [Direct-drive pedals](docs/research/2026-12-20-wheel-tuning.md#direct-drive-combined-pedals)
- When the wheel driver exposes centering, change **Centering spring** on the Device page and choose **Apply spring strength**. The driver confirmation names the wheel that changed. A setting of 0% disables the spring. Games can adjust it through the Linux force feedback interface. [Centering spring support](docs/research/2026-12-15-wheel-centering-spring.md)
- Compatible wheel drivers can also expose **Force feedback strength**, **Damping**, **TRUEFORCE intensity** and **Steering sensitivity** on the Device page. Steering sensitivity is available on the supported native RS50 path. Each value has its own draft and Apply action with driver readback. The app verifies the current mode and the user’s write access to the driver attribute. These controls adjust the live driver values. [Wheel tuning support](docs/research/2026-12-20-wheel-tuning.md)
- The direct-drive force feedback filter has levels 1–15. Native RS50 drivers can also expose an independent automatic filter toggle. Apply either draft to change the corresponding driver setting. [Filter verification](docs/research/2026-12-20-wheel-tuning.md#force-feedback-filter)
- Supported direct-drive wheel drivers expose **Wheel profile** on the Device page. Select desktop mode or an onboard slot (1–5), then choose **Apply wheel profile**. Profile names are read from the wheel driver on opening the page, with a manual refresh available. The selector confirms the slot and mode. The native RS50 exposes the settings stored by the selected onboard slot; compatibility firmware and desktop-only settings retain their mode restrictions. [Wheel profile selection](docs/research/2026-12-20-wheel-tuning.md#onboard-profile-selection)
- Expand **Rename onboard slot** to edit a name reported by the driver. Choose the slot, enter a name and select **Write slot name**. The wheel stores it immediately. Native and identified compatibility RS50 units use up to nine ASCII characters and save uppercase names; other supported direct-drive models use the driver's 14-byte transport limit. The current mode and tuning stay as they were. [Wheel slot naming](docs/research/2026-12-20-wheel-tuning.md#onboard-slot-naming)
- On a native RS50 with the driver's brake-force attribute, **Pedal tuning** displays the last reported threshold in desktop mode. Select an onboard slot to edit its brake force (0–100%), then choose **Apply brake force**. Apply reselects the shown slot, writes the absolute value and checks the driver cache. The driver reports a cached threshold that can lag a hardware slot change. [Brake force verification](docs/research/2026-12-20-wheel-tuning.md#onboard-brake-force)
- A native RS50 onboard slot also supports steering range, force feedback strength, damping and TRUEFORCE intensity. Each **Apply** action explicitly selects the visible slot and writes the absolute value. Application-linked ranges use desktop mode. The **Force feedback filter** editor displays the cached level and automatic mode and applies both explicitly selected values to the shown slot. Refresh after an interrupted update. [Onboard tuning verification](docs/research/2026-12-20-wheel-tuning.md#native-onboard-range-and-tuning)
- **Wheel lighting** on supported direct-drive devices offers global LED brightness and, for the RGB-equipped RS50, the driver's animation and custom effect selections. In desktop mode, choose one of the four animations or a stored custom RGB slot. Select the custom slot to edit its name (up to eight printable ASCII characters), direction and ten LED colors with the color pickers or hexadecimal fields. **Rename RGB slot** and **Apply RGB pattern** check the driver cache. A color-only change sends the ten colors without rewriting the direction setting. Refresh after an interrupted update. Native RS50 onboard slots can store global brightness and an animation. Apply explicitly selects the shown onboard profile. Compatible G PRO devices use brightness through the supported driver control; their level-based rev lights do not use the RS50 RGB effects. [Wheel lighting verification](docs/research/2026-12-20-wheel-tuning.md#wheel-lighting-brightness-and-effects)
- Switch a supported direct-drive wheel to desktop mode, then open its Device page to read connected pedal response automatically. Editing requires driver write access. If pedals attached after the wheel base started are missing even after Refresh pedal response, reconnect the base with the pedals attached to refresh the driver’s accessory discovery. Choose a pedal and **Sensitivity** (0–100, 50 restores the built-in curve) or **Deadzone** (lower and upper percentages totaling less than 100). Both replace the same stored response curve. Apply sends the selected generator command and checks its reported cached values and the live point count. The driver reports neither the active generator identity nor the samples of the curve. Adjusting one leaves the other pedals unchanged. [Pedal response verification](docs/research/2026-12-20-wheel-tuning.md#desktop-pedal-response-curves)
- Supported direct-drive wheels show attached racing accessories and the RS Shifter & Handbrake's reported switch mode. **Racing accessories** reads the active mode on opening Device and refreshes it while visible and idle. Other device actions can queue behind a read. Periodic wheel input and combined-pedal mode polling wait for that read. Sequential shift actuation and digital handbrake actuation use 1–100%; analog handbrake sensitivity uses 0–100 (50 restores the built-in curve). Apply rechecks the physical mode and driver connection. Wait for the driver reply before editing again. The shift driver writes both directions and reports one direction for readback. [Accessory verification](docs/research/2026-12-20-wheel-tuning.md#racing-accessory-mode-and-actuation)
- Supported RS50 and G PRO wheel drivers offer **Calibrate wheel centre** on the Device page. Hold the wheel at its intended centre, open the confirmation and choose **Confirm centre calibration**. The driver reads the raw encoder and stores the current position in the wheel. Check steering in **Wheel inputs** afterward. The driver exposes an action receipt and no separate stored-centre readback. [Centre calibration](docs/research/2026-12-20-wheel-tuning.md#steering-centre-calibration)
- Save steering range per game. Enter the range on the wheel's Device page, choose **Use range in profile**, then save the profile. Save a range for the same wheel in your desktop fallback, and enable **Apply saved steering range when active** in the game's linked profile. [Wheel profiles](docs/research/2026-12-11-wheel-range-profiles.md)
- Record timed shortcuts in the Macro editor, edit their steps and play saved macros with cancellable Linux key-code playback. Audio output volume controls are also available.

Noise reduction shares its transform tables across microphone channels and
sessions. The 48 kHz benchmark measured lower processing time with identical
PCM output. [Processing measurements](docs/research/2026-12-13-noise-fft-performance.md).
The development build keeps its learned background level through mute
intervals with trace PCM residue, reducing the background surge on unmute.
[Mute recovery measurements](docs/research/2026-12-16-microphone-mute-calibration.md).

The high-pass, gate/compressor and default limiter have captured native synthetic comparisons at their documented boundaries. Gate/compressor factory captures retain an explicit small Warm preset numerical difference. Generated microphone EQ captures verify two filter responses. The development build places EQ after noise reduction and the gate/compressor so EQ boosts no longer raise the level used by the gate. Regression tests compare the full cleanup chain for all 12 factory presets against generated 48 kHz mono reference recordings. Physical speech and complete Blue VO!CE equivalence remain open. [Microphone EQ evidence](docs/research/2026-12-13-native-voice-eq.md) · [Factory preset tests](tests/fixtures/native-cleanup-presets/README.md).

Vendor surround equivalence, application switching on other Wayland desktops, physical button assignments, remaining lighting transports, firmware updates, pairing and many device adapters remain unfinished. The catalogue contains 150 peripheral identities and ten USB receiver identities. The Receiver category shows the documented pairing family; a receiver’s live feature inventory determines its available controls. The Catalogue and Device details also show model-specific pairing families and activation actions for 37 mice and keyboards with recorded pairing descriptors. Models that declare a required receiver also show its USB ID. The support matrix lists configurable devices and available controls.

Since 0.12.0, the microphone gate/compressor uses the measured Rust core
and mono buffering adapter, checked against [synthetic native fixtures](tests/fixtures/gating/README.md).
The built-in AM preset uses 270 ms of noise-reduction Release to match
the measured factory response. Select AM again and save to use this setting
in an existing profile. Release remains adjustable for custom settings.
With noise reduction, gate/compressor, band cleanup and limiting enabled,
Logilux adds about 34 ms of buffering, plus audio-server, device and
character-voice latency. [Synthetic full-preset comparisons](tests/fixtures/native-cleanup-presets/README.md)
verify the combined stages on generated 48 kHz mono input.

The startup noise-reduction candidate protects speech that follows digital
silence and waits for a steady background before using its room estimate.
[Recorded speech and startup noise measurements](docs/research/2026-12-16-startup-noise-estimate.md).

Hardware Apply uses the saved profile revision you selected. The development
build waits for a connected service and fresh inventory before enabling Apply.
The service rejects a conflicting save before accessing the device. Older
completions preserve newer saved settings and unsaved edits as pending.
The desktop and background service use matching builds for profile writes.
Opening Logilux or using a profile command during service shutdown waits
for the previous service to finish closing.
[Device refresh checks](docs/research/2026-12-13-device-action-hotplug.md).
See [profiles, upgrades and diagnostics](#profiles-upgrades-and-diagnostics)
for the current protocol and saved-data versions.

On devices with readable lighting settings, Apply verifies the zones after
all lighting writes are complete.

Since 0.13.0, camera slider, toggle and menu changes preview on the camera
immediately. **Save profile** keeps previewed settings;
**Discard** restores previous camera values before clearing the draft. It
stays available during an automatic device read. The development build also
accepts Discard during a live camera write and restores the values after the
request finishes. Close and profile switching wait for restoration. If a
camera disconnects or a value has changed externally, the draft stays open
with a restoration error and an explicit
choice to leave camera changes. A failed or uncertain write requires refreshing
controls before further changes. These checks do not provide an atomic lock
against other camera applications. Preview Start/Stop remains independent, and
editing requires a profile. Automatic-mode changes also retain their freshly read
manual values for Discard. If an uncertain mode write leaves a baseline unknown,
restoration reports the unresolved value and offers an explicit leave choice.
[Live-control evidence and limits](docs/research/2026-12-10-camera-live-controls-acceptance.md).
The user confirms live slider changes and Discard restoration on a StreamCam
with 0.13.0; this is a scoped physical-device report, not complete camera parity.
[Report and footer correction](docs/research/2026-12-10-camera-footer-stability.md).
Physical StreamCam checks verified that Stop and a preview client disconnect
restore the previous format and frame rate. The 0.63.0 package preview also
left an independent 24 fps capture running when it reported the camera was
busy. [StreamCam preview verification](docs/research/2026-12-11-streamcam-preview-hardware.md) ·
[Busy camera verification](docs/research/2026-12-13-busy-camera-preview.md#physical-streamcam-contention-and-24-fps-restoration).

Webcam preview skips short runs of damaged or empty buffers. The development
build also skips truncated frames and MJPEG frames at an old resolution while
waiting for a valid frame within the same session and deadline. If the camera
reconnects while preview is starting, wait for Gear to detect it and choose
**Retry preview** to open a new session on the current connection.
[Preview recovery tests](docs/research/2026-12-13-camera-payload-recovery.md).

If the camera disconnects during preview, reconnect it and start preview
again. The development build releases its preview buffers when the old
capture device disappears.
[Disconnect recovery tests](docs/research/2026-12-15-camera-preview-disconnect.md).

Headphones combines independent playback EQ and supported onboard hardware EQ.
Its [native controls](docs/research/2026-12-09-headphones-ui-acceptance.md),
[private-output audio/lifecycle](docs/research/2026-12-08-headphone-eq-acceptance.md)
and [saved-revision service](docs/research/2026-12-09-playback-service-acceptance.md)
checks pass. Physical output acceptance and complete vendor DSP equivalence
remain open.

Logilux 0.9.0 uses the paired native Rust helper for playback, raw microphone
capture and the processed virtual input. All seventeen private application audio
cases pass on current PipeWire and actual Ubuntu 22.04's older stack, including
idle processing, stable-source Restart, bounded Stop and scoped legacy recovery.
Package CI installs and removes the app/helper pair and device policy on four
distributions. Published files match their digests, frozen source and authored
notes; the packaged pair passes generated-audio checks. See
[release acceptance](docs/research/2026-12-09-0.9.0-release-acceptance.md).

![Logilux voice controls](docs/images/v0.12.0/character-voices.png)

Microphone and character voice controls in 0.12.0 with synthetic fixture data.
[Measured component and interaction checks](docs/research/2026-12-10-native-gating-acceptance.md).

![Logilux signal cleanup controls](docs/images/v0.8.4/cleanup.png)

Signal cleanup controls with synthetic fixture data.

## Downloads

Download the latest stable build for your distribution. The release page
lists the packages, checksums and changes for that version.
[Latest Logilux release](https://github.com/jonasthim/logilux/releases/latest) · [0.72.0 download verification](docs/research/2026-12-21-0.72.0-release-acceptance.md)

GitHub provides x86_64 Debian, RPM, AppImage and portable downloads alongside
an AUR recipe, authored release notes and SHA-256 checksums. Packages require
glibc 2.35 or newer and desktop graphics libraries. The workflow ships the
AUR recipe. Registry upload uses a configured AUR publishing account and can
be retried independently of the GitHub release. On Arch-based distributions, when the current build is only on GitHub,
extract its `-aur.tar.gz` recipe and run `makepkg -si` in the extracted
directory. The recipe downloads and verifies the matching binary archive.
[Release automation](docs/releases/README.md).

AppImage extract-and-run launches use independent private directories. If
temporary storage runs out of space or hits a quota, the launcher reports
the write error and removes its failed extraction. The
download includes the pinned runtime source, patch, build recipe, dependency
notices and complete libfuse source archive. The downloaded 0.14.0 AppImage
passed ordinary FUSE launches on X11 and Wayland. The 0.13.1 camera footer fix and live-control
Discard behavior carry forward.
[0.13.1 evidence](docs/research/2026-12-10-0.13.1-release-acceptance.md).

## Build and run

Rust 1.95 or newer, a C compiler, CMake, NASM and Linux desktop graphics libraries are required. Dependencies are pinned in Cargo.lock. Ubuntu build dependencies are listed in the [CI workflow](.github/workflows/ci.yml).

```sh
cargo build --release --locked --all-features
./target/release/logilux
```

The native egui window supports X11 and Wayland. Drag its edges or corners to
resize it. The minimum is 940×640 points. Maximize and Restore are in the
title bar. On a fractionally scaled display, the startup window fits its
logical area. Logilux retries once if its X11 window stays hidden at startup.
[KWin and other resize checks](docs/research/2026-12-12-kwin-fractional-resize.md).
Its private user-session service starts automatically. Audio inventory/volume uses `pactl`; live processing requires PipeWire and its PulseAudio compatibility server. Playback and microphone capture use the paired `logilux-audio` helper and system PipeWire client library, with WirePlumber providing port configuration. Headsets use hidraw and cameras use V4L2. Device permission failures appear in diagnostics.

Distribution packages, including the AUR recipe, install an optional
`logilux.service` user unit. The GUI starts its own daemon when none is running,
so an inactive optional systemd unit does not mean the backend is missing.
When the installed app starts after an upgrade, it replaces a verified older idle
service automatically. Active work requires the explicit Restart service action.
The same handoff applies when the native package is removed while its service
is still running, even if the AppImage has the same version. The AppImage
starts its own service with the existing profiles once the old service stops.
For manual repair, save your work, close older windows, run `logilux stop`, then
reopen the installed app. Stopping ends live processing and macro playback; saved
profiles remain in the state directory. See
[upgrades and diagnostics](#profiles-upgrades-and-diagnostics).

The development service can answer complete requests while other clients are
still sending requests or reading large responses. It expires incomplete calls
and replies that take too long to send. Device commands run one at a time.

From a release archive, run `bin/logilux` or install as your normal user:

```sh
sh scripts/install-user.sh
~/.local/bin/logilux
```

The installer adds the binary, desktop entry, original icon, AppStream metadata, license notices and optional user service unit, then requests administrator authentication to install Logilux’s device-access policy. Native DEB/RPM/AUR packages install that policy through the package manager. Neither path enables startup or applies device settings. The GUI and background service run as your normal user. Custom installations support `--prefix /absolute/path` and `--binary /absolute/path/logilux`. Host-linked x86-64 archives are not universal AppImages; inspect `ldd bin/logilux` on another distribution.

Starting with 0.42.0, native installation also sets up the systemd
socket that protects HID++ command ownership. AppImage users can install it
through **Settings → Set up device access**. The first Linux account with
access to a connection keeps its reservation for tracked commands, including
lighting takeover. After switching accounts, reconnect the receiver or device
before using these controls. If the socket is unavailable, **Repair device
access** retries its activation on a systemd desktop.

The portable archive installer also registers the bundled audio component
for your systemd user session. With compatible PipeWire and WirePlumber,
sign out and back in to use stereo EQ and microphone effects on your
existing audio devices. Audio setup runs as your normal user. The
installer keeps existing LADSPA search paths and gives a native
Logilux package precedence. In the AppImage, open **Settings → Direct
audio setup → Set up direct audio** to install the same component for
your account. Settings identifies staged audio files that need an update
to match this AppImage. **Update direct audio setup** replaces those files.
When they match, choose **Restart audio session…** to reload the user
configuration and restart PipeWire and WirePlumber, including PipeWire’s
PulseAudio service if it is running. Close calls and recordings before
confirming. Logilux waits for the previous audio devices and checks the
default input and output. If a device is missing or the default selection
changed, Logilux directs you to sound settings. When a virtual endpoint or
dummy device was the default, Logilux checks every regular device it
detected in that direction before the restart. The next effect start checks
whether it can use your regular device. Sign out and back in if your desktop cannot
reload the component this way. **Remove setup** removes the files and takes
effect after signing out and back in. If Settings reports a different system-installed audio policy,
install a native Logilux package that matches the AppImage before signing
out. The native policy takes precedence in the standard setup, even after
the AppImage audio files have been updated.

## Editing profiles

Choose a profile in the title bar or Profiles list to open its editor. If there
are unsaved changes, choose **Save and switch**, **Discard and switch**, or
**Keep editing**. Escape keeps the edits. Save and switch waits for confirmation;
validation errors, revision conflicts and service failures keep the draft open.
A save is confirmed only when its returned content and next revision match the
submitted profile. Missing or altered confirmations keep the edits open.
If newer edits arrive during the save, those edits also remain open.
**Save profile**, Ctrl+S and **Save and switch** accept one save while
automatic device settings are being read. The save runs as soon as the
read finishes.
**Discard and switch** and **Discard and close** stay available during an
automatic device read. When camera edits need restoring, the app waits
for the read and restores the camera before switching or closing.

Use **Export draft copy** on Profiles to back up unsaved edits as JSON, including
when the service is unavailable. It creates a fresh recovery-profile identity
so Import can restore it beside the original. **Import profile** accepts one
click during an automatic device read and imports when the read finishes.
**Export saved** exports the stored profile. Exports contain profile settings and macro references, not macro
definitions; keep the JSON where you keep your own backups. Draft copies use the
normal validation and the profile import limit of 1 MiB plus one byte for the two-digit schema version. Before deleting a macro, remove its
assignments and save each profile that uses it. Logilux names a saved profile
that still references the macro if deletion is blocked.

Use **Save edited copy** to keep the current edits as a new “copy” profile while
preserving the original saved profile. This is also a way to keep your work after
a revision conflict. The editor opens the copy after a confirmed save; newer
in-flight edits stay open instead. **Save edited copy** accepts one click
during an automatic device read and saves the copy when that read finishes.
If the source editor has live camera changes, it stays open so you can
restore the camera from that editor.

On X11, KDE Plasma 6 Wayland or supported GNOME Wayland versions, link a program
in Profiles and save. Enter the
absolute path of its executable or use **Steam library** to search installed
Steam apps by name or App ID. You can also enter a link such as `steam:730`.
When the program is in the foreground, Logilux selects its profile. A Steam
link takes precedence if the focused local process supplies a matching Steam
App ID and its executable also has a profile. The background service starts
monitoring saved links at launch, so the Logilux window can stay closed.
**Make active** sets the
fallback for unlinked apps. **Persistent profile** takes priority over
application links. Keep each link unique. Ambiguous links and unavailable
detection use the fallback. The path under `/proc/<pid>/exe` identifies the
executable after any launcher or symlink.
On KDE Wayland, if the focused process exits before the next focus event,
Logilux uses the fallback until KWin reports the new window. The development
build reads KDE's window events through a local Wayland connection. It uses
the fallback if the compositor stops responding or the session does not
expose the window-management interface.
[KWin profile verification](docs/research/2026-12-11-steam-profile-links.md#reading-kde-foreground-state-from-wayland).
Use **Apply to device** to send saved hardware settings. For HID++ devices the
service checks the current connection before writing, and the result lists which
settings passed readback. If a hardware request times out, Logilux can try the
remaining settings after rechecking the same connection. The timed-out setting
requires a new Apply. To switch settings automatically on a supported HID++
mouse or keyboard, save settings for that device in both profiles, set the
fallback with **Make active**, then enable **Apply device settings when active**
on the linked profile and save. This applies differences in mouse DPI, polling rate, RGB lighting and
compatible Litra white light power, brightness and temperature after focus
settles. It restores saved fallback values when leaving the linked app. Automatic HID++ controls and steering range restore only on the
connection they changed. If that connection was replaced, an active linked
profile can apply its saved values once the new connection is verified.
Logilux rechecks the HID++ device connection after the final settings reply
before recording an automatic change.
Logilux preserves DPI, polling rate, white light and steering range changes
made by another tool while the linked profile is active. A white light that
already matches the linked profile stays unchanged when it loses focus. If a
light changes externally between automatic write attempts, Logilux stops
retrying that override.
Imported and duplicated profiles start with automatic application off.
Enable **Use saved playback EQ when active** to switch a running EQ to
that linked profile's saved curve. The linked profile needs settings for the
same output device and playback format. Leaving the app restores the curve
you last applied to the running route. Use **Start EQ** to open a route.
Enable **Use saved microphone processing when active** to switch a running
microphone to the linked profile's saved processing for the same device.
The selected input stays connected, including the **Logilux Microphone** export
when the virtual route is active.
Leaving the app restores the last manually started or restarted processing.
For a linked app that needs a camera preset, save its image settings, enable
**Apply saved camera settings when active** and save the profile. Logilux
captures the connected camera's current values, applies the preset after
focus settles and restores those values when you leave the app. Opening
**Image** to edit the camera releases the profile's settings first. The editor keeps control while focused or while live edits are unsaved. Camera profiles leave
capture running and require a readable baseline on the current connection,
including any manual value that a saved automatic mode may overwrite.
A USB camera that connects or reconnects while its linked app is active picks
up the saved settings after the service sees the new connection. Logilux skips
a dependent camera setting if its mode changes or becomes unreadable before
the write. If a manual reading changes after profile preparation, independent
settings can still apply on the same connection. When restoring, Logilux
keeps outside edits and still restores unrelated settings it can verify.
If a reading fails, Logilux restores the settings it can verify and rereads
the pending settings before retrying.
Image editing waits while the service still owns values it must restore.
The editor becomes available after a verified restore, a confirmed replacement
or an outside change.
[Physical StreamCam profile verification on X11 and KWin Wayland](docs/research/2026-12-11-foreground-camera.md#physical-streamcam-profile-switching).

On GNOME Shell 46 or 50, open a profile and choose **Install GNOME integration**.
Sign out and back in, then enable **Logilux App Profiles** in GNOME Extensions.
This setup is per user and applies to all Logilux package formats. The link can
follow both Wayland and Xwayland windows. Use **Make active** when foreground
detection is unavailable. `logilux profiles status` reports the active,
fallback and persistent profile IDs and whether detection is available.
[GNOME integration and verification](docs/research/2026-12-11-gnome-foreground.md)

![Unsaved profile switching](docs/images/v0.7.0/profile-switch.png)

Profile-switch confirmation with synthetic fixture data.

![Offline draft backup](docs/images/v0.7.0/draft-export.png)

Draft export with synthetic fixture data.

## Sharing diagnostics

Open **Settings → Share diagnostics** to review and copy a support report. It
includes the application version, last-known service status, aggregate counts,
public catalogue model names, USB vendor/product IDs and HID++ probe flags.
It excludes profile/macro contents and names, personal device names, paths, audio
node identities and raw error messages. Review it before sharing. Refresh report
uses the latest received snapshot; disconnected data may be stale. Reports include
up to 64 devices and clearly mark truncation. Copying does not upload anything.

![Diagnostic report preview](docs/images/v0.7.0/diagnostics.png)

Report preview with synthetic fixture data.

## Device settings and microphone effects

In **Settings → Audio output**, choose an output, adjust the level and select
**Apply volume**. The app shows the current server level alongside your
edit. If the selected output disconnects or is replaced, Logilux clears the
edit even while another page is open. If an output returns under the same name,
the slider shows its current level. Logilux checks that the output you edited
is still present before applying the volume and verifies the result on each
channel.

Create a profile and open a device. **Save profile** persists settings;
**Apply to device** separately writes saved hardware settings. Camera controls
preview immediately, and **Discard** restores their prior values.
Camera Apply checks the USB connection throughout the write and reports only
saved controls confirmed in the final readback. If Apply reports an uncertain
outcome, use **Refresh controls** to see what the camera accepted.
Live reads are snapshots of the device, not continuously synchronized values. PRO X2 active EQ writes preserve frequency/Q descriptors and verify readback; saving to headset flash is not implemented.
If a receiver refuses a request, Logilux checks whether the headset is
connected. A confirmed disconnect shows a power or connection message.
When the connection state is unclear, the report includes the receiver error.

On the **Microphone** page, **Receiver microphone** (PRO X 2) or **USB
microphone levels** shows available hardware input gain and capture mute.
Supported catalogue USB microphones, earbuds and headsets require a unique
associated ALSA capture card and compatible mixer controls. Set **Input gain**
and choose **Apply input gain**, or use **Mute input** and **Unmute input**.
Stereo gain shows the average level; an explicit change sets both channels.
Gain or mute can remain available independently. These changes affect apps
using that microphone and work without a profile. If a background device
read is running, the adjustment waits for that read before checking the
connection. After an external level change or a reconnect, use **Refresh
microphone levels** before retrying.
[USB mixer verification](docs/research/2026-12-20-usb-microphone-levels.md)

On the **Microphone** page, turn on **Processing**, choose your effects, and
save. Choose the input and press **Start microphone**. With the Logilux
WirePlumber component loaded, compatible PipeWire inputs run EQ, signal cleanup
and character voices on the microphone already selected in your apps.
The development build can also keep your regular microphone on PipeWire
1.6.0–1.6.8 when the loaded Logilux component confirms the active effects.
If the page asks you to load the audio component after an update, follow
that prompt before starting the microphone again. The updated component
continues advertising compatible microphone policy versions so an existing
service can finish upgrading on the regular microphone.
If the page reports **Logilux Microphone** as the output, select that input
in the app where you record or call.
The development build supports 16, 22.05, 24, 32, 44.1, 48, 88.2, 96,
176.4, and 192 kHz graphs. It
uses the live PipeWire graph rate to check whether effects can run on your
usual microphone, even when the device advertises a different rate. Stereo
cleanup links the gate, compressor and limiter across both channels. The
development build also links the de-popper and de-esser across channels.
[Stereo band cleanup measurements](docs/research/2026-12-15-linked-stereo-band-cleanup.md).
If the current audio session still has an older WirePlumber component,
effects on a stereo source use the mono virtual input until the session
loads the updated component. [Stereo microphone measurements](docs/research/2026-12-13-linked-stereo-microphone.md).
The development build reduces CPU work when resampling stereo microphone
effects. [Stereo conversion measurements](docs/research/2026-12-15-microphone-source-rates.md#stereo-conversion-callback-cost).
On 88.2 to 192 kHz graphs, the development converter keeps more of the
microphone signal near the top of the audible band.
[High-rate conversion measurements](docs/research/2026-12-15-microphone-source-rates.md#upper-passband-on-fast-graphs).
**Waiting for audio** means the effects are ready. Start recording on your
usual microphone. When the page says **Microphone effects are active on your
selected input**, PipeWire has an active recording link and Logilux has
verified the effects graph. With the current audio component, the level meter
shows the peak of the signal sent to apps during recording, including when
effects are bypassed. The meter refreshes about four times a second while the
Microphone page is visible and processing is running. It uses the existing
recording path. **Activity unknown** appears while Logilux checks
the running graph and recording connection. If PipeWire rebuilds the graph
or WirePlumber restarts while the PipeWire session stays open, Logilux tries
to restore the applied effects on the same input. It can recover between calls
and while recording. After a WirePlumber restart, the development build starts
recovery as soon as the replacement audio policy is visible. It checks the
running rate before reattaching effects. Stop cancels recovery. If the graph remains unavailable,
Logilux reports the error and offers Start again. After reconnecting a disconnected microphone, choose **Start
microphone** to apply effects to the new connection. Use **System default**
if your headset is already the default input. **Bypassed** means apps receive
the dry signal. In the development build, turning off every Blue VO!CE stage
and setting Character to **Off** also passes the original samples through on
the direct microphone at any supported graph rate. After picking a different character voice, use
**Save profile**, then **Restart microphone**. While processing is running,
the Character tab shows the effect applied to the microphone. This line
keeps showing the current effect as you edit and save the next choice. If an
edit is rejected before the audio settings change, or the previous settings
are restored and verified, Logilux keeps the current processing session.
Retry **Restart microphone** when the input is available.
In the development build, changing the high-pass cutoff or enable setting,
the enabled noise reduction’s sensitivity, bias, maximum attenuation or
release, the enabled three-band EQ’s frequency, gain and Q, the enabled
gate or compressor settings, the enabled de-popper and de-esser settings,
or the enabled limiter’s attack, release and boost can retain processing
history through **Restart microphone** on the regular input. Linked profile changes on the optional
virtual input also preserve this history. A regular input at 48 kHz can fade
smoothly between its isolated high-pass and dry audio. A resampled graph can
rebuild the effect at the fully dry boundary to preserve the original PCM.
Other changes may rebuild the processing graph.
[Live attenuation measurements](docs/research/2026-12-20-live-noise-attenuation.md) ·
[Live noise controls measurements](docs/research/2026-12-20-live-noise-controls.md) ·
[Live microphone EQ measurements](docs/research/2026-12-20-live-voice-eq.md) ·
[Live high-pass measurements](docs/research/2026-12-20-live-highpass.md) ·
[Live limiter measurements](docs/research/2026-12-20-live-limiter.md) ·
[Live gate and compressor measurements](docs/research/2026-12-20-live-gating.md) ·
[Live band cleanup measurements](docs/research/2026-12-20-live-band-cleanup.md).
The calling app’s output can stay on its existing playback device.
For apps that list ALSA inputs, the PipeWire PCM carries the processed signal
when it captures the selected microphone. Direct ALSA hardware inputs bypass
the PipeWire filters.

In the development AppImage, if processing starts on **Logilux Microphone**
because direct audio is unavailable, choose **Open direct audio setup** on the
Microphone page. Run setup in Settings and reload the audio session before
starting microphone processing again. The virtual input remains available
during setup.

[Direct character voice verification](docs/research/2026-12-12-direct-character-voices.md) ·
[Dilla mic test with the regular input and output](docs/research/2026-12-13-0.35.0-release-acceptance.md#dilla-with-its-regular-input-and-output)

On a native installation, choose **Restart audio session…** when Logilux
reports that direct audio was unavailable. Close calls and recordings first.
Confirming reloads WirePlumber's installed policy and may briefly interrupt
playback. Logilux checks whether the previous devices returned and whether
the default input or output changed. On desktops without a systemd user WirePlumber
service, sign out and back in to load it. If Logilux was using its virtual route, choose **Stop
microphone**, then **Start microphone** to check for direct audio again. Select your usual microphone in the calling
or recording app. When the title bar shows **Virtual mic**, select **Logilux
Microphone** in that app to hear the processed signal. If more than one Logilux policy advertises the same direct audio effect, the
development build reports a conflict. Direct audio requires one policy owner
for that effect. The fallback input has low automatic routing priority so an available regular microphone stays the
default under ordinary WirePlumber settings.

Save, then use **Restart microphone** to hear edited settings on the current
route. Restart stays available if you reopen the app while the running profile
and device have saved microphone changes. Saving another profile leaves the
running session alone. **Start microphone** and **Restart microphone** can queue
while a background device read finishes.
In the development build, **Start microphone** and **Restart microphone** use
the saved profile revision shown in the app. If another window saves a newer
revision first, review the updated settings and try again. A rejected
restart leaves the running microphone session active.
If the service reports a different input, **Restart microphone** retries
the originally requested input. You can also choose another input.
**Stop microphone** removes the effects or virtual source and keeps
your default input. Direct processing waits for WirePlumber to confirm
that the effects have been removed from the original input. Both Stop buttons
show that the request is pending until the service replies. You can retry if
cleanup fails. The Stop result appears before the next audio device refresh.
Reopening the window uses the active input. To switch
to another compatible microphone, select it and choose Restart. Logilux can
finish switching direct inputs after it stops a helper that stalls while
releasing the previous input. If Restart fails after releasing that input,
the app reports the failure while the service finishes cleanup. If the warning
persists, choose **Stop microphone** to verify cleanup before starting again.
This also applies when startup times out and effects may still be attached.
Pending cleanup survives a service restart. The service checks the original PipeWire socket.
Stop first when moving from direct processing to an input that needs the
virtual route.

An audio session can keep an older WirePlumber policy after Logilux updates.
[Upgrade verification](docs/research/2026-12-14-0.27-to-0.43-audio-upgrade.md).

**Automatic input** selects a single compatible PipeWire input associated with
the current USB headset or microphone. When none or several match, choose an
input in the list. A manual choice applies to that device page and remains
available when you return to it while the input is connected. If PipeWire
replaces that input, choose it again before starting or restarting processing.
Choose **Automatic input** to use the current USB device association.
While processing runs, automatic selection stays with its USB device. If its
input reconnects, **Restart microphone** uses the freshly verified input.
If the service has already stopped processing, choose **Start microphone**.
Opening another device shows that device’s input. Choose **Restart microphone**
to switch processing to it.
[Microphone input verification](docs/research/2026-12-11-associated-microphone-input.md)

If Logilux reports an old microphone still active on PipeWire 1.6.2, sign out
of the desktop session and sign back in. Logilux can then clear the stale FIFO.
This applies to a microphone export left by an older build. Current microphone
sessions use native PipeWire sources. In 0.14.2, live recording buffers a small
reserve to absorb short scheduling delays. Start, Restart and Stop stay in the
Microphone page.
[Microphone measurements](docs/research/2026-12-11-native-microphone-quantum.md).


On **Headphones → Playback EQ**, drag a fixed-frequency handle, use Up/Down on a
focused handle, enter a numeric gain or choose **Flat**, **Bass lift** or **Voice
clarity**. In 0.14.0, the headset's compatible output is automatic.
Choose only when that device has multiple compatible outputs. Save the profile,
then press **Start EQ**. The DEB, RPM and AUR packages and the portable
archive installer install the Logilux WirePlumber component. With PipeWire 1.6 and compatible
WirePlumber policy, stereo EQ runs on the selected output and apps keep
their device selection. The component loads when a new audio session starts,
such as after signing out and back in. AppImage users can set up the component
in **Settings**. When the Headphones
page displays **Logilux Headphones**, select that output in the app you want
to process. If the page says the direct audio component is not loaded, sign
out and back in after installing, updating or setting it up, then start EQ
again to use the regular output.
In the development AppImage, **Open direct audio setup** takes you to the
setup card in Settings while the current EQ session continues. Use **Restart
audio session…** once the files match, then start EQ again.
If WirePlumber restarts during direct stereo playback, Logilux tries to
restore the last applied curve on the same output. During recovery the audio
policy verifies removal of the earlier Logilux graph before advertising
readiness. This also covers a restart between playback sessions. **Stop EQ**
cancels the attempt. If your headset reconnects and the output changes, stop the old EQ
session and choose **Start EQ** on the current output. A queued Start checks
that the selected output is still the one shown when you clicked.
**Start EQ** and **Update EQ** can queue while a background device read
or inventory snapshot finishes, including a refresh queued during a service
restart. Save the profile first and wait for any pending profile writes.
When using **Logilux Headphones**, EQ keeps processing while the output
check queries the server. Each check allows up to one second for its inventory
queries. If two checks time out in a row, EQ stops and reports the timeout.
After the route closes, use **Start EQ** to try again.
If cleanup still needs attention, use **Stop EQ** to retry it. When a direct
output is suspended, Logilux temporarily wakes it with silence so it can
verify that the previous EQ graph has been removed.
For multichannel media, choose **5.1 surround** or **7.1 surround** beside
the curve, save the profile, then Stop and Start EQ if playback is already
running. Select the corresponding channel layout in your media or game
settings. On compatible PipeWire and WirePlumber versions, the development
build starts EQ on the selected headset and waits if the app has yet to open
a matching surround stream. Start playback through your regular headset.
The development build supports direct
surround on 44.1, 48, 88.2, 96, 176.4 and 192 kHz PipeWire graphs. If the
graph switches between these rates while a matching stream stays on the
headset, Logilux rechecks it and restores the last applied curve.
The development build accepts 5.1 streams with either side or rear surround
channels, including explicit 5.1 side-channel playback through Wine.
When the app or game needs to discover a multichannel device, enable
**Use Logilux Headphones** before starting EQ. Then select **Logilux Headphones**
in that app. Logilux sends the binaural mix to the headset's stereo output.
If direct setup is unavailable, Logilux can also start the virtual output
after confirming that any attempted direct route closed. The updated speaker
renderer requires its matching installed and loaded audio component for the
regular output. An earlier component triggers the same automatic fallback.
[Surround playback verification](docs/research/2026-12-11-spatial-playback-integration.md).
Choose a **Room preset** for the selected 5.1 or 7.1 format.
Gaming uses the independent measured speaker voicing as its baseline. Entertainment
emphasizes the surround pair and reduces front emphasis, while Sports
adds center emphasis. These are independent room balances derived from
[measured mode behavior](docs/research/2026-12-20-pro-x2-room-and-stereo-modes.md).
Save and Update apply the selected room without changing the playback
endpoint or format.
The **Surround speaker levels** controls adjust each input independently
in 5.1 and 7.1. Choose 0 to mute that input, 10 for unity gain, or 11 for
a small boost. The levels apply before binaural rendering, including the
subwoofer. The development renderer applies an independent centered bass
response informed by measured PRO X 2 LFE behavior, so the subwoofer has
stronger low-bass emphasis and attenuates higher frequencies.
[LFE response evidence](docs/research/2026-12-21-surround-lfe-response.md). The front, center, rear and side speakers also receive
a symmetric independent broadband and low/mid-frequency correction designed
from separate native measurements. [Speaker voicing evidence](docs/research/2026-12-21-surround-speaker-voicing.md).
Side-channel settings are kept when switching back to 5.1.
**Reset speaker levels** restores all visible channels to 10.
When the headset format is Stereo, **Stereo presentation** offers Off, Super
Stereo Front, Super Stereo Wide and Traditional. Front and Wide use independent
head-related responses for two virtual speaker positions. Traditional applies
an independent low-frequency voicing and keeps channels separate. Off preserves
the ordinary stereo signal. Save and Update EQ changes the presentation while
keeping the original output or the active fallback route. The modes use
[measured reference behavior](docs/research/2026-12-20-pro-x2-room-and-stereo-modes.md).
Edits and Save leave running audio unchanged; **Update EQ** explicitly applies
the saved revision. While using the regular headset output for surround, keep
compatible audio playing through it when you choose **Update EQ**. If the stream
ends or changes outputs, Headphones shows **Waiting for a matching surround
stream**. Stereo streams keep their normal routing while Logilux waits.
The last confirmed curve resumes when a matching stream returns. If the
headset output disconnects, Logilux closes its surround route once release is
verified. Reconnect the headset and choose **Start EQ**.
If WirePlumber restarts during direct 5.1 or 7.1 playback, Logilux reconnects
to the same output when the policy and matching stream return during recovery.
If the stream moves during **Update EQ**, the saved edit stays available to
apply again after the stream returns. Save remains available while waiting. **Stop EQ** remains in the header across
navigation and pending startup. Stop before choosing
a different running owner or output. System defaults are not changed. Outputs
are associated through ALSA card metadata and the physical USB path, not their
names. An unavailable or unsupported profile stays explicit; use a stereo output
profile when the current channel layout is unsupported. Output association
currently covers USB HID/ALSA devices; other transports and missing identity
remain unavailable rather than falling back to an unrelated output.

Logilux 0.14.0 changes USB HID device keys to include the USB port and
serial, preventing identical serials from merging separate units. Existing saved
entries are retained for export but are not automatically rebound. Re-enter and
save settings for the newly identified gear; moving it to another USB port also
requires selecting/saving that identity. Camera keys and non-USB HID keys are
unchanged. No compatibility migration rewrites personal profiles.

**Onboard EQ** remains a separate mode for supported hardware. Read badges describe
hardware reads; **Last hardware attempt** is historical feedback, not proof that
the current draft or saved revision was applied. Playback presets are available
for headsets, G FITS earbuds and speakers. G FITS uses stereo software EQ and
the microphone processor when its USB audio routes are available. Its onboard
controls, individual battery reporting and Bluetooth audio support remain open.
Microphone-only devices retain their microphone workflow.

On KDE Plasma, the volume panel can hide virtual devices: enable **Show virtual
devices** in its menu. This filtering and option are present in the
[upstream volume applet](https://github.com/KDE/plasma-pa/blob/12b04d70bb7e2c3b156356bc7b4b3174f29adb08/applet/main.qml#L779).
When a virtual route is active, select **Logilux Microphone** as an input or
**Logilux Headphones** as an output in the receiving application. An app using a hardware-only ALSA device list may
expose only a generic PulseAudio/PipeWire plugin; use its PulseAudio/PipeWire
backend when available so it can enumerate server sources and sinks by name.
The native virtual microphone keeps queued audio when PipeWire changes buffer
sizes during a recording, as long as it has enough samples for the next request.
The virtual headphone output has low automatic routing priority so an available
regular output stays the default under ordinary WirePlumber settings, including
on Ubuntu 22.04. Apps can still select **Logilux Headphones** for stereo, 5.1
or 7.1 playback.

On **Microphone → Character**, choose **Off**, **Giant**, **Chipmunk**, **Robot** or
**Radio**. Character effects preserve your cleanup settings and use the same
Save/Start/Restart workflow. Off is the default; Processing bypass also bypasses
characters. Giant/Chipmunk shift pitch down/up seven semitones and add about22 ms
of processing delay. Robot gives a metallic tone; Radio narrows and saturates the
voice band. These original Logilux effects extend the existing Rust microphone processing.

![Character voice presets and microphone delay](docs/images/microphone-character-latency.png)

Character controls shown with synthetic fixture data.

The development build uses the measured 32-band noise model at 48 kHz mono.
Maximum attenuation caps the reduction. Logilux keeps the saved Release
control for gain recovery and preserves the room estimate during digital mute.
[Noise-band verification](https://github.com/jonasthim/logilux/pull/139).

The development de-popper and de-esser use measured per-band detection and
gain recovery. Enabling either control adds about 3.3 ms of buffering. Noise
reduction with limiting adds about 25 ms. Audio-server and device delay are
additional. See the [preset notes](assets/bluevoice/README.md).

Failed device reads and observed reconnects retire cached hardware values and verified badges. Saved preferences and unsaved edits stay intact. Read the device again to restore its observation; ordinary snapshot polling does not renew the read time. An empty camera reply shows **Camera returned no controls** with a retry.

Image shows a failed control read beside **Retry camera read**. You can keep a
running preview open while retrying the controls.

![A synthetic camera with live preview and a control read error](docs/images/camera-read-error.png)

Logitech USB webcams are discovered through Linux video interfaces as well as HID.
This includes the catalogue's BRIO 4K Stream Edition (`046d:086b`), even when it
has no HID interface. Multiple video/metadata nodes appear as one camera; matching
uses the physical USB unit, never just the model. Camera identity combines the
USB port with the serial when available, so another camera with a duplicate
serial cannot take over that identity during hot-plug. Moving a camera to another
port changes its identity. In0.8.3, camera IDs change from earlier development
builds: profiles remain readable, but camera preferences saved under old IDs must
be entered and saved again for the newly identified camera. Discovery can list a camera before video-node access is available;
**Retry camera read** or **Refresh controls** retries a read and reports an error if no unique capture
node can be used. This does not establish physical acceptance of every catalogue model.
**Apply saved settings** uses the camera connection from the latest verified
controls read. A click during an automatic read queues one Apply for when
the read finishes, including when Logilux is refreshing that camera. If the
camera reconnects while Apply is waiting, refresh the controls and retry.
If the driver reports a control but its current value cannot be read, Image
marks it **Value unreadable**. **Refresh controls** retries the read. **Use
defaults** adjusts controls with a readable baseline so Discard can restore them.
If a mode would change a manual setting whose current value is unreadable,
Image asks you to refresh that setting before changing the mode.

After an unconfirmed camera mode change, choose **Retry camera read** before
using **Discard**. If the camera returns all previously stable writable values
after the mode is restored, Discard completes. If a value still differs or the
original values could not be verified, Logilux keeps the draft and reports the
incomplete restoration.

Supported BRIO webcams, including MX Brio 705, that report the expected
Logitech extension show **Field of view** under **Image → Framing and power**. Choose 65°, 78°, or 90°.
The setting follows the same live edit and Discard workflow as other camera
controls. Physical verification of this control is pending.

MX Brio (`046d:0944`) and Brio 500 (`046d:0943`) also show **Show mode**
under **Framing and power** when the matching extension is available. The
camera can adjust the framing when tilted. Logilux rereads the camera after
a mode change and checks the current framing every second while Show Mode
is on and Image is visible and idle. Leaving Image returns to the ordinary
device read schedule. A conflicting framing change shows the actual camera
value below your edited setting. Discard restores the mode and observed
framing changes when their current values still match the edit. Physical tilt
and restoration in Logilux remain to be verified.
[Show Mode verification](docs/research/2026-12-21-camera-show-mode.md).

**Image → Image processing** shows wide dynamic range, image stabilization and
sensor HDR modes when the camera exposes those controls through V4L2. Use the
reported switches and menu options with the usual live edit, Save and Discard
workflow. Switches show **On** or **Off**, and long control names wrap at
narrow widths. Availability depends on the camera and its Linux driver.
On StreamCam, Reach, BRIO, BRIO 4K Stream Edition, Brio 500, 501 and 505,
MX Brio and MX Brio 705, a reported binary backlight compensation control
appears as **HDR** in the same section when no separate HDR or wide dynamic
range control exists. Its existing setting ID is preserved. Live edits and
Discard use the camera's readback. The mapping uses recovered product
definitions and independent camera measurements or reports. Physical HDR
comparison in Logilux remains pending.

MX Brio (`046d:0944`) also offers tint, vibrance, exposure compensation and
white balance warmth when the expected Video Pipe controls are present.
These sliders use the ordinary live preview, Save and Discard workflow.
Starting in 0.58.0, **Image stabilization** is available for a StreamCam
with the matching Logitech extension. Discard restores the switch and any
zoom change the camera reported during the edit. A physical StreamCam
passed switch and brightness readback during a continuous 720p preview
with the 0.62.0 package preview.
[Physical camera verification](docs/research/2026-12-16-streamcam-live-physical.md).

Camera reads do not capture video. On **Image**, press **Start preview** to check
your framing and **Stop preview** to release capture. Switch on **Mirror** to
flip your preview horizontally or **Grid** for a rule-of-thirds framing guide. Both preferences are remembered separately for
each camera, apply immediately to the displayed image, and leave the capture
stream and hardware settings unchanged. Preview works independently
of profiles and control reads, including when a camera returns no controls.
**Auto resolution** chooses the camera format automatically. Choose an advertised
resolution from the same menu to use that exact size. Changing it during
preview releases and reopens capture. Each camera remembers its selection;
choose Auto again if a remembered resolution is unavailable. Capture above
1920×1080 is downscaled for display while preserving aspect ratio. After choosing
a resolution, the **Auto fps** menu offers the frame rates advertised for that
size. Choose a rate to use it exactly, or leave Auto to choose an advertised
rate near 30 fps. Changing a live rate restarts the preview while preserving
the camera’s original capture format and rate on Stop. The rate is remembered
with the resolution, and a new resolution resets the rate to Auto. When the
driver provides no rate list, Auto uses its default for that format.
Camera controls scroll independently, keeping the image and Stop visible at
the minimum window size. With a profile, the save bar stays in place during edits.
Frames stay in memory; preview does not record or save images. Navigation and
preview subscription are synchronized, so a delayed start cannot authorize
capture during a page change. Leaving Image,
disconnecting the selected device, minimizing with the title-bar button or closing
the window stops preview. A confirmed camera reconnect clears the old preview
and offers **Retry preview**, including when Gear still shows the same camera.
The development service can detect that the USB connection changed while
frames arrive, even when the camera controls are unavailable.
A reported hidden or minimized window also stops preview. When a compositor
hides the window by withholding redraws, the development build stops preview
after three seconds without a redraw. Restoring the window leaves preview off
until you press **Start preview**.
[Compositor verification](docs/research/2026-12-16-camera-preview-external-minimize.md).
An error clears the old image and offers **Retry preview**. If Logilux reports that the camera is busy when opening it
or starting capture, close the other app using it and choose **Retry preview**.
Press Enter or Space when the preview control has focus to retry or stop capture.
Automatic camera modes
can make manual controls inactive. Turn the automatic mode off and its confirmed
readback unlocks manual controls; Save/Apply is not needed for this preview.

![Generated webcam preview with immediate controls](docs/images/v0.13.0/camera-live-preview.png)

Camera preview and immediate controls in 0.13.0, using generated frames and private
fixture data.

The 0.10.0 release uses a native V4L2 capture helper and
authenticated service sessions with bounded MJPEG/YUYV decoding, cancellation and
process limits. JPEG decoding warnings are reported as preview errors. The
vendored codec is linked into the app; no separate JPEG runtime needs installing.
Negotiation tries up to 16 ranked supported modes, tolerating unsupported
optional size/rate queries. Normal cleanup restores the previous capture format
and any readable, adjustable frame interval after releasing buffers. Restoration
errors are reported; forced termination, unplugging and intervals the driver
cannot expose cannot carry that guarantee. Undefined extended color fields are
ignored according to the V4L2 capability/validity contract.
Merely reading controls or reserving a session never starts
capture; the matching preview subscriber must connect first. Reserved previews
protect the service from automatic idle replacement. Native desktop acceptance
uses generated moving video, separate from physical camera/driver acceptance.
See the [preview acceptance](docs/research/2026-12-10-camera-preview-ui-acceptance.md)
and [service acceptance](docs/research/2026-12-09-camera-preview-service-acceptance.md).
A physical StreamCam restored its 15 fps baseline after Stop or a client
close. [Physical interval check](docs/research/2026-12-13-0.40.0-release-acceptance.md#physical-streamcam-preview-interval).

**Save macro** and Ctrl+S can queue one save behind an automatic device
settings read.
Discard waits for pending operations so it uses the latest saved version.
A macro is marked saved after the service confirms its content and next
revision. Failures and newer edits leave the draft open.

Logilux ships its own active-desktop-session access policy for Logitech HID and
camera controls and uinput macro playback. Solaar is not required. AppImage users
choose **Set up device access** in Gear or Settings and authenticate once;
portable user installation requests this automatically. Setup loads uinput and
refreshes device permissions where udev is running. If an AppImage upgrade asks
for device access again, use the same setup action to update the policy. Native
package upgrades do this automatically. An offline install applies
on the next desktop boot. If controls remain unavailable, reconnect the device
or sign in again; inactive/SSH sessions and application sandboxes may have
additional restrictions. Setup respects administrator policy masks and keeps
all ordinary app processes unprivileged. Its repair/status commands are
`logilux device-access setup` and `logilux device-access status`; normal onboarding
uses the installer or GUI.

In **Macros**, select or create a macro and choose **Record**. Type the
shortcut while the Logilux window has focus. Press **F11** or choose
**Finish recording** to append its keys and delays to the draft. Press
**F12** or choose **Cancel recording** to discard it. Losing focus or
reaching the 60-second limit also discards it. Use **Save macro** to keep
the draft. [Macro recording behavior](docs/research/2026-12-11-focused-macro-recording.md)

Choose **Run saved macro** and switch to the target app during the
three-second countdown. Choose **Cancel start** to cancel during the countdown.
You can start the countdown during an automatic device read. Playback cancels
if that read is still running or Logilux still has keyboard focus when the
countdown ends. Wait for the read to finish before trying again.
**Stop playback** stays available during the countdown. It stops any running
macro and clears the queued start. The `logilux macros run UUID` command starts
playback immediately and is intended for use when the target has focus.

Use **+ Text** in the macro editor to add a text step. On an X11 desktop,
text steps type using the active keyboard layout, including Shift, AltGr,
tabs and line breaks. Release modifier keys before
playback and place key releases before any **Text** step. The service checks
that the active X11 keyboard and the virtual macro keyboard agree on each
keystroke before sending input. The playback status reports the first
character that needs a different mapping.
On KDE Plasma Wayland, choose **Allow text playback** in Macros and grant
keyboard access in the desktop prompt before starting the countdown. The
session needs the KDE desktop portal and an installed Logilux desktop entry.
Logilux requests keyboard access, and KDE presents its remote-control prompt.
**Remove keyboard access** stops text playback and restores the buttons armed
for text macros. Button assignments for macros made entirely of key steps
stay armed. KDE text-only macros use the keyboard portal. Key steps and X11
text playback require `/dev/uinput`. On other Wayland desktops, use key steps.
From the CLI, use `logilux macros authorize-text`, then check for `"ready"`
with `logilux macros text-status`. Use `logilux macros revoke-text` to
remove access.
[X11 text playback verification](docs/research/2026-12-14-x11-text-macros.md) ·
[KDE Wayland playback verification](docs/research/2026-12-15-kde-wayland-text-macros.md).

To delete a macro that a saved profile references, remove its assignments and
save the affected profiles first.

For a macro that repeats while its trigger is held, choose **While held** in
the macro editor and save it.

Open **Assignments → Button macro** on a supported device. Select a button that supports temporary software reporting and a saved
macro supported by your desktop session. Choose
**Read trigger button**, then **Arm button macro**. Use **Stop macro** in the
title bar or **Restore button** in Assignments to stop and restore it. During
an automatic device read, Logilux queues the restore. If restoration fails,
choose **Retry restore** after resolving the device issue.

The same session can be started and stopped from the CLI.

```sh
logilux macros arm MACRO_UUID DEVICE_ID CONTROL_HEX
logilux macros stop
```

Find the macro and device IDs with `logilux macros list` and `logilux devices`.
Use the hexadecimal control ID shown in **Assignments**. While armed, that
button runs the saved macro in its selected repeat mode. Stop restores the
button. The service records the original settings before arming and attempts
restoration when it restarts on the same connection. It checks the mapping
before restoring. Changing or deleting the saved macro disarms it. If
restoration needs a retry, choose **Retry restore**. A receiver must report
the same paired unit before Logilux can restore its settings. While that
restore is pending, you can arm an eligible button on another device.
Stopping a macro restores its own button. A busy interface leaves time for
other pending buttons during a retry. If deleting a macro requires a restore
that still fails, its playback stops and the saved macro stays available.
Arming starts a session
without saving a binding to the profile.

Device-triggered playback also needs access to the selected HID++ interface.
Physical device acceptance and device-selected recording remain open. [Button macro verification](docs/research/2026-12-12-hidpp-hidraw-acceptance.md).

Under **Button macro**, choose a control and a saved macro
and select **Add to profile draft**. Use **Save profile** to keep the change.
Use **Remove button macro** to edit the draft or **Discard** to restore the
saved values. In **Profiles**, enable **Arm saved button macros when active**
and save again. The active profile can arm several buttons across compatible
devices. A persistent profile takes priority over the foreground app's linked
profile. The selected profile supplies the desktop fallback.

Changing the active profile stops its button playback and restores the
previous button settings. **Stop macro** restores the armed buttons and pauses
the current saved revision until the active profile or revision changes or the
service restarts. A temporarily busy device can finish restoring its button
after another profile takes over.
Imported and duplicated profiles keep their saved button choices with
automatic arming off. [Profile button macro verification](docs/research/2026-12-12-profile-button-macros.md).

Gear updates automatically when you connect or disconnect a device. Use
**Refresh** if you want to check again. Device changes wake discovery through
processed udev USB, HID and video events.
Interface bursts are coalesced (150ms settling, at most500ms delay). The regular
three-second service status refresh remains a fallback when monitoring is
unavailable or an event is missed. If the event socket fails, Logilux reconnects
in the background and refreshes the device list before accepting adjustments.
If a device connects or disconnects while an adjustment is queued, Logilux
asks you to retry after it refreshes the device list.
[Device-event recovery checks](docs/research/2026-12-13-device-action-hotplug.md#restore-the-device-event-subscription).
Supported camera, Centurion headset and HID++ controls
read automatically on connection/reconnection and refresh every30seconds while
the app is open. The selected device goes first; reads run one at a time after
pending user actions. When the PRO X 2 USB receiver confirms the headset is
offline, the device page shows its status and checks again every 30 seconds.
Power the headset on to resume automatic readings. Ordinary read failures
retry after two and five seconds before waiting for a manual **Refresh**.
If **Refresh headset** confirms the headset is offline, it resumes checking
in the background.
Manual camera, headset and HID++ refreshes queue one read when Logilux is
already reading device settings automatically.
A saved hardware Apply also queues one request behind the automatic read.
The worker checks for device changes before sending the queued request.
Read failures remain visible on the device page. Saved preferences
and unsaved drafts are retained. Automatic reads start no microphone or camera
stream and apply no settings. Catalogue-only devices without a read adapter are
not repeatedly probed.
Desktop builds require the host libudev runtime (`libudev1` on Debian/Ubuntu,
`systemd-libs` on Arch/Fedora); source builds also need its development headers.

## Profile Lua scripts

In **Profiles**, choose a profile and open **Add Lua script** or **Edit Lua
script** next to its name field. The saved source belongs to that profile. Enable **Run script when
this profile is active** and save. The script starts after the active profile
settles and receives `PROFILE_ACTIVATED` and `PROFILE_DEACTIVATED` callbacks
through `OnEvent(event, arg, family)`. The default template writes the current
event to the local script log. Imported and copied scripts start disabled.

The Lua integration supports `OutputLogMessage`, `OutputDebugMessage`,
`ClearLog`, `Sleep`, `GetRunningTime`, `PlayMacro` and `AbortMacro`. For
`PlayMacro`, use the exact unique name of an existing saved macro. The script
uses the same playback and permission checks as the Macro editor. A script
can repeat its own playing macro through a bounded queue and abort its own
playback. Leaving the profile cancels that playback and releases pressed keys.
The script does not interrupt a manually started macro. The interpreter runs
in an isolated helper with bounded source, memory, output and callback time.
Scripts can also use `PressKey`, `ReleaseKey`, `PressAndReleaseKey`,
`PressMouseButton`, `ReleaseMouseButton`, `PressAndReleaseMouseButton`,
`MoveMouseRelative` and `MoveMouseWheel` from the active profile callback.
Keyboard functions accept documented G-series key names or scan codes and
multiple keys for a shortcut. Mouse buttons use 1–5 (left, middle, right,
back, forward). Relative movement uses signed Linux pointer counts, and
positive wheel values scroll up. Direct input requires the installed
`/dev/uinput` permissions. The helper owns and releases its held inputs when
leaving the profile. Select a compatible HID++ keyboard under **Gaming-key events** to receive
numbered `G_PRESSED`, `G_RELEASED`, `M_PRESSED` and `M_RELEASED` callbacks
with the `kb` family. The selected keyboard's G/M keys route to Logilux while
the enabled profile script is active. Leaving the profile returns that routing
to the keyboard. Leave the selector on **Keyboard handles G/M keys** to keep
its current routing. The tested HID++ feature reports an acknowledgement for
routing changes and has no documented getter for the previous ownership state.
`GetMKeyState()` and `SetMKeyState(1–3)` expose the script's current M-key bank,
initially M1. The optional family is `kb` or `mouse`, with independent script
state. A physical M-key press updates the keyboard bank. Selecting a bank
requests the corresponding LED on the opted-in keyboard if it advertises
compatible M-key indicators; the reply confirms command acceptance. Selecting
an already confirmed bank clears the error from a preceding unsent selection
without another hardware write. Mouse M-bank state is script-local. Physical LED behavior and device assignment
banks remain open.
Select a compatible HID++ mouse under **Mouse-button events** to receive
`MOUSE_BUTTON_PRESSED` and `MOUSE_BUTTON_RELEASED` with the `mouse` family.
The script observes physical buttons while their saved native behavior continues.
Left, middle and right use Lua numbers 1, 2 and 3. Other buttons use their
reported physical slot number. Primary button callbacks are disabled by default;
call `EnablePrimaryMouseButtonEvents(true)` to receive them. A reported primary
press always gets its matching release. `IsMouseButtonPressed(1–5)` reads the
latest reported state of the selected mouse and buttons held by the script's
virtual mouse. It can observe a primary-button release during a running
callback even when primary events are disabled. The selected mouse begins
with an empty state until its first report. Existing callback time limits
still apply. Leaving the profile automatically stops the selected mouse's
event subscription. Physical keyboard, mouse and receiver acceptance, other
hardware state queries, absolute pointer APIs and other SDK calls remain in
development.
[Mouse-button verification](docs/research/2026-12-20-mouse-button-events.md).
[Lua scripting verification](docs/research/2026-12-20-profile-lua.md).

## Profiles, upgrades and diagnostics

When opening an upgraded app, Logilux replaces a proven older **idle** background
service automatically. Reserved microphone, playback, macro, camera and
receiver mixer operations can hold an upgrade. Unknown legacy activity also
shows **Restart service · stops active work**. The notice identifies the
older version and lists the specific work it still holds. Restart when you
are ready to end those sessions. If work starts during an automatic upgrade
and the old service refuses to stop, the development app checks its status
again to show the current work and restart action. The development app handles
earlier queued commands before issuing the restart to the service you reviewed. Gear shows
any required device access setup after the upgrade. A newer service asks you
to reopen the newer app.
The app checks both package and protocol versions before using the service.
The development service makes its socket visible after its private permissions
are set, so a connection arriving during startup can wait for it to be ready.
Interrupted upgrade transactions restore the old listener on the next launch.
AppImages launch their daemon through the original AppImage, giving it a separate
extraction lifetime. If startup times out after the replacement has opened its
socket, Logilux keeps that replacement running for the next connection attempt.
Profiles and unsaved editor drafts are retained.
If the service already belongs to the optional `logilux.service` user unit,
the installed app keeps that ownership and its enabled state during upgrade.
Open the installed build for this handoff; a different AppImage or source build
cannot take over another installation's unit.

Run `logilux --version` to check the executable you launched.
For an AppImage, pass `--version` to that file. For builds through 0.36.0, use
`logilux doctor` to check the executable version. The report also shows the
running service's build, protocol, compatibility, and reserved work.
The command uses the read-only service inspection path and keeps the current
session running.

Use `logilux --help` or put `--help` after a command such as
`logilux stop --help`. Help prints usage without contacting the service.
Supply a single `--state-dir` to target a custom state directory.

State defaults to `$XDG_STATE_HOME/logilux` or `~/.local/state/logilux`. It
must be owned by you with permissions `0700`. Use
`--state-dir /absolute/private/directory` to isolate development state. The
local service can open its socket from a nested directory even when the full
socket path exceeds Linux's Unix socket address limit. Deep paths require
access to Linux's `/proc/self/fd`.

SQLite revisions protect against stale saves. The saved-data limit is 8 MiB
total, with 1 MiB per macro and 1 MiB plus one schema byte per profile. Rejected
saves preserve previous data.

The current development source uses database and profile schema 18 and service protocol 70. Protocol 70 adds the verified onboard control mode to the read response for current-slot writes. Protocol 69 adds the legacy scalar DPI and report interval settings. Protocol 68 adds guarded onboard directory enable and disable operations. Protocol 67 adds stored profile names and distinguishes an unset bunny-hopping timeout from Off and unknown values. Protocol 66 introduced the stored bunny-hopping timeout. Protocol 65 adds combined stored sensitivity and button edits. Protocol 62 adds preview resolution selection, protocol 63 adds exact preview frame rates, and protocol 64 adds verified onboard user profile selection. Schema 12 stores independent RGB zone settings, schema 13 stores optional profile Lua scripts, schema 14 stores the selected gaming keyboard and schema 15 stores the selected mouse and schema 16 stores independent surround speaker levels and schema 17 stores the selected surround room and schema 18 stores stereo presentation. Protocol 60 adds model-specific modern receiver pairing choices and progress. Protocol 61 extends selected-model approvals and verification to legacy receivers. Protocol 58 identifies the live receiver pairing mode, and protocol 59 adds the guarded onboard G-SHIFT write request and response. Protocol 57 includes live stereo presentation, live surround room selection and speaker levels, as well as driver-reported wheel base and motor firmware versions, racing accessory mode and actuation, direct-drive pedal response curves, driver-supported RS50 custom RGB slot editing, wheel lighting brightness and effects, direct-drive combined pedal mode and centre calibration, the native RS50 paired onboard filter, range and tuning, brake force, direct-drive wheel profile renaming and selection, and both hardware callback statuses. Reopen Logilux after upgrading to replace the older service. Normal requests and replies identify the package version. Profile writes require matching builds. Read-only service inspection and idle shutdown use a separate bootstrap boundary. The app can read and import profile schemas 1–18. Imported scripts start disabled. Back up the entire stopped state directory before upgrading if you need to return to an earlier build. Export profiles from earlier prototypes and import them into Logilux. An earlier prototype service can be stopped explicitly with `logilux stop --state-dir /path/to/its/state`.

```sh
logilux --help
logilux --version
logilux devices
logilux doctor
logilux probe
logilux firmware DEVICE_ID
logilux firmware-updates DEVICE_ID
logilux onboard-profiles DEVICE_ID > onboard-backup.json
logilux pairing-receiver RECEIVER_ID
logilux pairing-slot RECEIVER_ID SLOT
logilux pairing-slots RECEIVER_ID
logilux pairing-start RECEIVER_ID MODEL_ID --confirm
logilux camera DEVICE_ID
logilux profiles create Desktop
logilux profiles list
logilux profiles duplicate UUID "Game copy"
logilux profiles persistent UUID
logilux profiles persistent none
logilux profiles export UUID > profile.json
logilux profiles import profile.json
logilux macros list
logilux macros run UUID
logilux macros stop
logilux stop
```

`logilux probe` reads the only supported endpoint when one is present. If
several endpoints support probing, pass the exact ID from `logilux devices`.
For a device connected through a receiver, run `logilux probe RECEIVER_ID`
and use the paired device's returned ID for `logilux onboard-profiles`.

For a USB receiver that advertises LIGHTSPEED pairing (HID++ `0x1894`), use its
ID from `logilux devices`. Run `logilux pairing-receiver RECEIVER_ID` for JSON
containing the feature version, capability byte, receiver information bytes
and reported pairing capacity (`pairing_slots`, null when unspecified). The
Device page displays the same capacity after an automatic HID++ receiver
read and lists pairing records for responding HID++ endpoints from the same
read. When the receiver also advertises notifications (`0x1895`), the read
requests arrival announcements and verifies the stored records for additional
slots, including announced sleeping devices. For an announced slot beyond
address 6, the normal receiver read also probes the child at its reported
address and verifies its stable unit identity before adding it to Gear.
**Refresh pairings** independently
checks the receiver and pings its child addresses without reading their
settings. The Device page also reads the complete name and two information
records for the observed slots. Eligible slots offer **Unpair** and require
**Confirm unpair**. Logilux rereads the identity on the same connection
before sending a single slot-specific command. It reports the receiver's
acknowledgement and the available follow-up observations. Refresh before
retrying an uncertain removal.

For the modern protocol, when the observed inventory is empty and the receiver
reports a capacity, **Pair a device** offers candidate models using the
receiver family, device role and declared receiver restrictions. The G305
and G613 have model-specific receiver USB IDs. Receivers whose descriptors
require the 2 kHz wireless capability offer only candidates declaring that
capability. POWERPLAY's embedded receiver accepts eligible LS1 and LS2 mice
whose definitions explicitly declare charging-pad compatibility. For that
receiver, disconnect the mouse's original receiver before starting pairing,
as described in the [POWERPLAY pairing instructions](https://support.logi.com/hc/en-001/articles/360023352113-Pairing-POWERPLAY-charging-system-with-a-compatible-gaming-mouse).
Confirm
that the receiver is compatible with the selected model. A sleeping,
unobserved device may already occupy the receiver and can be replaced. On
eligible LS2 keyboard receivers with one observed keyboard and capacity for
two devices, **Pair a second device** offers the known LS2 mouse candidates
using the recovered native family and role checks.
[Compatibility evidence](docs/research/2026-12-21-modern-lightspeed-receiver-info.md#complete-plaintext-and-decoded-pairing-descriptors).
Choose the model, select **Start pairing**, and perform the displayed physical
action when the pairing window opens. Logilux waits up to 20 seconds, or use
**Cancel pairing** to close the window earlier. The service requests a
confirmed close and reads the observed inventory again. It reports success
when the selected model's wireless PID and device type appear in a new slot
and the previously observed identities agree. Refresh after an uncertain
operation. The desktop and terminal use the same pairing service. Physical
acceptance, the complete compatibility matrix and stored-slot enumeration
remain open.
Use `logilux pairing-slot RECEIVER_ID SLOT` with a decimal slot to read the
name, wireless product ID, reported device type and raw information records
for one paired slot. Both commands work without the
background service. For a supported register-based LIGHTSPEED receiver,
`logilux pairing-slots RECEIVER_ID` lists the reported slots with their wireless
product IDs, device types and available names. Use the same `logilux devices`
lookup for its ID.

Use `logilux pairing-start RECEIVER_ID MODEL_ID --confirm` to pair a
compatible model through the background service. An omitted or unavailable model
ID displays the offered model IDs and names. The verified empty legacy receiver
flow also accepts `logilux pairing-start RECEIVER_ID --confirm` when its
catalogue has no matching model descriptors. For POWERPLAY, disconnect the
mouse's original receiver before starting pairing. Wait for the open-window
prompt and follow its activation instruction. Press **Ctrl+C** to cancel and
wait for the service to close the window. Success returns the new slot as JSON
after the service independently verifies the pairing result. Modern pairing
reports a newly observed matching slot. Legacy pairing verifies the stored
slot of an initially empty receiver. The terminal prints the service's failure
reason and exits unsuccessfully if the selected device could not be verified.
Refresh the receiver inventory after an uncertain result.
The same flow is available under **Device → Pair a device** after the slots
have loaded.
Choose **Start pairing**, wait for the open-window message, then put the device
in pairing mode. Use **Cancel pairing** on the Device page or **Stop pairing**
in the title bar. To remove a pairing, select **Unpair**
beside the intended slot and choose **Confirm unpair**. The device disconnects.
If an automatic device read is already running, the Device page shows
which action is queued and starts it after that read. New automatic reads
wait during confirmation and active pairing.
Logilux shows the remaining slots after it verifies the result, including
any extended identities it read before removal. If verification fails, use
**Refresh pairings** to see the receiver’s current state. Slots without a
usable device identity are read-only. Adding a device to an occupied legacy receiver and physical receiver acceptance remain open.
[LIGHTSPEED pairing reference](docs/research/2026-12-12-lightspeed-pairing-reference.md)

Use the camera ID from `logilux devices` to read that camera's controls.
You can omit the ID when a single camera is detected. The camera command
opens the selected device read-only and runs without the background service.

For a direct Logitech USB device, **Device → Check for updates** shows the
versions offered by the system’s `fwupd` service. The development build also
checks cameras and audio devices discovered without HID. If fwupd’s matching
device or installed version changes during the lookup, run **Check for updates**
again to get the current list. The button shows
**Checking…** while fwupd responds. The rest of the app stays available,
including Stop for running macros. The CLI equivalent is
`logilux firmware-updates DEVICE_ID`.

In the development build, **Device → Check for updates** offers an install
button when fwupd supplies a supported upgrade for a direct Logitech USB
device. Review the installed and target versions and choose **Confirm firmware
update**. You can open the review during an automatic device read. That read
finishes before confirmation becomes available, and new automatic reads wait
while the confirmation is visible.
Keep the device connected and follow any system prompts. Logilux
shows the operation in the title bar and verifies the installed version after
updating. If fwupd stages the upgrade or the device reconnects, run **Check for
updates** again after any requested restart or reconnect. If fwupd requires
manual update mode, Logilux shows its instructions. If Logilux loses the
installation reply, it keeps device work paused until the original fwupd
process exits. Keep the device connected and check the installed version before
trying again.

The CLI also installs a selected upgrade. Use the installed and target versions from the check.
For example, `logilux firmware-install DEVICE_ID 1.0 2.0 --confirm` asks the
system firmware service to install 2.0 from 1.0. Stop active Logilux sessions
first. The CLI reserves the device service during installation. Keep the
USB device connected and follow any prompts from the system. If the device
reconnects or fwupd stages the upgrade, check the installed version again.
Physical firmware installation and recovery still require hardware acceptance.
[Identification and acceptance](docs/research/2026-12-11-firmware-inventory.md#linux-update-discovery)

Discovery and live reads do not apply settings. Reading a headset still needs hidraw write access to transmit getter requests.

To uninstall a portable user installation, close the GUI, run `logilux stop`,
disable `logilux.service` if you enabled it, then run
`sh scripts/install-user.sh --uninstall`. This removes the installer’s audio
component and environment link and preserves user data and shared portable
device-access policy.

Native package removal removes its device-access files and stops its ownership
socket. The shared uinput module stays loaded. A USB device can keep its current
access permissions until it is reconnected. [Native device-access verification](docs/research/2026-12-16-device-access-live-seat.md).

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md) for development, device reports and fixture provenance. The ongoing [1.0 readiness loop](docs/1.0-readiness.md) improves existing behavior and tracks the remaining acceptance gates. Start with the [support matrix](docs/parity.md) and [roadmap](docs/superpowers/plans/2026-12-07-full-parity-next.md).

```sh
cargo test --locked --all-features
cargo clippy --locked --all-targets --all-features -- -D warnings
cargo fmt --all --check
cargo test --release --locked --test highpass --test native_limiter --test native_gating
```

Three additional PipeWire tests are opt-in and use synthetic sources only. No vendor executable, installer, UI bundle, encrypted depot, private research workspace or vendor artwork is distributed. Numerical preset/measurement data includes provenance. GPL-3.0-or-later; see [LICENSE](LICENSE) and [third-party notices](THIRD_PARTY_NOTICES.md).

Gear checks the installed policy on **Refresh**. Gear and Settings also
recheck when you return to them or refocus Logilux. Settings offers
**Repair device access** to reapply an installed policy after deferred
activation, with explicit administrator authentication. If systemd
cannot reload its units, start the HID++ ownership socket, or restart
the running ownership service, setup names that step in its warning.
