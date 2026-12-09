# Upgrade, automatic read and resize acceptance

Unreleased0.8.4 candidate. Source branch `fix/upgrade-autoread-resize`; no1.0 claim.

## Service build and upgrade boundary

- Same-protocol older/missing client metadata profile writes reproduced accepted
  before correction; IPC8 rejects them before dispatch. Current package/version
  metadata and version1 bootstrap information/idle shutdown are explicit.
- Five end-to-end old/new/active/unknown cases initially failed. Ten private
  process cases now pass, including concurrent clients, final legacy inspection
  after socket quiescence, rollback, abandoned recovery, actual upgrader SIGKILL
  and refusal to restart a socket that replaced the reviewed peer.
- Legacy idle requires explicit empty/Stopped voice and present null macro status.
  Unknown values are preserved for explicit user action. A newer/unknown-order
  build is never automatically replaced. Current conditional shutdown rechecks
  real macro/voice job activity atomically in dispatch.
- Partial response reads extended60ms to300ms before correction; the absolute
  management read deadline test passes. Management connect/lock/startup is bounded.
- The original AppImage path/arguments are used; a timed-out wrapper's child
  survived before correction and now exits with its owned startup group. A newly
  exported or live peer is preserved; its work may belong to another window.
  Actual packaged AppImage extraction lifetime remains for artifact acceptance.
- Typed reachable hardware errors keep service connectivity; older active/unknown
  work shows explicit reviewed-peer Restart. Waiting/failed/upgrade state is
  shown before empty gear/profile creation. Dirty drafts survive the upgrade
  prompt and matching snapshot. Failed mutations are never replayed.

Full336/headless244 Rust tests, strict Clippy/fmt and optimized desktop build pass.
A7-command synthetic native Restart flow passes on private X11 and Weston Wayland:
one explicit Shutdown, no settings writes/capture, original fixture state removed.
It simulates a matching peer winning the startup race, keeping all inventory
synthetic. Logs/images: `target/service-upgrade-ui-{x11,wayland}`. No installed
daemon or live microphone was restarted. Physical CachyOS upgrade acceptance is
not claimed; the user's earlier manual restart confirmed0.8.3 BRIO discovery only.

## Hotplug monitor baseline

Processed udev worker tests and11-command no-HID BRIO UI flow passed at the
initial319/full229/headless boundary. Later acceptance for automatic reads and
resizing follows below; final review/CI and all9 published artifact checks remain.

## Automatic getter boundary

Delivery audit reproduced a fast coalesced remove/add with unchanged device ID
retaining old values. Bounded topology paths/nodes now retire matching camera
and HID receiver/child epochs before the settled inventory. Component ancestry
keeps USB port 1-2 distinct from 1-20. Overflow or monitor loss invalidates all
cached observations conservatively. Automatic getters wait for the fresh
inventory; drafts remain intact. Added regression cases pass in the full suite.

An unrelated inherited APPIMAGE could also launch a terminal as the daemon.
The launcher now requires the current executable's directory to belong to
APPDIR/usr/bin before reusing APPIMAGE. Native and own-extraction regression
cases pass, including a removed extraction executable.

Five fake-clock scheduling regressions and initial epoch allocation failed before
implementation; all pass. App cases cover dirty-draft/no-toast success, late and
duplicate old reply rejection, new pending request ownership, user-action
priority/unsupported getters and actionable bounded permission details. The
permission message initially disappeared and is now retained until success or
connection retirement. The service dispatches the distinct AutomaticReadDevice
intent only through CameraControls/ProbeDevice; it never applies settings/captures.

Full346 tests, strict Clippy/fmt/release build;15-command automatic camera/headset/
HID++/unsupported/reconnect/draft native flow passes X11 and Weston Wayland, with
no manual getters, saves, setters or capture. Existing41 recovery/11 BRIO pass
both;27 input/26 retry and221-command/80-image matrix passX11. Matrix invocation
first lacked its nested output directory; correcting caller setup preserved all
app assertions. Native outputs are `target/automatic-read-ui-{x11,wayland}`,
`auto-device-read-{x11,wayland}`, `auto-brio-{x11,wayland}`, `auto-input-x11`,
`auto-restart-x11`, `auto-native-matrix`. All report clean owned-state teardown.
Physical hardware automatic reads remain unaccepted; no installed daemon changed.

## Native resize boundary

Old source failed an actual private Openbox east drag (expected1360×800, actual
1280×800). Eight direction/primary/max/fullscreen/interior unit checks pass after
explicitly handling egui texture deltas and its initially noninteractive Area
sizing pass. Native Session failed-WM cleanup reproduced before implementation
and now passes among6 helper cases.

Seven pointer-driven checks pass on each private Openbox and Weston desktop:
east edge, SE/NW corners,940×640, max-edge suppression, Restore and Close. Wayland
geometry is read from actual xdg_surface commits and rendered titlebar position;
exactly4 native xdg_toplevel.resize requests are required, so the maximized drag
cannot silently issue an ignored resize. XConfigure is used for initial placement
only, never to supply a resize assertion. All operations are Snapshot requests;
owned state/processes are cleaned and no host input/camera capture occurs.

Weston's missing legacy WM_NAME required the existing largest-owned-visible-window
selection strategy. X server pointer movement initially did not reach the client;
position/root-field or the established C XTest driver alone did not resolve it.
Disabling the private desktop shell startup animation did. Native min then failed
at350×1 despite the actual940×640 protocol hints. Pinned winit's one-point resize
increments clamp interactive minimums while excluding max/fullscreen/tiled states;
that native regression now passes. Outputs: target/native-resize-{x11,wayland}.
Extracted local Weston15 helper emits cursor/input-method and shutdown-layer
warnings; geometry/input/app closure assertions pass. This remains reference
Weston acceptance, not KWin/GNOME physical acceptance.

## AppImage artifact regression

The actual local candidate exposed a shared content-addressed extraction cache,
which mocked launcher tests could not establish. The daemon now gets a private
0700 cache and fixed-argument shell supervisor, independent of client lifetime
and inherited NO_CLEANUP. An ordinary-user disposable Arch container verifies
parent exit, separate daemon executable cache, second client, explicit Stop and
owned directory removal. Published Ubuntu-baseline artifact acceptance remains.
See the [installer acceptance](2026-12-08-device-access-acceptance.md).

## Review fix pass

An in-flight getter now drains queued topology before delivery, invalidates the
observations and rejects the pre-change result. Conservative rejection can add
one retry for a simultaneous unrelated interface change. An all-timeout HID++
scan is an error; a responding receiver with no children still retires old units.
Ordinary client connect/write/read share an absolute eight-second deadline,
including a full Unix listen backlog and partial response chunks.

A proven owning logilux.service retains the handoff through a private marker.
The upgrader waits for the old PID to leave, uses idempotent Start, preserves
Enable state, and verifies the replacement package/IPC handshake. It never uses
manager Restart to stop a concurrent replacement. A different installed binary
is refused before shutdown; cross-install AppImage/source takeover is not
transparent. Backend/handshake regressions pass; actual enabled-manager upgrade
acceptance is required in the disposable hosted CI user before publication.

The reviewed source freeze passes381 Rust/269 headless tests and strict Clippy/
formatting. The15-command automatic-read flow passes X11 and Wayland; the
seven-command explicit upgrade flow passes X11. The41-command recovery flow
passes both backends with the actual isolated clipboard checks intact. All
fixtures report completion, no physical writes and cleaned private state.

The local AppImage lifetime check once observed the executable gone while the
owned extraction directory still existed. Its wait condition watched a file
inside a recursively deleted tree rather than the cache root it asserted.
Diagnostic repetitions did not reproduce a persistent cache. The test now waits
for that full root to disappear within the same five-second budget, preserving
the complete-cleanup assertion. This does not change daemon code or claim
SIGKILL cache cleanup.

Review rulings retained for1.0: background getter requests still contribute to
the global pending count and can temporarily disable Save/Discard; activation
still triggers the misc subsystem more broadly than uinput alone. Documentation
and CLI-help corrections were included under the contributor requirement to
document shipped behavior in the same change. Physical active-seat/macro/device
and host-compositor acceptance remains separate; published artifacts and distro
installation/removal remain mandatory. EQ, preview and complete vendor behavior
are still unfinished in the standing1.0 goal. None of these synthetic checks
establishes vendor equivalence.

First hosted-manager attempt stopped during temporary user creation, before the
old daemon launched: useradd exceeded25s. The fixture now reports only its owned
process tree/wait channels on timeout and recovers a partially created account
for cleanup. This is diagnostic work, not successful manager-upgrade evidence;
the actual handoff remains a publication gate.

The diagnostic run located useradd blocked in kernel filesystem IO
(folio_wait_bit_common), with no child process. The fixture now skips login-log
initialization and skeleton-home copying and creates its exact empty0700 owned
home itself; neither skipped operation is part of the service-upgrade contract.
The existing command deadline and all real manager/socket/Stop assertions remain.

The5141f99 package run passed installation/removal on Ubuntu22/24, Fedora and
Arch, effective administrator override checks, actual ordinary-user native/
AppImage GUI flows, AppImage lifetime and successful private-cache root setup.
The final head and actual managed upgrade still need green CI.

The hosted enabled-manager upgrade now passes at e2ba3d6: old0.8.3 runs from a
deleted inode, the replacement is owned by the same enabled user unit, socket
credentials identify its new MainPID, and systemctl stop removes its socket.
The remaining Rust CI failure was exact OCR targeting of the visible Copy report
button in the separate43-command Wayland clipboard flow. The same verified
button crop is now used there. Local continuation then exposed inversion merging
Import with its border; original-image OCR reads the exact word. The harness now
tries that original rendering when normalized exact matching fails, retaining
exact token/line matching and real pointer/clipboard assertions. All43 commands
pass locally with clean state, no physical writes and actual UTF-8/JSON clipboard
checks. Product rendering is unchanged; final-head CI is still required.
