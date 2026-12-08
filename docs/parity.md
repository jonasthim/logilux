# Logilux feature ledger

User target: a full Linux G HUB equivalent, implemented in Rust. This ledger records the current increment without declaring that target complete. Vendor reference: public Windows G HUB2026.8.1032159, build894860. A Windows 11 reference VM now runs G HUB2026.8; its installed app.asar matches the previously analyzed artifact by SHA-256. Guest Additions7.2.22 and resolution changes are verified. The PRO X2 receiver was temporarily passed through with explicit authorization: G HUB recognized it, microphone controls were inspected, Blue VO!CE was restored off, and the receiver returned to Linux.

| Feature | Implementation | Evidence / remaining work |
|---|---|---|
| Native Linux desktop | Implemented, system clipboard verified on X11 | Rust egui/eframe, actual Xvfb render inspected; X11 tested, Wayland build enabled but compositor acceptance pending |
| Local device service | Implemented | Private directory/socket, peer credentials, instance lock, bounded IPC, signal shutdown; real socket tests |
| Device discovery | Implemented | Sysfs HID discovery and stable composite identities; actual PRO X2/StreamCam detected |
| Device catalogue | Partial | 150 normalized models; classification/capability facts only, not 150 supported adapters |
| Profile CRUD and selection | Implemented | Save edited copy preserves current edits under a fresh identity, including after conflicts; exact saved-content/next-revision confirmation required for ordinary and copy saves; older acknowledgements cannot rewind newer editor content. SQLite transactions/revisions, empty first launch, reopen/restart, manual activation; Save/Discard/Keep dialog for editor switching, exact save acknowledgement and draft-preserving failure/race tests |
| Profile import/export | Implemented, including offline draft recovery | Local draft-copy JSON uses fresh identity and the1MiB import bound; saved exports remain distinct. Schema5 JSON (legacy1/2/3/4 accepted), database5 rejects old writers, identity preserved, duplicate IDs rejected, 1MiB individual and 8MiB aggregate capacity |
| Application profiles / persistent override | Partial | Global override and duplication implemented from focused vendor action comparison; foreground detection/automatic selection unfinished |
| PRO X2 battery | Hardware read verified | Native Rust getter succeeded on046d:0af7; last reading displayed |
| PRO X2 sidetone / sleep | Implemented, setters unverified on hardware | Version-aware read/modify/write with parameter readback; actual getter values observed; no setting changes sent during QA |
| PRO X2 five-band onboard EQ | Implemented, setters unverified on hardware | Actual getter descriptors; 253-byte payload/5-frame goldens match pinned public sources; active write/readback path; no flash writes/acoustic equivalence claim |
| Other headset adapters | Partial | Generic HID++2 battery/lighting where advertised; other headset controls and physical acceptance remain |
| StreamCam image controls | Implemented, setters unverified on hardware | Native V4L2; 17 actual controls read; kernel ranges/menu holes/inactive flags respected; explicit write/readback path |
| Camera capture/preview / HDR / EIS | Unfinished | No video captured during QA; capture and vendor-specific controls need implementation |
| Shareable support diagnostics | Implemented | Local preview/copy with allowlisted version/count/model/USB/probe metadata;64-device bound; private strings and raw diagnostics excluded; stale status labelled |
| Linux output audio volume | Implemented | Typed bounded pactl adapter, structured inventory parsing; host inventory read, no volume changes during QA |
| Live playback/microphone DSP | Partial | Live Rust microphone pipeline with12 recovered PRO X2 presets, parametric EQ, stationary NR, gate, compressor, de-esser/de-popper and measured limiter through PipeWire; synthetic routes verified, playback unfinished |
| Blue VO!CE / DTS / surround equivalence | In reconstruction | Exact APO binaries/protobuf schemas recovered; guarded synthetic native PCM baseline and bypass/HP/gate/limiter comparisons passed. Bypass and baseline repeat are byte-identical to their references. Rust first-order high-pass now matches all24,576 captured default enabled/disabled sample words. Default limiter also matches all24,576 captured output words, including overload and linked stereo gain. Twelve exact presets now drive functional independent Rust effects; complete chain equivalence and spatial playback remain unfinished; see the [measured reference](research/2026-12-07-native-dsp-reference.md) |
| Character voices | Implemented; DSP/persistence/native UI verified, virtual-route check pending | Off/Giant/Chipmunk/Robot/Radio in the Rust microphone chain; exact global bypass, arbitrary-read and spectral tests; saved/imported/reopened/IPC round trips retain the typed choice. 46-command native selection/save/explicit restart/Stop flow at both sizes; original effects, not vendor/person models |
| Macro editor/storage | Implemented | Step/repeat validation, optimistic revisions, clean/dirty drafts; Discard waits for pending operations; exact saved-content/next-revision confirmation, duplicate/clean/modal shortcut guards and draft-preserving failure/race tests |
| Manual macro playback / stop | Implemented, desktop input acceptance pending | uinput adapter, persistent output, cancellation, release cleanup and error status; fake-sink failure tests; no host input injected |
| Physical macro recording / while-held triggers | Unfinished | Needs evdev ownership, trigger lifecycle and user-visible permission flow |
| Mouse DPI / polling | Implemented for advertised HID++2 features, hardware verification pending |2201/2202 DPI and8060/8061 rates, runtime constraints and readback; receiver slot identities; quirks/other protocols/stage storage unfinished |
| Assignments / G-SHIFT | Partial | Typed saved key/chord/macro/text/program bindings; diversion/physical execution unfinished |
| LIGHTSYNC effects | Partial |8070/8071 zone discovery, Off/Static/Breathing/Cycle RAM setters where advertised; available readback checked; other effects/transports/sync and physical acceptance unfinished |
| Onboard memory profiles | Unfinished | Requires model-specific read/write and persistence validation |
| Racing/wheels/pedals | Unfinished | Catalogue facts only; protocol/calibration/force feedback adapters needed |
| Firmware update / pairing | Unfinished | No flashing or pairing commands; validation/recovery workflows needed |
| Lua / SDK / integrations | Unfinished | Public desktop boundary and UI surface identified; Rust runtime/SDK integration needed |
| Community / login / downloads | Unfinished | Local JSON sharing works; cloud auth/protocols/content integration unfinished |
| Linux packaging | Implemented | GitHub Actions builds x86_64 Debian/RPM/AppImage/portable archives and an AUR recipe on Ubuntu22.04 (glibc2.35). Clean install/GUI/removal checks on Ubuntu22.04/24.04, Fedora and Arch. Authored notes/checksums/provenance; AUR registry upload requires account/key configuration. No automatic permissions or startup changes |

Tests establish behavior at their stated boundaries. Mock input is not physical output acceptance; EQ payload agreement is not a vendor coefficient capture; capability names are not hardware support. Remaining source-backed work is tracked in [the next implementation plan](superpowers/plans/2026-12-07-full-parity-next.md).
