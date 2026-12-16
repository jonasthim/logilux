# Logilux feature ledger

User target: a full Linux G HUB equivalent, implemented in Rust. This ledger records the current increment without declaring that target complete. Vendor reference: public Windows G HUB2026.8.1032159, build894860. A Windows 11 reference VM now runs G HUB2026.8; its installed app.asar matches the previously analyzed artifact by SHA-256. Guest Additions7.2.22 and resolution changes are verified. The PRO X2 receiver was temporarily passed through with explicit authorization: G HUB recognized it, microphone controls were inspected, Blue VO!CE was restored off, and the receiver returned to Linux.

The public 0.62.0 release passed six package targets and checks of all nine
public files. Its AppImage passed FUSE cleanup and resize on X11 and Wayland.
The stable packages also passed a private microphone upgrade on stock
PipeWire 1.6.2 and live-control checks on a physical StreamCam.
[0.62.0 release acceptance](research/2026-12-16-0.62.0-release-acceptance.md).

The combined-branch rehearsal covered ten additional native desktop runs
and direct playback and microphone upgrade checks. The GitHub preview
also read the powered PRO X 2 controls and firmware.
[0.62.0 combined rehearsal](research/2026-12-16-0.62.0-combined-rehearsal.md).

The Arch release workflow exercises application profiles with the installed
executable and a private KWin Wayland desktop. A locally built 0.63.0 recipe
passed executable and Steam profile selection, persistent override, fallback
and service and compositor restart. The test uses generated clients.
[Package check](releases/README.md#creating-a-release).

| Feature | Implementation | Evidence / remaining work |
|---|---|---|
| Audio stack compatibility | Published 0.9.0; generated audio on two stacks, packages on four distributions | Native playback, capture and virtual microphone are integrated; live publication adapts to forced server quanta within 64KiB. The virtual microphone uses low automatic routing priority and stays selectable by name. Ten helper and seventeen application cases pass on current PipeWire and Ubuntu 22.04, including measured PCM, stable Restart, failure/Stop and exact legacy recovery. Corrected package CI and public-file verification pass; the published app/helper bytes equal the accepted packaged pair. Physical acceptance remains open. [Audio evidence](research/2026-12-09-native-voice-source-integration-acceptance.md), [release acceptance](research/2026-12-09-0.9.0-release-acceptance.md) |
| Headphones / playback EQ | Published 0.14.0; automatic compatible output selection | Playback/Onboard modes, fixed-frequency draggable graph, shared original presets, explicit output and saved-revision Start/Update/Stop. Eight App/layout tests and 85-command X11/Wayland lifecycle flows verify persistence, failures/retry and Stop during startup; separate mode flows have no mutations. All four public-AppImage flows pass. Private playback tests verify the same sink, stream and working EQ updates across a 48→32→48 kHz graph change. Bands at or above half the current rate keep their settings. A private PipeWire test delays two independent virtual-output checks and verifies that the same helper and export keep processing. Consecutive timeouts still stop playback EQ. Physical output and complete vendor DSP equivalence remain open. [UI acceptance](research/2026-12-09-headphones-ui-acceptance.md), [release acceptance](research/2026-12-09-0.9.0-release-acceptance.md) The public 0.41.0 AppImage passed generated stereo playback on the original output during gain and clock-rate changes. A separate private WirePlumber restart removed the old EQ lease while preserving the original sink and an independent effect. [0.41.0 playback verification](research/2026-12-14-0.41.0-release-acceptance.md#playback-eq-on-the-original-output). When the playback route stops after an error, the development app retains the cause and enables Start once cleanup finishes. Stop remains available when cleanup is pending. Direct stereo EQ verifies detachment on a running output even when the headset starts suspended. [Playback retry verification](research/2026-12-15-playback-eq-retry.md). |
| Playback export format | Candidate verifies the observed virtual sink before streaming | The selected physical output retains its independent identity and layout checks. Playback also requires the owned virtual export to report ordered FL/FR and 48 kHz float32 input during startup and revalidation. Same-identity reversed channels, auxiliary channels, rate, count and format changes fail closed. Stereo and surround exports use a native monitor and low automatic routing priority. The same monitor path preserves both stereo channels on older PipeWire. Recovery matches exact module arguments from owned monitor or previous pipe-sink records. The development build gives a briefly inherited state lock up to 100 ms to clear within the five-second cleanup deadline. |
| Effects through the original system audio selection | Stereo EQ and microphone processing tested with native and portable setup | The published 0.46.0 AppImage passed all four character voices and Off in Dilla at 48 and 96 kHz on the original input and output. [Dilla acceptance](research/2026-12-15-0.46.0-release-acceptance.md#dilla-on-the-regular-microphone-and-playback-output). The service starts, updates and stops effects on the original sink or compatible source. The development build keeps the original microphone on PipeWire 1.6.0–1.6.8 when the loaded component supports DSP readback. A stock 1.6.2 session verified the same recorder through a live update, a WirePlumber restart and Stop. A separate run verified virtual fallback with the previously released DSP. [Older PipeWire compatibility](research/2026-12-16-pipewire-microphone-readback.md#selecting-the-regular-input-on-older-servers). In the development build, direct microphone processing supports 16, 22.05, 24, 32, 44.1, 48, 88.2, 96, 176.4, and 192 kHz graphs. Private PipeWire checks preserve the original input and recorder through graph rate changes. Guarded native captures verify that the reference accepts the four newly supported rates. The aligned 88.2 kHz stereo comparison measures conversion differences and larger errors with the full preset. The development stereo converter lowers callback CPU time and reproduces the previous PCM on the measured inputs. The upper-passband update retains more of a 20 kHz test tone at 88.2, 96, 176.4 and 192 kHz. It measures conversion and full-preset differences separately. [High-rate passband evidence](research/2026-12-15-microphone-source-rates.md#upper-passband-on-fast-graphs). [Callback evidence](research/2026-12-15-microphone-source-rates.md#stereo-conversion-callback-cost). [88.2 kHz evidence](research/2026-12-15-microphone-source-rates.md#882-khz-graphs). The development microphone setup stream recycles its buffers on the PipeWire audio thread while the helper verifies the route. Private 176.4 and 192 kHz tests with delayed control polling verified zero setup-stream errors. The retained recorder stayed connected through Stop in the 192 kHz test. [Setup-stream evidence](research/2026-12-13-direct-microphone-activity.md#setup-buffers-during-a-slow-control-check). The ALSA measurement generates test tones at the live graph clock and passed the original amplitude checks at all six tested rates. [Stimulus evidence](research/2026-12-15-microphone-source-rates.md#alsa-measurement-stimulus). Brief graph failures retry on the same input with the last verified settings. Stop cancels recovery. Generated capture confirms Blue VO!CE limiter gain changes while the same recorder stays connected. Private helper and WirePlumber restarts remove old graphs and preserve the device list and defaults. The archive installer and AppImage Settings stage the audio component for the next systemd user session and retain native package precedence. AppImage Settings keeps the precedence warning visible after updating staged files when a different native policy is present. When staged files match and there is no conflicting native policy, Settings offers a confirmed user configuration reload and restarts PipeWire, WirePlumber and the running PulseAudio compatibility service. A disposable Arch guest with an emulated ALSA input verified that the staged AppImage DSP processed the regular microphone and restored its dry signal on Stop. [AppImage reload verification](research/2026-12-15-restart-audio-session.md#reload-the-appimage-setup). Virtual routes cover older stacks, incompatible inputs and surround. The title bar identifies a running virtual microphone. The Headphones page distinguishes stereo fallback caused by an unavailable component from ordinary fallback. Private tests verify the 44.1 kHz direct route, stereo channel preservation and all four character voices through the ALSA PipeWire PCM. Direct stereo links the gate, compressor and limiter based on isolated reference measurements at both rates. High-pass, EQ and noise reduction keep independent channel state. The development de-popper and de-esser share gain across both channels and keep separate filter histories. [All 12 stereo preset comparisons](research/2026-12-15-linked-stereo-band-cleanup.md). Direct stereo requires a loaded WirePlumber component that advertises stereo support. [Stereo dynamics verification](research/2026-12-13-linked-stereo-microphone.md). The development build verifies the running graph clock and an active recording link and checks the configured clock between recordings. Private tests cover an allowed-rate switch without a forced clock. It supports a 96 kHz PipeWire graph and retries a lost effects graph on the same source with the last verified settings. Activity unknown leaves Stop available. [Graph recovery verification](research/2026-12-13-microphone-graph-recovery.md). Private PulseAudio and ALSA clients verify the wait, capture and close transitions without changing endpoints. The direct meter reads the processed signal from its existing graph. The development Microphone page refreshes its activity and level every 250 ms while visible and running. Native fixtures verify changing levels and that polling ends away from the page and after Stop. A private retained recording compares this status with captured samples, including a live limiter change. Physical meter verification remains open. [Direct microphone level verification](research/2026-12-15-direct-microphone-level.md). [Direct activity verification](research/2026-12-13-direct-microphone-activity.md). [Capture format verification](research/2026-12-13-microphone-capture-formats.md). [In-place processor evidence](research/2026-12-11-in-place-audio-processor.md) A private WirePlumber restart exercises the direct stereo service's recovery of the last applied curve on the same output. [Stereo EQ recovery](research/2026-12-11-in-place-audio-processor.md#recover-after-a-wireplumber-restart). The exact 0.59.0 preview Debian package passed all four Dilla characters and Off on stock PipeWire 1.6.2. A separate session recovered Robot after WirePlumber restarted and restored the dry signal on Stop. [Dilla on PipeWire 1.6.2](research/2026-12-16-dilla-stock-pipewire.md). |
| Binaural headset surround | Published in 0.23.0 on the regular headset output for compatible playing streams | Private service tests verify explicit 5.1 and 7.1 playback, live EQ on the existing output, and preservation of the last verified curve when the stream moves. The development policy accepts both 5.1 surround channel maps. A private Wine client verified explicit side-channel 5.1 and 7.1 PCM on the original output and channel discovery on the Logilux export. [Wine verification](research/2026-12-11-spatial-playback-integration.md#windows-audio-client-under-wine). The development renderer adapts to 44.1, 48, 88.2, 96, 176.4 and 192 kHz graph rates. A live 7.1 check switches among those rates with the same stream and verifies reattachment and the last confirmed gain. Generated 5.1 and 7.1 tests also verify directional output and EQ changes when opening on the two faster clocks. [Graph rate verification](research/2026-12-11-spatial-playback-integration.md#direct-surround-at-1764-and-192-khz). The development build reports when the direct route is waiting for a compatible stream and verifies reattachment before showing EQ as active again. Private 5.1 and 7.1 tests restart WirePlumber over the same PipeWire server and measure the last applied gains on the original stream and output. The multichannel export remains available for applications that need to discover a surround device. The development desktop can start direct surround before a matching player opens, and **Use Logilux Headphones** selects the export explicitly. [Idle-start verification](research/2026-12-11-spatial-playback-integration.md#start-before-opening-a-player). A replaced headset output ends the old route both while waiting and during playback. Private tests verify release, reject the old serial and start on the replacement only when requested. [Reconnect verification](research/2026-12-11-spatial-playback-integration.md#reconnect-the-headset-during-direct-surround). Private PipeWire 0.3.48, 1.6.2 and 1.6.12 sessions at a forced 2,048-frame quantum verified export orientation, saved-format enforcement and cleanup. Physical listening, game routing and vendor equivalence remain open. [Integration evidence](research/2026-12-11-spatial-playback-integration.md#surround-on-the-existing-headset-output) · [Published release verification](research/2026-12-11-0.23.0-release-acceptance.md) |
| Native Linux desktop | Implemented; system clipboard verified on X11 and private Weston Wayland | Rust egui/eframe; actual native Wayland protocol/frame/render, UTF-8 copy/paste and external profile import verified through an isolated compositor. Tests cover the hidden startup paint and one-time X11 recovery. A private window manager ignores the first map request and verifies that the retry makes Gear visible while an iconic window stays hidden. Native startup and resize passed on X11 and Weston Wayland. KWin/GNOME/GPU acceptance remains separate; see the [reference baseline](research/2026-12-08-wayland-acceptance.md) |
| Local device service | Implemented | Private directory/socket, peer credentials, instance lock, bounded IPC, signal shutdown; real socket tests The development service answers a complete request while other connections finish sending requests or reading large replies. Time limits bound both unfinished reads and writes. |
| Device discovery | Implemented | Independent sysfs HID/USB-video discovery and physical composite deduplication; synthetic video-only BRIO046d:086b, location-plus-serial IDs and duplicate-serial hot-plug stability; pre-0.8.3 camera IDs change; actual PRO X2/StreamCam detected, BRIO Gear discovery confirmed on CachyOS after restarting a replaced daemon. CLI camera reads use the exact camera ID or require a single detected camera. The Image controls pane reports read failures while the preview continues. Reconnecting clears the previous connection's error even when its first read failed. Physical BRIO control and capture acceptance remain open. |
| Linux firmware updates | Explicit check and installation via fwupd for a direct Logitech USB device | The Device page and CLI require one matching USB unit and one exact fwupd model match. The offer is bound to the checked device and cabinet checksum. The service revalidates the connection and release, asks fwupd to authorize installation, and verifies the installed version on the same USB connection before and after readback. The app shows manual update-mode instructions. A lost reply keeps the operation reserved until the original fwupd process exits. Private HTTPS and D-Bus tests cover stale offers, status during an update and readback. The actual service also installed a signed update on fwupd’s simulated camera using a private remote. The X11 and Wayland fixtures open the review during a held automatic read, verify installation waits until the read finishes and the user confirms, and exercise staged completion. Physical installation, recovery and availability on additional models remain open. [Discovery evidence](research/2026-12-11-firmware-inventory.md#linux-update-discovery) · [Installation evidence](research/2026-12-11-firmware-inventory.md#install-one-fwupd-upgrade). |
| Device access setup | Published in0.8.4; private-filesystem/container/native UI/distro/download checks pass | Own active-seat udev policy and uinput module setup; native hooks and portable admin helper share effective precedence, preserve administrator overrides and defer offline/chroot activation. Actual AppImage root-owned private extraction and foreground-PTY auth regressions pass. Explicit asynchronous GUI action; no Solaar dependency, root daemon, world write or manual-command onboarding. Published 0.42.0 includes a systemd socket and an unprivileged listener for tracked HID++ commands. It validates the caller UID and an open hidraw descriptor before recording connection ownership in a private runtime directory. A booted Arch guest verified installer activation and active-seat transfers with generated HID and BRIO devices. Arch granted camera access before installation and after removal. The HID node retained its ACL until reconnection. Physical active-seat acceptance remains open. [Live seat verification](research/2026-12-16-device-access-live-seat.md). Gear and Settings recheck the effective files on return, and Gear Refresh rechecks on demand. A stale setup button checks the current files before opening authentication. |
| Device catalogue | Partial | 150 normalized models with searchable classification and capability data. Search accepts the displayed device type and product aliases recorded in the catalogue. Results use the available window height, and model details scroll independently. Tab and Shift+Tab reveal focused model rows. Enter opens the focused model. Native X11 and Wayland fixtures cover the 940 × 640 layout. Shared USB IDs require more evidence to assign a model. Generated sysfs cases distinguish the PRO Racing Wheel and RS50 base by product name, including the Xbox RS50 in PC mode. See each connected device page for working controls. [Shared ID evidence](research/2026-12-11-shared-usb-model-identity.md) |
| USB audio discovery | Implemented | Recognised catalogue microphones, headsets and speakers can appear through an ALSA card with suitable PCM streams. Linux USB ancestry binds available software audio routes to the device. Generated card, reconnect and desktop cases verify this path. Physical acceptance with an audio-only catalogue device remains open. [USB audio evidence](research/2026-12-11-usb-audio-discovery.md) |
| Profile CRUD and selection | Implemented | Save edited copy preserves current edits under a fresh identity, including after conflicts. Ordinary and copy saves require matching content and the next revision; older acknowledgements cannot rewind newer editor content. Discard and switch and Discard and close accept a click during an automatic device read in the candidate. The dock, Ctrl+S, disconnected-device card and Save and switch queue one save behind an automatic read. Synthetic X11 and Wayland checks verify saved EQ values and reject repeated inputs during a held camera read. SQLite transactions and revisions, empty first launch, reopen, restart, manual activation and a draft-preserving editor switch dialog are covered. |
| Profile import/export | Implemented, including offline draft recovery | Local draft-copy JSON uses a fresh identity and the 1 MiB import bound. Schema 8 accepts schemas 1–7 on import and protects saved wheel ranges and automatic range activation against older writers. Imported and copied profiles start with automatic device changes off. Duplicate IDs are rejected, and storage is bounded to 1 MiB per object and 8 MiB total |
| Application profiles / persistent override | Partial | X11, KDE Plasma 6 Wayland and supported GNOME Wayland versions select profiles by the foreground executable or Steam App ID. KWin observations retain their original process directory until focus changes. [Process identity verification](research/2026-12-11-steam-profile-links.md#keeping-a-kwin-focus-observation-tied-to-one-process). The GNOME Shell extension is installed and enabled per user. Opted-in links follow HID++ mouse and keyboard settings, same-format running playback EQ, running microphone processing and reversible saved camera settings. The persistent profile takes priority. The published 0.59.0 build selected distinct App IDs for two generated Windows windows running through Proton on X11 and GE-Proton on native KWin Wayland. Steam-client launches, physical device acceptance, other compositors and launchers, changing playback format and physical camera profile transitions remain open. [Proton process acceptance](research/2026-12-11-steam-profile-links.md#proton-windows-processes-on-private-x11-and-wayland-desktops). [Profile evidence](research/2026-12-11-steam-profile-links.md), [GNOME evidence](research/2026-12-11-gnome-foreground.md), [HID++ evidence](research/2026-12-11-hidpp-profile-apply.md), [Playback evidence](research/2026-12-11-profile-playback-eq.md), [Microphone evidence](research/2026-12-11-profile-microphone.md) |
| PRO X2 battery | Hardware read verified | Native Rust getter succeeded on 046d:0af7. The development build binds the cached battery to the receiver connection and drops the stale value on reconnect. A read-only check on the physical headset succeeded with the new receiver access. [Receiver connection checks](research/2026-12-13-pro-x2-connection-verification.md) |
| PRO X2 sidetone / sleep | Implemented; scoped user readback success | Version-aware read/modify/write with parameter readback. The development build revalidates the receiver around the HID command lock and drops a result from a changed connection. Synthetic tests cover lock timeout and same-path replacement. User Apply report confirms both readbacks; broader physical/acoustic acceptance remains open and automated QA sends no physical writes |
| PRO X2 receiver microphone gain / capture mute | Implemented through the Linux USB mixer | Physical readback matched ALSA. Generated driver and desktop fixtures cover explicit writes, reconnect identity, stale values and readback. A held background camera read queues one receiver gain adjustment on X11 and Wayland. The desktop invalidates old replies and suppresses queued edits during reconnect. Physical write and headset boom-mute behavior remain open. [Receiver mixer verification](research/2026-12-11-headset-microphone-mixer.md) |
| Automatic microphone input selection | Implemented for one compatible input associated with a USB headset or microphone | The service checks the USB association and PipeWire object serial before capture. While processing is active, Restart and retries resolve the current input for the same USB device. A missing or ambiguous association requires an explicit choice. The physical PRO X 2 receiver was distinguished from the StreamCam and monitor sources with read-only inventory. The candidate also verified direct policy eligibility for the physical PRO X 2 AUX0 input. Physical speech capture remains open. [PRO X 2 probe](research/2026-12-13-gnome-resize-and-pro-x2-routing.md#physical-pro-x-2-eligibility). [Input verification](research/2026-12-11-associated-microphone-input.md) |
| PRO X2 five-band onboard EQ | Published 0.14.1 aligns the live read selector with G HUB. | The pinned agent binds normal EQ to read selector 0x80 and write selector 0x00. Both getter selectors returned the same current bands. A physical live 80 Hz gain change and exact restore passed. The earlier Flat preset case and acoustic response remain open. [Transaction evidence](research/2026-12-11-pro-x2-eq-transactions.md) |
| PRO X2 receiver rejection | Published 0.14.1 checks receiver status after a bridge rejection | Captured bridge rejection and offline status, connected/short/unanswered fixture replies, and a live application getter after the headset came online. A zero connected count confirms the headset is offline. The development desktop clears the previous live controls and retries every 30 seconds while that USB receiver stays connected. A physical receiver reported this condition through the service. Synthetic checks cover a disconnect during optional control reads, a manual refresh that rearms polling, and automatic recovery on the same connection. An unclear status preserves the original error. [Protocol evidence](research/2026-12-11-pro-x2-eq-transactions.md) |
| Other headset adapters | Partial | Generic HID++2 battery/lighting where advertised; other headset controls and physical acceptance remain |
| StreamCam image controls | Implemented; scoped user physical confirmation | Native V4L2 with kernel ranges, menu holes and inactive flags respected. The published 0.52.0 AppImage read 17 physical controls. [Packaged readback](research/2026-12-15-0.52.0-release-acceptance.md#physical-device-discovery-and-camera-controls). User reports 0.12.1 preview/Apply work and confirms immediate slider changes plus Discard restoration on 0.13.0. [Scoped report](research/2026-12-10-camera-footer-stability.md). The 0.62.0 package preview read 18 controls on the physical camera. Stabilization and brightness changes kept the same 720p preview, and Stop restored the original driver format. Other control and driver combinations remain open. [Physical live controls](research/2026-12-16-streamcam-live-physical.md). |
| BRIO field of view | Published in 0.24.0, physical verification pending | Eligible BRIO cameras expose 65°, 78°, and 90° under Image when the driver confirms the extension. Live edits and saved settings use the existing camera write and readback path. [BRIO field of view verification](research/2026-12-11-brio-field-of-view.md) · [Published release verification](research/2026-12-12-0.24.0-release-acceptance.md) |
| Hotplug and automatic reads | Published in0.8.4; worker/model/downloaded native synthetic checks pass | Processed udev USB/HID/video wake discovery; supported getters read on connect/reconnect and30s freshness, selected first, one flight,2s/5s retries then manual. Connection epochs reject old replies; receiver enrichment/manual reads coalesce. A lost udev subscription invalidates the current readings, continues periodic discovery and retries subscription. Device adjustments wait for the recovery snapshot. [Event recovery](research/2026-12-13-device-action-hotplug.md#restore-the-device-event-subscription).15-command camera/headset/HID++/unsupported/draft/reconnect X11/Wayland flows. Physical acceptance remains pending. An installed Arch desktop discovered and reread the generated BRIO on reconnect. Unplug released preview and Start reopened it after reconnect. [Installed camera reconnect](research/2026-12-16-camera-package-reconnect.md). |
| Native window resizing | Fractional startup correction published in 0.25.1 | Eight edge/corner directions, max/fullscreen suppression, 940×640 minimum and adjacent buttons. Openbox/X11 and Weston Wayland pass the seven existing checks. KWin Wayland passes the resize and title-bar checks at 100% and 125%. Private GNOME 46 and 50 Wayland sessions also passed at 100% and 125%. Mixed-scale monitors and physical input remain open. [GNOME checks](research/2026-12-13-gnome-resize-and-pro-x2-routing.md#gnome-wayland-resizing). [Published AppImage verification](research/2026-12-12-0.25.1-release-acceptance.md) |
| Service upgrades | Published in0.8.4; private process/manager/downloaded AppImage verified | Package/IPC checks before mutation; automatic older-idle replacement, atomic idle shutdown and quiesced legacy7 checks; active/unknown explicit Restart, newer service preserved, concurrent launch/SIGKILL recovery/reviewed-peer checks. Connect/write/read share a deadline. The upgrade screen identifies the older version and its specific reservations. CLI diagnostics identify the running build, protocol and idle state through read-only service inspection. The development CLI also reports the executable version before state initialization. Device access setup returns after the service handoff. Actual enabled user-unit handoff and published0.8.3→0.8.4 AppImage upgrades pass. Private PipeWire sessions retained the recording through the published 0.35.0 to 0.36.0 upgrade (IPC 24) and the published 0.41.0 AppImage to local 0.42.0 preview (IPC 25 to 26). Both used generated audio. A private 0.27.0-to-0.43.0 upgrade retains profile settings. With the current policy it resumed processing on the regular microphone. With the older loaded policy it processed on the virtual input and left the regular recorder dry. [Older audio upgrade](research/2026-12-14-0.27-to-0.43-audio-upgrade.md). An Arch package upgrade from 0.27.0 to 0.44.0 replaced the idle daemon and preserved the profile. A generated recording kept its original source through the busy service handoff and resumed direct processing after WirePlumber reloaded. [0.44.0 acceptance](research/2026-12-14-0.44.0-release-acceptance.md). Physical microphone and call verification remains open. [Microphone upgrade evidence](progress.md#verify-microphone-upgrades-across-service-protocol-versions). The development service publishes its socket atomically after setting its private permissions. A same-protocol upgrade test verifies the publication event, mode and recovery of a staged socket from an interrupted startup. A restart regression verifies that a duplicate inherited lock descriptor cannot stall a replacement after shutdown. The development desktop queues an explicit restart with its inspected service peer. Worker tests cover the initial status read and earlier queued work ahead of that restart. A native CLI regression holds the previous service lock after its socket disappears and verifies that the next request starts only after release. The active upgrade test replaces the installed executables while the older daemon and synthetic recorder stay live through the initial upgrade refusal. [Installed-path acceptance](research/2026-12-15-release-upgrade-ci.md#replace-the-installed-executable-during-an-active-recording). |
| Device read recovery | Rust model/desktop and synthetic X11/Wayland boundaries verified | Empty camera replies replace old controls; failed reads/observed reconnects retire cached values and proof without losing saved preferences or drafts. Wrong-target/duplicate replies are rejected before observation; mismatched Apply reports keep pending settings. [Acceptance](research/2026-12-08-device-read-status-acceptance.md) Image identifies controls with unreadable current values. Camera defaults skip those controls and modes that could overwrite an unreadable manual baseline. The service enforces the same rule for reversible edits, and the verified badge requires at least one current value. |
| Foreground camera settings | Implemented, synthetic service and desktop acceptance | Applies an opted-in linked profile after focus settles, restores verified values on the same connection and yields to Image edits until Save or Discard. An interrupted restore retains ownership and uses a fresh read before retrying. USB attachment and same-port re-enumeration rearm the active linked profile on a fresh baseline. Before changing an automatic mode, the foreground path checks that a manual value is readable and stable at both preparation and write time. Capture stays open. Linked profile Apply and restore recheck a dependent control’s mode before writing. A manual baseline change after preparation stops the affected mode and dependent writes while independent settings can still apply. Synthetic exposure tests cover an outside mode change before a write and after Logilux verified its own mode write. Physical acceptance remains pending. [Evidence](research/2026-12-11-foreground-camera.md) |
| Apply saved camera settings | Implemented, synthetic acceptance | Owned helper uses one validated file, applies modes before dependent controls and verifies the final state. Explicit Apply carries the camera connection from the desktop’s latest verified read so a replacement at the same port is rejected before any write. A disconnect or indeterminate result leaves saved settings available for retry. [Evidence](research/2026-12-11-camera-apply.md) |
| Camera capture/preview / HDR / EIS | Published 0.10.0; physical StreamCam preview, Stop and client disconnect verified on 0.23.0 | Explicit Start/Stop on Image, independent of profiles/control reads. Native negotiation tries up to 16 ranked modes and uses the advertised discrete, continuous or stepwise intervals for the accepted format. Missing interval enumeration keeps the driver rate. Normal cleanup restores the original format and readable adjustable rate, including equivalent fractions returned by the driver. Forced-kill, unplug and unreadable-rate limits remain. [Rate negotiation](research/2026-12-11-preview-frame-intervals.md) Dedicated cancellable client synchronizes subscription with UI navigation, authenticates the service and displays only the latest session-matching RGB frame and retires capture on navigation, disconnect, close/minimize intent or reported hidden viewport. Generated source flows cover moving pixels while editing lower controls with pinned Stop at minimum size, plus recovery; the rebuilt corrected AppImage passes all nine flows on both backends, separately from pending final delivery gates; packaged lifetime verifies the retained app descriptor after client exit. Child/socket tests cover ownership, malformed/stalled producers, forced kill/reap and owner crash; the before-helper-guard proof now isolates HUP/CONT while retaining exact SIGKILL and reaping, with a failing missing-guard control; service RPC tests cover fresh inventory and Stop during blocked ordinary work. The Image page presents driver-advertised wide dynamic range, stabilization and sensor HDR controls through the live adjustment path. X11 and Wayland verify that the On and Off switch labels follow live edits and Discard. [Image processing verification](research/2026-12-12-camera-image-processing.md). Physical StreamCam stabilization readback passed in a 720p preview. HDR, wide dynamic range, physical crop behavior, broader camera coverage and unplug recovery remain open. [Physical stabilization](research/2026-12-16-streamcam-live-physical.md). [StreamCam hardware check](research/2026-12-11-streamcam-preview-hardware.md), [UI acceptance](research/2026-12-10-camera-preview-ui-acceptance.md), [published delivery](research/2026-12-10-0.10.0-release-acceptance.md), [service acceptance](research/2026-12-09-camera-preview-service-acceptance.md), [capture core](research/2026-12-09-camera-capture-core-acceptance.md) |
| Live camera image adjustments | Published 0.13.0 / IPC13; source and actual asset checks verified | Per-control observed-connection/expected-current/readback checks, 75 ms coalescing and one owned bounded read/write helper. Native pre-write metadata retains dependent manual values across automatic-mode changes. Save retires matching history/display overrides; Discard restores in reverse order, with source-profile ownership across copy/delete/switch and explicit partial-failure choices. In the candidate, Discard accepts clicks during an automatic read. Private X11 and Wayland verify that restoration waits for the read. Unknown dependent baselines stay unresolved. Late replies preserve newer drafts; reconnects fence old writes/proof. Final correction checks pass 24 live-control flows/374 commands and two BRIO read flows/28 commands on private X11/Wayland; 690 full/517 headless tests pass, 35 test entry points explicitly ignored. All 18 preview regression flows/338 commands also pass (42 combined/712 commands). Final hosted Rust/package checks and all nine downloaded assets pass. The downloaded AppImage passes 46 native flows/830 commands with no fixture errors, physical writes or retained private state/preview. [Published acceptance](research/2026-12-10-0.13.0-release-acceptance.md). Separately, the user confirms StreamCam live slider changes and Discard on 0.13.0. Broader physical/driver acceptance and all vendor camera behavior remain open. [Evidence](research/2026-12-10-camera-live-controls-acceptance.md) |
| Transient preview-buffer recovery | Published 0.12.1; component/helper/download checks pass | Recover driver-flagged/empty owned buffers within the original deadline, capped at 32 consecutive losses. Hard bounds, decode failures, cancellation and cleanup remain enforced. Full 612/headless 479 tests and 18 native flows/338 commands pass; focused review found no Critical/Important issues; final hosted Rust/package gates and nine actual downloads pass. The downloaded AppImage passes 22 native flows/450 commands; the user reports repeated preview and explicit camera Apply work on one StreamCam. Broader physical acceptance remains open. [Evidence](research/2026-12-10-camera-frame-recovery-acceptance.md) The development capture also skips unflagged truncated MJPEG and YUYV within the same deadline and shared 32-frame limit. Generated helper and component checks cover resume, exhaustion and cleanup. [Payload recovery](research/2026-12-13-camera-payload-recovery.md) |
| Saved-revision hardware Apply | Published in 0.11.0, with candidate HID++ timing and connection checks | The service checks the saved revision before discovery. Replies bind profile, revision and device. The HID++ candidate rejects a replaced connection and shares a deadline across its settings and readback. Synthetic transport and sysfs tests cover those boundaries. Physical acceptance and unsupported-field coverage remain open. [HID++ evidence](research/2026-12-11-hidpp-profile-apply.md) The desktop disables Apply while refreshing device connections and rejects queued lighting mode or button macro commands after a connection change. [Device refresh checks](research/2026-12-13-device-action-hotplug.md). Saved camera Apply rejects a stale connection in two native UVC guests and a deliberately mismatched connection on a physical StreamCam. Physical unplug and replug remain open. [Camera verification](research/2026-12-15-camera-kernel-uvc.md#saved-camera-apply-after-re-enumeration). |
| Shareable support diagnostics | Implemented | Local preview/copy with allowlisted version/count/model/USB/probe metadata;64-device bound; private strings and raw diagnostics excluded; stale status labelled |
| Linux output audio volume | Implemented | The volume request carries the output index and PipeWire object serial reported when editing. The service verifies the target before writing and every channel afterwards. X11 and Wayland cover external volume changes, same-name replacement and an unavailable output identity. A private audio server reproduced the previous write to a same-name replacement and verified rejection before a write with the new implementation. A fresh request adjusted both channels while preserving the other output and session default. |
| Native microphone cleanup measurements | Guarded component and factory comparisons | The native de-popper and de-esser share 4:1 dynamics on the measured default path. The microphone regression tests compare all 12 factory presets over 245,408 aligned samples each with generated 48 kHz mono input. The largest RMS sample error was 0.00017429 and the largest peak error was 0.00239056. Logilux loads AM with the measured noise recovery. At 44.1 kHz, the measured fractional conversion delay explains most of the isolated-stage error on the stereo test signals. The current EQ position had the lowest or tied full-chain RMS error among six positions at both measured rates. Complete waveform and physical speech acceptance remain open. [Rate and EQ order measurements](research/2026-12-13-microphone-capture-formats.md#conversion-delay-and-eq-order) · [Factory preset fixtures](../tests/fixtures/native-cleanup-presets/README.md) |
| Live playback/microphone DSP | Partial | Live Rust microphone pipeline with12 recovered PRO X2 presets and independent effects; synthetic microphone routes verified. Stereo playback backend implemented: six private-server cases verify measured output/updates, stable export, microphone/default isolation, no fallback, bounded startup/Stop and crash recovery. Saved-revision service IPC9/0.9.0, activity/idle protection and owner-deletion/restart recovery verified through real sockets/private audio. Failed starts retain a visible error; explicit Stop retries pending cleanup without stopping the microphone, verified with a private daemon and real export. Headphones controls pass native X11/Wayland flows. The development AppImage links from the stereo EQ fallback to direct audio setup while the microphone and playback sessions keep running. Physical output acceptance remains pending. |
| Blue VO!CE / DTS / surround equivalence | In reconstruction | Exact APO binaries/protobuf schemas recovered; guarded synthetic native PCM baseline and bypass/HP/gate/limiter comparisons passed. Bypass and baseline repeat are byte-identical to their references. Rust first-order high-pass now matches all 24,576 captured default enabled/disabled sample words. Default limiter also matches all 24,576 captured output words, including overload and linked stereo gain. A standalone native gate/compressor reference now passes three guarded synthetic cases (48 Process calls, 256-frame measured impulse delay); this is ABI/default-reference verification, not Rust gain/transition equivalence. See the [standalone reference](research/2026-12-10-gating-compressor-reference.md). Later isolated original Rust models match 65,536 quiet-release words and 196,608 full default-component words, with [controlled-level captures and explicit remaining scope](research/2026-12-10-gating-levels-and-quiet-release.md). A [Warm and Vintage component comparison](research/2026-12-10-gating-factory-preset.md) traces a numerical-helper difference. A later [factory/mono matrix](research/2026-12-10-gating-factory-matrix.md) covers all 12 presets and initial bypasses over 10,752 guarded calls; a higher-precision logarithm restores consistent captured results on both tested Linux environments, with the explicit remaining Warm numerical difference. Published 0.12.0 implements the original 48 kHz mono/stereo core and uses its mono adapter in the microphone chain, checked against [bundled native fixtures](../tests/fixtures/gating/README.md), arbitrary reads and explicit transport delay. Full/headless Rust, optimized DSP, private audio and two native desktop flows pass; see [integration acceptance](research/2026-12-10-native-gating-acceptance.md) and [published downloads](research/2026-12-10-0.12.0-release-acceptance.md). Native live transitions and other rates remain open. The development microphone EQ follows noise reduction and gating/compression. Two isolated EQ impulse responses and a combined gate/EQ signal match native captures within the documented tolerances. [Microphone EQ evidence](research/2026-12-13-native-voice-eq.md). Native noise measurements establish the proportional attenuation-limit behavior. The 0.34.0 stage scales reduction by learned background RMS and preserves more onset amplitude in generated signals. Five stationary broadband checks and three generated speech onsets measured that implementation. [Noise-reduction evidence](research/2026-12-13-native-voice-noise.md). The development microphone path uses the 32-band model with a causal adapter, profile-controlled Release and digital mute handling. Its first falling-noise and unity captures match across arbitrary reads at 48 kHz mono. Stereo, full-chain agreement and physical speech remain open. [Noise-band verification](https://github.com/jonasthim/logilux/pull/139). Twelve factory presets drive the Rust effects with measured AM noise recovery. Complete voice-chain and vendor surround equivalence remain open. [Measured reference](research/2026-12-07-native-dsp-reference.md) |
| Character voices | Implemented with native UI and synthetic direct and virtual audio verification | The development Character tab shows the service’s applied voice while the cards show the profile draft. Save retains the reported effect until the service commits an update. Off, Giant, Chipmunk, Robot and Radio in the Rust microphone chain. DSP tests cover bypass, arbitrary reads and frequency response. Profile round trips preserve the selected voice. The published 0.29.0 audio helper and plugin passed all four effects and Off with PipeWire's PulseAudio and ALSA clients on Mono and AUX0. The recording stream, device list and defaults stayed the same. Dilla 0.2.0-alpha.35’s built-in mic test measured all four voices and Off through the original 48 kHz AUX0 source in a private audio session using both the 0.31.0 candidate and the published AppImage. The 0.33.0 preview repeated the Dilla test. Its helper and DSP matched the published AppImage, and the public binaries passed all four voices and Off on the original synthetic input through PulseAudio and the ALSA PipeWire PCM. A separate read-only PipeWire query confirmed direct-route eligibility on the connected PRO X 2. The 0.34.0 AppImage matched the preview used for Dilla and repeated all four effects and Off with the PulseAudio and ALSA PipeWire PCM clients on the original synthetic input. Physical speech and live calls remain open. [Direct route verification](research/2026-12-12-direct-character-voices.md) · [Dilla mic test](research/2026-12-13-dilla-microphone-loopback.md) · [0.33.0 public binaries](research/2026-12-13-0.33.0-candidate-acceptance.md#stable-publication-and-downloads) · [0.34.0 public binaries](research/2026-12-13-0.34.0-release-acceptance.md#stable-publication-and-downloads) Dilla 0.2.0-alpha.38 passed all four voices and Off at 48 and 96 kHz using the audio components verified for 0.48.0. [0.48.0 release verification](research/2026-12-15-0.48.0-release-acceptance.md#character-voices-through-dilla). The downloaded 0.49.0 AppImage passed all four voices and Off in Dilla on its original 96 kHz input and playback output with generated audio. The local 0.50.0 candidate repeated the generated Dilla test on the original 96 kHz input and output, preserving both stream identities and defaults. [Candidate verification](research/2026-12-15-0.50.0-candidate-acceptance.md#character-voices-through-dilla). Physical speech and live calls remain open. [0.49.0 release verification](research/2026-12-15-0.49.0-release-acceptance.md#character-voices-through-dilla). Dilla 0.2.0-alpha.36 passed all four voices and Off through its PulseAudio capture and playback streams. Both streams kept the same device throughout the mic test. [0.35.0 audio verification](research/2026-12-13-0.35.0-release-acceptance.md#dilla-with-its-regular-input-and-output). The public 0.41.0 AppImage passed all four voices and Off at 48 and 96 kHz in Dilla on its existing input and output with generated audio. [0.41.0 Dilla verification](research/2026-12-14-0.41.0-release-acceptance.md#microphone-recovery-and-dilla). |
| Native microphone noise reference | Measured band model integrated | Generated 48 kHz mono comparisons verify band weighting and tracking. Generated stereo comparisons confirm independent channel histories and measure the recovery difference after digital silence. Physical speech and live parameter changes remain open. [Verification](research/2026-12-13-native-noise-band-model.md#stereo-isolation-and-recovery-from-digital-silence) |
| Native de-popper and de-esser | Integrated in the development microphone path | Mixed synthetic 48 kHz mono captures verify both bands, attack, release and the 160-frame stream delay. Full-chain captures for Warm and Vintage and Broadcaster 1 measure under 0.00011 RMS error after delay alignment. The development stereo bands share gain across channels and keep separate filter histories. Generated 48 kHz stereo captures cover all 12 factory presets. [Stereo comparison](research/2026-12-15-linked-stereo-band-cleanup.md#all-factory-presets). Physical speech, wider native rate coverage and live parameter changes remain open. [Band fixtures](../tests/fixtures/native-cleanup-bands/README.md) · [Full preset captures](../tests/fixtures/native-cleanup-presets/README.md) |
| Virtual microphone continuity | Candidate holds a bounded reserve while recording | Private 750 Hz recordings reproduced silent gaps at large graph quanta. The candidate kept all 54 repeated captures free of late gaps at the measured threshold, retains the 20 ms idle policy and drains final PCM. The current candidate preserves sample order through live requests of 256, 257 and 255 frames when queued PCM can meet each request. [Quantum evidence](research/2026-12-11-native-microphone-quantum.md) |
| Microphone restart continuity | Worker/service/native synthetic boundaries verified | Explicit Restart preserves the output identity and connected recording client across voice/input changes; rejected config/source/profile leaves the live stream, previous capture is reaped, Stop/profile deletion/crash cleanup verified. If the direct microphone policy is absent at Start, the desktop gives reload instructions for a new installation. The development build keeps the instructions visible after Stop and identifies them as the result of the last Start. The desktop shows the running worker's bypass state on both routes and can queue one microphone restart behind an automatic read. Start and Restart check the reported input and active state. A mismatched reply keeps saved updates available for retry. The service reports whether saved settings for the running profile and device differ from the session’s settings, so a new desktop window retains the restart prompt. Private X11 and Wayland verify that a draft or saved edit leaves the live bypass label in place until the session restarts. Physical speech acceptance remains open. Private PipeWire checks also verify recovery through the connected socket from an ordered fallback list and clearing a lease after its original server exits. The development AppImage links from the virtual-input fallback to the direct audio setup card. [Handoff verification](research/2026-12-13-direct-microphone-input-handoff.md#original-socket-retirement-checks). Development IPC 27 binds Start and Restart to the expected saved revision and confirms the applied profile, device and revision. A stale request leaves active capture in place. |
| Manual macro start from the desktop | Focus-aware countdown tested in native desktop fixtures | Waits for the saved revision and a focus change. The countdown defers new automatic device reads. A read already in progress can finish before playback, and an unfinished read cancels the start. The countdown supports cancellation and keeps Stop playback available. [Countdown verification](research/2026-12-12-macro-playback-focus.md). |
| Macro editor/storage | Implemented | Step and repeat validation, optimistic revisions, exact saved-content and next-revision confirmation, and draft-preserving failure and race tests. Synthetic X11 and Wayland checks verify that Save macro and Ctrl+S queue one write behind a held automatic read. Discard waits for pending operations. |
| Manual macro playback / stop | Implemented and verified in isolated Xorg and native Wayland clients | Permission recovery, exact output events, device reuse, cancellation, key release and shutdown cleanup passed with the published build. Weston automatically discovered the virtual device during the first run, including with modular DRM on Ubuntu 22.04. The development build compares the active X11 layout with the virtual output keyboard and requires an agreed keystroke before sending input. The ISO key can serve as AltGr when the user has remapped it. A focused Xorg client received Shift, AltGr and line breaks through uinput. The development build also types through the KDE Wayland keyboard portal after consent, with real KWin/GTK verification of Unicode, line breaks and cancellation. A separate guest fixture verifies text triggers from emulated HID++ through the kernel hidraw path, including cancellation and restoring only the affected assignments. GNOME’s keyboard portal dropped the emoji after consent. Shell input-method delivery reached default GTK editors on GNOME 46 and 50, with no text delivered when the same editor used GTK’s simple input method. GNOME and other Wayland compositors, physical desktop acceptance and physical text triggers remain open. [Earlier Wayland portal probes](research/2026-12-14-wayland-text-portal.md) · [KDE Wayland text verification](research/2026-12-15-kde-wayland-text-macros.md) · [Playback verification](research/2026-12-12-macro-uinput-acceptance.md) · [X11 text verification](research/2026-12-14-x11-text-macros.md) |
| Macro recording and while-held triggers | Focused recording and desktop or CLI-armed HID++ playback, published in 0.27.0 | Record appends timed physical-key steps to the active editor draft. F11 finishes the capture and F12 discards it. Losing focus also discards the capture. The daemon arms a saved macro for one eligible button and handles press, release, disconnect and restoration. Guest tests cover all four repeat modes, a bounded receiver probe during contention, releasing matching manually played keys during failed deletion, and recovery after Stop or a service crash. An emulated receiver checks release during lock contention and verifies that a pending restore in one slot leaves another slot usable. It checks independent retry after restart, makes progress on a free interface when another is locked and rejects writes to a replacement unit. The native desktop fixture covers fresh trigger reads, arming, restoration retry and invalidating the old mapping on X11 and Wayland. It holds an automatic device read while Stop or Restore is requested and checks that one restore follows. The development build arms each opted-in active profile’s device-scoped bindings. X11 and Wayland fixtures check staging, Save, Discard and opt-in. Linux guests verify multiple controls, profile switches, Pause on Stop, receiver rearm after restart and recovery after replacement. Physical acceptance and device-selected capture remain open. [Profile macros](research/2026-12-12-profile-button-macros.md) [Button macro verification](research/2026-12-12-hidpp-hidraw-acceptance.md) · [Recording behavior](research/2026-12-11-focused-macro-recording.md) |
| Mouse DPI / polling | Implemented for advertised HID++2 features, hardware verification pending | 2201/2202 DPI and 8060/8061 rates use runtime constraints and readback. The editor follows reported DPI steps shared by both axes on two-axis mice and preserves unavailable saved stages until changed. Receiver slot identity checks apply to writes. Other protocols and onboard stage storage remain open. [DPI verification](research/device-families.md#advertised-dpi-steps) Extended DPI fixtures verify paged X/Y ranges, including split words, and raw High lift-off distance preservation. |
| Assignments / G-SHIFT | Published 0.29.0 saved and automatic native mappings and G-SHIFT drafting | Assignments reads control IDs, the current target and diversion flags on devices with feature 0x1B04. An explicit action can apply an advertised native target or restore the default. Generated HID++ replies cover writes, readback and blocked remapping during active diversion or raw wheel reporting. The published daemon also read a virtual G502 X button table and reporting state through Linux hidraw while button notifications arrived. The Rust event reader and temporary diversion API passed press/release, readback, lost-acknowledgement recovery and replacement-device rejection on emulated hardware. A saved profile reference also protects its macro from deletion. The app saves advertised native targets per device and applies the saved revision with per-control readback. X11 and Wayland fixtures verify staging and removal without device writes, and the profile summary includes devices with only native mappings. A generated transport failure preserves earlier readback and reports the uncertain button and failed final identity check. The daemon also follows opted-in native mappings and restores them on the same connection after leaving the profile. Manual requests respect the active profile immediately after saving or switching. A guest fixture verifies profile changes, recovery after daemon termination and overlapping writes by another client. Private X11 and KWin guests verify foreground and persistent-profile switching with an emulated native mapping and macro. The emulated two-slot receiver verifies separate restoration after a replacement and daemon restart. The onboard backup can display saved G-SHIFT trigger slots and alternate records on advertised layouts. Known clicks, shortcuts, media controls and DPI actions have labels, and unrecognized records remain visible as bytes. The desktop can stage trigger assignments and alternate actions together and export a checksum-valid backup. Applying a draft and verifying G-SHIFT activation on hardware remain open. [0.29.0 release verification](research/2026-12-12-0.29.0-release-acceptance.md) · [Hidraw assignment verification](research/2026-12-12-hidpp-hidraw-acceptance.md) · [Button mapping](research/2026-12-11-assignment-controls.md) · [Assignment capture](research/2026-12-11-assignment-key-capture.md) |
| LIGHTSYNC effects | Partial | 8070/8071 zone discovery and RAM setters for Off, Static, Breathing, advertised Cycle variants 0x03 and 0x15, and the supported Wave variant. The effect menu includes a setting when every zone supports a variant of it. Saved choices remain visible when the current device cannot apply them. The desktop animates the draft on schematic lighting accents before Save and Apply. Available hardware readback is checked. Other effects, transports, sync and physical acceptance remain open. [HID++ lighting verification](research/device-families.md#lighting-effect-availability) Generated replies verify restoration of onboard mode and RGB cluster ownership after a failed takeover. The service requires and rechecks the caller deadline before starting control work. Synthetic reports verify legacy owner and sync-event restoration where readable, and reject paired refresh data after a receiver slot swap. Daemons on the same boot share outstanding HID++ reservations for the same user and connection. A boot-scoped claim created through the installed udev policy prevents a different Linux account from using those command IDs on the same connection. Reconnect the device or receiver to transfer control. Background reads cannot use the manual lighting IDs. Failed automatic paired reads keep the last values visible as stale and clear their write proof. When background IDs run out, automatic reads pause until reconnect. Optional post-Apply reads use the background pool. The service rechecks the original unit after lighting readback. The desktop accepts only the requested endpoint and preserves the other paired devices. Manual Apply rechecks the paired unit between lighting zones and before reporting a confirmed setting. Emulated devices on CachyOS, Debian and Ubuntu verified that shutdown finishes rollback after a lost reply and that the replacement service reads the restored mode. |
| Onboard memory profiles | Read/export implemented and tested with generated HID++ replies | The Device page and CLI export the user's CRC-verified profile directory and referenced sectors. A separate HID++ read identifies the selected user slot when its address matches that directory. A local G-SHIFT draft updates selected normal trigger records and alternate actions, recalculates the checksum and preserves the original read. An emulated wired format-7 transaction verifies changing and restoring one alternate action, including stale reads and missing acknowledgements. The edit and restore also passed through guest hidraw on CachyOS, Debian and Ubuntu. Factory memory, separate macro sectors, in-app writes and physical verification remain open. [Onboard backup evidence](research/2026-12-11-onboard-profile-backup.md) |
| Racing/wheels/pedals | Linux driver readback, range profiles, pedal modes and centering spring changes | Gear shows range for supported G29, G920, G923, G PRO and RS50 drivers. Manual and application-linked range changes verify the observed connection. Automatic range changes require two compatible saved ranges for the same wheel. Pedal modes are available on G29 and PlayStation G923, with accelerator and clutch combination restricted to supported extended driver interfaces. Applying either wheel control preserves the other draft while its connection and baseline still match. [Wheel draft verification](research/2026-12-11-wheel-pedal-modes.md#keeping-edits-to-both-wheel-controls). The Device page reads live steering and separate pedals through the selected wheel’s Linux input interface. When the driver combines pedals, the panel still shows steering. The same panel checks wheel buttons and D-pad directions when the game controller reports them. Driver-advertised centering spring strength can be changed explicitly with verified readback on supported drivers. A stock CachyOS driver test read two generated G29s with no other input reader. The service released the descriptor after idle, disconnection or loss of seat access. Physical acceptance, axis calibration, and broader force-feedback settings remain open. [Centering spring](research/2026-12-15-wheel-centering-spring.md). [Live input checks](research/2026-12-15-live-wheel-inputs.md) · [Wheel profiles](research/2026-12-11-wheel-range-profiles.md) · [Wheel drivers](research/2026-12-11-wheel-driver-coverage.md) |
| Installed firmware versions | Implemented for advertised HID++2 and PRO X 2 LIGHTSPEED | Read-only firmware entities in Device and the CLI. Both the physical PRO X 2 USB receiver and powered headset previously reported Bootloader 0.02. A separate Device Information read reported the raw hardware revision code `0xFF` on the USB receiver. The public 0.62.0 AppImage repeated the firmware read on both components and read all five onboard EQ bands. The physical headset revision, meaning of the device code, application firmware reporting and broader HID++ physical acceptance remain open. [Public AppImage check](research/2026-12-11-firmware-inventory.md#physical-pro-x-2-reads-with-the-public-0620-appimage). |
| Firmware update / pairing | Legacy receiver inventory, empty-receiver pairing and selected-slot removal | The CLI reports the capability and receiver information bytes, and reads the name and both information records for a selected slot. Generated reports verify feature discovery, reply length, slot echo and raw name bytes. The unprivileged CLI passes synthetic hidraw checks on CachyOS, Debian and Ubuntu. The Device page and CLI inventory supported register-based LIGHTSPEED receivers and verify the reported count against the slot records. Guest hidraw checks cover sparse slots, changing counts and control-interface selection. X11 and Wayland cover automatic reads on entry and reconnect, clearing a failed read and manual retry. Inventory refreshes preserve one-use approval for other connected receivers. The development Device page and CLI open a 15-second window on a verified empty register-based receiver. The background service validates approval against the observed physical connection, closes the window on cancellation or completion, and verifies the stored result. Disposable CachyOS, Debian and Ubuntu guests exercise the service and CLI through kernel hidraw with an emulated receiver. The development Device page also removes eligible slots after explicit confirmation and a fresh receiver and paired-device identity check. Generated frames and three guest kernels verify removal and retained slots. Removal rechecks for a duplicated target serial before writing and compares readable extended identities of the remaining pairings afterward. X11 and Wayland verify both workflows at minimum size. The initial inventory waits for an idle worker. With the inventory loaded, the page shows a confirmed Pair or Unpair action queued behind a running automatic read. New automatic reads wait until the confirmation or active pairing operation ends. Firmware delivery and recovery, adding to occupied receivers, `0x1894` pairing changes and enumeration, and physical acceptance remain open. [Pairing reference](research/2026-12-12-lightspeed-pairing-reference.md) |
| Lua / SDK / integrations | Unfinished | Public desktop boundary and UI surface identified; Rust runtime/SDK integration needed |
| Community / login / downloads | Unfinished | Local JSON sharing works; cloud auth/protocols/content integration unfinished |
| AppImage fallback extraction | Published 0.13.1; actual released-image checks pass | Pinned source/patch/private builder; three observed writer overlaps, cold/warm concurrent help, separate held-helper roots and 11 boundary fixtures pass on both Ubuntu baselines. The published 0.31.0 AppImage detects short extraction writes before launching AppRun and cleans up its failed extraction. Owned cleanup, explicit failure reporting, nine actual-byte provenance regressions and native/AUR source/license staging are verified. Fedora and Arch container documentation exclusions are accounted for; actual RPM and generated AUR package install/verify/remove pass privately. One independent review and its correction pass are complete. Final CI/publication and all nine actual downloads pass; the released image repeats runtime ownership checks and four native camera/footer flows. An ordinary FUSE mount and cleanup also passed on both private desktops with the public 0.14.0 AppImage. [Published acceptance](research/2026-12-10-0.13.1-release-acceptance.md), [implementation evidence](research/2026-12-10-appimage-extraction-acceptance.md) |
| Linux packaging | Implemented | [0.50.0 public package verification](research/2026-12-15-0.50.0-release-acceptance.md). GitHub Actions builds x86_64 Debian/RPM/AppImage/portable archives and an AUR recipe on Ubuntu 22.04 (glibc 2.35). Clean install/GUI/removal checks on Ubuntu 22.04/24.04, Fedora and Arch. Authored notes, checksums and provenance. The AUR workflow can retry from the latest public stable assets and requires a configured registry account. Fixture tests cover digest and metadata mismatches, identical retries, and preservation of newer AUR package revisions and epochs. Native hooks install and activate device policy. Startup remains opt-in. The AppStream candidate passes XML validation, repacked AppImage launch, DEB/RPM payload checks, AUR staging and portable installer removal. The public 0.36.0 AppImage metadata and DEB/RPM payloads passed independent verification. [0.39.0 public downloads](research/2026-12-13-0.39.0-release-acceptance.md#stable-publication-and-downloads). [0.38.0 public downloads](research/2026-12-13-0.38.0-candidate-acceptance.md#stable-publication-and-downloads). [0.37.0 public downloads](research/2026-12-13-0.37.0-candidate-acceptance.md#stable-publication-and-downloads). [Published package verification](research/2026-12-13-0.36.0-candidate-acceptance.md#stable-publication-and-downloads). The published 0.41.0 Debian, RPM, portable archive, AppImage and AUR recipe passed release download checks. All nine assets matched their published digests. [0.41.0 package verification](research/2026-12-14-0.41.0-release-acceptance.md#stable-publication-and-downloads). [0.22.0 public downloads](research/2026-12-11-0.22.0-release-acceptance.md) · [0.25.0 public downloads](research/2026-12-12-0.25.0-release-acceptance.md). [0.42.0 public package verification](research/2026-12-14-0.42.0-release-acceptance.md#stable-publication-and-downloads). [0.43.0 public package verification](research/2026-12-14-0.43.0-release-acceptance.md#stable-publication-and-downloads). [0.45.0 downloads and idle upgrade](research/2026-12-14-0.45.0-release-acceptance.md) · [0.46.0 public release verification](research/2026-12-15-0.46.0-release-acceptance.md). |

Package previews and releases validate the same built archive independently
on Ubuntu 22.04, Ubuntu 24.04, Fedora and Arch, with a separate AppImage
administrator check. Every target must pass before the workflow stages
release downloads. [Release procedure](releases/README.md).

Automatic HID++ DPI, polling rate and lighting changes require the same
connection after the last reply. Generated receiver replies confirm that a
replacement at the end of the command clears the old control record without
scheduling a fallback write. Physical receiver switching remains open.
[HID++ profile acceptance](research/2026-12-11-hidpp-profile-apply.md#dpi-and-polling-rate-release-verification).

Playback EQ Start and Update can queue behind a read-only automatic device
check. The native surround fixture holds a camera read and verifies the
next saved 7.1 start after the service returns. Pending profile writes
still gate both EQ actions.

Save edited copy accepts one operation during an automatic device read.
The source editor stays open until the service confirms the submitted copy.
Private X11 and Wayland verify that duplicate clicks create one copy and
the original remains active. A copy with matching camera values preserves
the source editor and its original camera settings for Discard.

The published 0.53.0 files passed digest verification, and its AppImage
passed a generated idle and active microphone upgrade to the local 0.54.0
candidate. [0.53.0 acceptance](research/2026-12-15-0.53.0-release-acceptance.md).
The stable 0.54.0 release passed five package targets and verification of
all nine downloads. Its AUR recipe is available as a release download.
[0.54.0 public downloads and runtime checks](research/2026-12-15-0.54.0-release-acceptance.md).

Lighting Apply validates the saved effect in every zone. The setter stops
enumerating a zone once it finds the preferred variant. Full device reads
still populate the effect menu. A timed receiver fixture finished both
writes within the automatic profile deadline at 12 ms per reply on two
zones advertising nine effects each. Physical lighting remains open.
[Effect lookup evidence](research/device-families.md#lighting-effect-availability).

The development build reports legacy pairing rejections received while
polling, after checking the stored slots. Synthetic hidraw tests on three
Linux kernels verify the error and the empty inventory. Physical receiver
behavior remains open.
[Receiver rejection evidence](research/2026-12-12-lightspeed-pairing-reference.md#receiver-rejection-reasons).

Readable HID++ lighting verifies the zones after the last write. A
two-zone fixture catches an earlier zone changing during a later write,
and still accepts a batch whose final values match. Physical verification
of coupled zones remains open.
[Final lighting readback](research/device-families.md#final-lighting-readback).

The development stereo de-popper and de-esser share each band's attenuation
across channels. The 48 kHz reference comparison covers all 12 factory
cleanup chains with unequal left and right signals. The largest measured
RMS sample error after alignment was 0.000473. Physical speech remains open.
[Linked stereo band verification](research/2026-12-15-linked-stereo-band-cleanup.md).

Offline factory comparison with four recorded voices found a larger
divergence after leading digital silence than with a background present
from the first frame. The measured startup-silence prototype improved the
clean comparison and failed the existing startup noise-learning check.
[Recorded speech comparison](research/2026-12-16-recorded-speech-cleanup.md).

The development service checks the live graph rate when starting effects.
Its private service test keeps generated mono and stereo inputs at six
matching source and graph rates, including 16 and 24 kHz, and checks a 96 kHz
input on a 48 kHz graph. Generated Robot audio recovers on the original
recording through graph rate changes. Physical speech remains open.
The development helper also recovers direct microphone effects after
WirePlumber restarts over the same PipeWire session. The private package check
verifies the last applied effects, the retained recording and unchanged
endpoints. [Policy restart verification](research/2026-12-13-microphone-graph-recovery.md#recover-after-a-wireplumber-restart).
[Source and graph rate checks](research/2026-12-15-microphone-source-rates.md).
A rejected microphone update preserves the applied settings and lets the active
session recover when the helper confirms that it made no write or verified
restoration. An update that cannot be verified still retires the affected graph.
[Update verification](research/2026-12-16-microphone-update-outcomes.md).

Recovery checks the selected running graph before opening a replacement lease.
[Automatic rate verification](research/2026-12-13-microphone-graph-recovery.md#wait-for-a-supported-running-rate).

A confirmed replacement WirePlumber policy now triggers microphone recovery
on the next activity check. In three private 48 kHz Chrome calls, the
interruption in the Robot effect fell from 700–750 ms to 50–150 ms.
All three calls kept the same input and received track.
[Recovery timing](research/2026-12-13-microphone-graph-recovery.md#resume-when-the-replacement-policy-appears).

A noise-reduction candidate advances the estimate through initial digital
silence and recovers steady background attenuation after a short
observation. Ten recorded voices cover the offline comparison, and three
speech cases passed through the original 48 kHz PipeWire input. Early
room noise is louder in the isolated stage test, and two backgrounds
move closer to the guarded native reference with factory presets.
[Startup noise measurements](research/2026-12-16-startup-noise-estimate.md).

Direct microphone activity tracking keeps capture-link proxies until PipeWire
reports removal. A disappearing observation link can clear activity without
interrupting the original input. The helper still checks the identity of the
selected source and the running effects graph.
[Capture-link lifetime checks](research/2026-12-13-microphone-graph-recovery.md#keep-capture-link-proxies-until-server-removal).

The StreamCam's advertised Video Pipe extension exposes image stabilization
in the development build. Private Linux UVC and native desktop checks cover
live readback, stale values and restoration. Physical checks remain open.
[StreamCam stabilization verification](research/2026-12-12-camera-image-processing.md#streamcam-stabilization-extension).

The stock PipeWire 1.6.2 test confirmed the exact microphone settings from
the active DSP and confirmed graph removal. The recorder stayed on the
original input through a verified gain change. On newer servers the
development helper checks the DSP report alongside PipeWire
readback when the report is available. The original level mapping worked
through the private handoff with the previous installed DSP.
[DSP activation measurements](research/2026-12-16-pipewire-microphone-readback.md#dsp-activation-and-removal-on-stock-pipewire-162).

The development microphone helper can reread the same retirement marker when
PipeWire misses its update. Stop still waits for the matching lease receipt
and verifies that the DSP graph is gone.
[Recorded retirement checks](research/2026-12-16-pipewire-microphone-readback.md#recover-a-missed-retirement-notification).

The virtual microphone shows component setup on early PipeWire 1.6 when
the current session still has the previous Logilux policy loaded.
[Older component handling](research/2026-12-16-pipewire-microphone-readback.md#selecting-the-regular-input-on-older-servers).

Discard can complete after an unconfirmed camera mode change when the helper
returned a valid pre-write snapshot and readback verifies the previous mode
and every stable writable value. An unavailable or different value keeps the
restoration incomplete. Native desktop fixtures and emulated UVC kernel checks
cover the two boundaries.
[Unconfirmed mode verification](research/2026-12-10-camera-live-controls-acceptance.md#confirm-discard-after-an-unconfirmed-mode-write).

The development audio helper reports a policy conflict if separate PipeWire
metadata objects advertise the same Logilux effect. A private session with
an existing recorder measured direct microphone effects after loading a
separate WirePlumber profile. [Policy ownership verification](research/2026-12-15-wireplumber-policy-ownership.md).

Microphone Start and Restart can queue during an automatic device read.
The native fixture holds an unrelated camera read and verifies that the
requested input still starts after the read returns.

Firefox 162.0 kept one browser track and one PulseAudio recording stream
on the original default microphone through all four character voices and
Off. The measured PCM confirmed each preset using generated audio and the
exact 0.54.0 candidate AppImage. The listed endpoints and default devices
stayed stable throughout the test. A second recording verified Robot after
graph changes between 192, 96 and 48 kHz. [Firefox microphone verification](research/2026-12-15-firefox-microphone-recording.md).

The development desktop keeps manual microphone choices on their device
pages and uses the selected device’s automatic input when moving between
devices. X11 and Wayland verify that the existing session remains active
until an explicit restart switches inputs.
[Input selection verification](research/2026-12-11-associated-microphone-input.md#separate-selections-for-each-gear-device).

Manual selection is checked against the selected PipeWire object's serial.
A private service test rejects Start and Restart when a replacement reuses
the original name. X11 and Wayland show that the old selection is unavailable.
[Manual selection verification](research/2026-12-11-associated-microphone-input.md#verify-a-manual-choice-by-pipewire-serial).

Chrome for Testing also kept one Opus stream open between two local
WebRTC peers while microphone processing started, changed character
and stopped. The receiving peer measured all four effects through the
original generated input. [Browser call rehearsal](research/2026-12-15-firefox-microphone-recording.md#change-effects-while-browsers-are-already-recording).

CachyOS 7.3.8 and 6.18.67 LTS passed live brightness edits through
the Linux UVC driver with generated video. The same preview delivered
the changed and restored image. A request using the old USB connection
could no longer edit the reattached camera.
[Kernel camera control verification](research/2026-12-15-camera-kernel-controls.md).

The service client keeps a filesystem reference to the original socket while
comparing it with the path during a connection or a failed launch. A
replacement cannot reuse the original inode during either check.
[Service socket verification](research/2026-12-15-service-socket-replacement.md).

When an older service refuses an automatic idle shutdown, the development
client checks that same service again and shows its busy upgrade notice if
work started. A private socket fixture verifies that a late camera adjustment
stays reserved and the upgrade offers an explicit restart. An idle service's
unrelated refusal keeps its original error.

Native packages offer an in-app restart of the already running WirePlumber
user service when direct audio is unavailable. The app verifies a new running
WirePlumber process. Starting the effect again checks direct routing.
[Audio restart verification](research/2026-12-15-restart-audio-session.md).

The development build checks that the previous audio devices are visible
after confirming the service restart. It reports a separate notice when
device recovery cannot be confirmed.
[Audio device recovery](research/2026-12-15-audio-restart-device-recovery.md).


Switching between compatible direct microphone inputs keeps the verified
replacement after the previous helper is reaped on timeout. Worker tests and
a private PipeWire server cover the handoff, retained recorders and Stop.
The service gives the caller the primary handoff failure before it clears
the replacement graph. The old input stops reporting live processing when
its lease starts closing.
An unresolved direct graph stays with the service after the worker exits.
Another Stop verifies the graph before clearing the warning.
[Input handoff checks](research/2026-12-13-direct-microphone-input-handoff.md).

Direct microphone startup and recovery verify detachment if a helper fails
before readiness. WirePlumber and the running adapter confirm retirement of
the same graph. The service reserves unresolved graphs across a restart for
a Stop retry.
[Startup cleanup verification](research/2026-12-13-direct-microphone-input-handoff.md#cleanup-when-the-helper-fails-before-readiness).

The public 0.47.0 packages verified the service handoff on the original
synthetic microphone. The shipped audio files match the 32 and 96 kHz Dilla
preview tests, and the downloaded app passed the X11 and Wayland macro text
editor fixtures. [Release verification](research/2026-12-15-0.47.0-release-acceptance.md).

With every Blue VO!CE stage disabled and Character set to Off, the
development direct microphone passes through the original samples at all
supported graph rates. The active 44.1 kHz waveform still differs from the
reference. [Stereo capture comparison](research/2026-12-13-microphone-capture-formats.md#stereo-waveform-and-dry-path-follow-up).

Noise reduction caches the fixed FFT permutation and phase tables at
stream creation. Separate optimized baseline and candidate binaries
produced identical PCM in the measured mono and stereo cases.
[Processing measurements](research/2026-12-13-noise-fft-performance.md).

After a failed manual HID++ Apply transaction, remaining settings require a
fresh handle for the verified original connection and a control-mode check.
[Apply verification](research/device-families.md#user-flow).

Tests establish behavior at their stated boundaries. Mock input is not physical output acceptance; EQ payload agreement is not a vendor coefficient capture; capability names are not hardware support. Remaining source-backed work is tracked in [the next implementation plan](superpowers/plans/2026-12-07-full-parity-next.md).

The built-in AM preset uses the measured noise recovery timing. Three
captured 48 kHz mono windows exercise the combined stages. Logilux retains
the original preset asset and applies the measured default when selecting
a factory preset. The Release control remains adjustable for custom
profiles. [AM comparison](research/2026-12-13-native-voice-multiband.md#am-factory-noise-recovery).

A private two-server release check verifies startup through a fallback
PipeWire socket, measures Robot during interrupted readiness, and clears the
recovery record after the original server exits. While the original server
is alive and detach is unconfirmed, changing cores leaves the record intact.
[Endpoint recovery check](../CONTRIBUTING.md#microphone-endpoint-recovery).

The development release workflow stages the immediately preceding public
stable archive by SHA-256. Its Arch check compares that executable pair
with the installed candidate through idle daemon replacement and a retained
recording. [Package upgrade verification](research/2026-12-15-release-upgrade-ci.md).

The AppImage checks whether its staged LADSPA module, WirePlumber script
and configuration match the running AppImage. Settings can identify a
stale setup and a different native policy. The live audio route is
reported separately by the Headphones and Microphone controls.
[Portable setup checks](research/2026-12-13-portable-audio-setup.md).

A camera preview verifies the USB connection from its reservation before and
after opening the capture node. A replacement with the same catalogue ID needs
a new preview reservation. [Preview reservation verification](research/2026-12-13-preview-connection-reservation.md).

When the active V4L2 descriptor reports that its device disappeared, the
development helper releases mapped buffers and drops the old restoration
state. The preview can be started again on the current connection.
The development preview worker also checks the USB instance reserved at
startup while it forwards frames. A real Unix preview lease with a generated
producer verifies that a confirmed replacement ends the stream and releases
its owner even when no controls are read. The same test preserves the stream
through a temporarily unavailable USB reading. The development helper discards
MJPEG frames within input bounds whose dimensions differ from the negotiated
mode. It uses the existing 32-buffer recovery limit and never displays those
frames.
[MJPEG frame recovery](research/2026-12-13-camera-payload-recovery.md#recover-after-an-mjpeg-resolution-mismatch).
An emulated USB device in a disposable Linux guest exercised the real
`uvcvideo` capture path, disconnect, retry, and 15 → 30 → 15 fps restoration.
Changing only the USB instance reading ended the follow-up preview while
the driver could still deliver frames. The 0.56.0 candidate recovered from
four incomplete MJPEG frames on two guest kernels. Sustained frame loss
ended the preview, restored the original format and allowed retry.
[Kernel UVC verification](research/2026-12-15-camera-kernel-uvc.md).
The desktop also closes an active preview when a controls read confirms a
new connection for the same Gear entry. Generated X11 and Wayland tests
verify the old preview stops and a fresh one requires **Retry preview**.
Scripted driver and generated X11 and Wayland checks cover this path.
Physical unplug and replug during capture remain open.
[Preview disconnect verification](research/2026-12-15-camera-preview-disconnect.md).

The direct surround startup tests cover a late audio helper, a temporarily
missing attachment receipt and a failed release. The worker proceeds to the
multichannel export after a verified release.
[Startup evidence](research/2026-12-11-spatial-playback-integration.md#recovering-from-a-late-surround-helper).

A V4L2 busy response when opening the preview or starting capture offers
**Retry preview**. Scripted driver tests cover denial on open, format change,
buffer allocation and stream start. Cleanup frees owned buffers and retains
restoration for formats Logilux previously changed. Generated X11 and Wayland
flows cover using Enter to retry a failed preview and Space to stop capture.
[Busy StreamCam verification](research/2026-12-13-busy-camera-preview.md).

Automatic HID++ settings and steering range discard a pending restore when
the original connection is replaced. Steering range also checks the identity
of the bound driver attribute. The service fixture covers focus loss and
shutdown with a replacement before the next discovery scan.
[Connection verification](research/2026-12-13-profile-restore-connection.md).
On the same wheel connection, a restore also checks the live range against
the values the profile could have written. The service fixture covers focus
loss and shutdown after an outside range change.
[Live range verification](research/2026-12-13-wheel-range-outside-change.md).
Automatic mouse profiles also check live X and Y DPI and the polling rate
before restore. The same locked HID++ operation preserves outside changes.
Paired identity is checked again after the control read and between lighting
zone writes.
[Mouse profile verification](research/2026-12-11-hidpp-profile-apply.md#dpi-and-polling-rate-release-verification).

The fwupd lookup runs off the daemon loop. A private D-Bus service and
generated USB camera verify that macro cancellation completes while a
lookup is waiting, and that a replacement at the same port invalidates
the pending result. The desktop also handles other requests while the lookup
is pending. X11 and Wayland verify the pending and result displays.
During the visible installation confirmation, automatic reads wait for the
user to confirm or dismiss it. The desktop scheduler test verifies that
the camera read resumes after dismissal.
[Firmware lookup verification](research/2026-12-13-firmware-check-responsiveness.md).

The [REA evidence audit](research/2026-12-09-rea-evidence-audit.md) records current
native decompiler readiness and the new static processing/gating observations.
Those observations do not promote complete DSP equivalence or physical support.

Published0.8.4 artifact, package and native interaction evidence is recorded in
[the release acceptance](research/2026-12-09-0.8.4-release-acceptance.md).

Published 0.9.0 downloads, frozen source, packaged audio and native interaction
evidence are recorded in [release acceptance](research/2026-12-09-0.9.0-release-acceptance.md).

Published 0.13.1 also corrects the camera footer flashing/movement during
held slider drags. Two failing Rust regressions become green; the held-drag native case passes
24 commands on each backend. All 26 camera flows / 428 commands and the one
UI-scope review pass. Final hosted CI/package, publication and actual released-AppImage checks pass. The [focused report](research/2026-12-10-camera-footer-stability.md)
separates the user-confirmed StreamCam result from this UI correction.

Published 0.14.0 / IPC14 carries auxiliary mono and stereo microphone layouts
and auxiliary stereo output through native negotiation and route checks.
Headphones automatically selects the only compatible output associated with
the headset. Multiple compatible outputs offer a choice restricted to the same
device. Start checks the output identity last shown in the desktop before
allocating audio. The live label and worker hold that identity even when a
replacement uses the same name. USB HID keys include the serial and port. Previous
settings remain exportable and can be re-entered under the new key.
[Audio routing acceptance](research/2026-12-10-headset-audio-routing-acceptance.md).

Hardware Apply in 0.14.0 reports the individual operations it attempted.
The Microphone page uses explicit Start, Restart and Stop. Spatial audio and the
reported physical onboard EQ setter mismatch are open.

An earlier candidate lost the private Pulse service during newer-stack legacy
recovery. The published build checks the connected server before unloading a
live old export. The final package job passed on all three Linux stacks.
[Earlier result](https://github.com/jonasthim/logilux/actions/runs/48614633188).
[Stable workflow](https://github.com/jonasthim/logilux/actions/runs/48726073701).
[Download verification](research/2026-12-11-0.14.0-release-acceptance.md).

The legacy microphone teardown test now checks the private Pulse service after
both retained exports are removed. The Giant voice test measures from audible
input onset. Both changes concern synthetic verification. Physical microphone
acceptance remains open.
[Audio test evidence](research/2026-12-10-headset-audio-routing-acceptance.md).

Native capture QA now checks a client-owned source across MONO, FL/FR, AUX0
and AUX0/AUX1 layouts. Pipe-source recovery remains a separate required case.
Stock Arch PipeWire 1.6.12 passed the preceding 34-case comparison. Physical
headset acceptance remains open. [Results](research/2026-12-10-headset-audio-routing-acceptance.md).

On a Pulse server reporting PipeWire 1.6.2, live legacy microphone exports
are retained until session logout. Inactive FIFO cleanup and current native
microphone processing remain available. On the other tested stacks, recovery
unloads positively identified legacy modules. [Acceptance](research/2026-12-10-headset-audio-routing-acceptance.md).

The 0.14.0 packaging gate exercises the optimized app and audio helper.
One supplemental Ubuntu 26.04 reset-to-flat measurement missed the expected
level. Three focused checks and a full subsequent run passed.
[Recorded levels and limits](research/2026-12-10-headset-audio-routing-acceptance.md).

The [PRO X 2 spatial reference](research/2026-12-11-pro-x2-spatial-reference.md)
captures vendor render differences across effect states, stream sizes and
isolated channels. Private Linux transports retained all tested 5.1 and 7.1
inputs. An independent Rust experiment produced directional binaural output
from open measured filters. Spatial playback remains outside the shipped app.

Published 0.14.1 corrects the PRO X 2 live EQ selector and receiver error
reporting. Its nine public assets, exact source and runtime were checked
independently. The physical transaction covers one gain change and exact
restoration. [Release acceptance](research/2026-12-11-0.14.1-release-acceptance.md).

Published 0.16.0 passed independent verification of all nine downloads, 35
private audio cases on each of three stacks, and 23 native desktop flows.
Private X11 and KWin sessions verified foreground matching with generated
windows. [Release acceptance](research/2026-12-11-0.16.0-release-acceptance.md).
