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

## Hotplug and remaining work

Processed udev worker tests and11-command no-HID BRIO UI flow passed at previous
319/full229/headless boundary. Automatic control reads, epochs, resizing/native
input acceptance, final review/CI and all9 published artifact checks remain.

## Automatic getter boundary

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
