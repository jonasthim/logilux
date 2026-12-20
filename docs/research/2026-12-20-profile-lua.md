# Profile Lua scripting

The public G-series Lua API identifies `OnEvent` as the profile callback and
documents named macro playback, cancellation, timing and script logging. The
initial Rust implementation reproduces those exposed behaviors through the
existing profile and macro service. [G-series API reference](https://douile.com/logitech-toggle-keys/APIDocs.pdf).

The service starts a separate Lua 5.4 helper for the selected, foreground or
persistent profile after a short settle interval. The helper is restarted when
the active profile or saved script source changes. The interpreter preserves
its Lua state across activation and deactivation. The callback receives the
profile event and nil hardware arguments. The helper uses a text-only source
loader and a restricted Lua environment. File, OS, debug, package and coroutine
libraries are not loaded. The source limit is 64 KiB, Lua allocator limit is
8 MiB, and the parent enforces an activation deadline and a short deactivation
cleanup deadline even if a Lua library call is blocked. Output and pending
macro requests are bounded. The helper stays available while a profile is
active, with deadlines applied to callbacks and no cumulative CPU-time
expiration while idle. The local script log retains at most 32 KiB.
[mlua runtime API](https://docs.rs/mlua/0.12.3/mlua/struct.Lua.html).

`PlayMacro` locates an existing saved macro by an exact unique name in the
local library. It uses the normal revision, permission and macro cleanup path.
Calling it for the same running script macro can queue up to eight repeats.
Saved names use the shared 80-character validation. A received AbortMacro
prevents starting an earlier queued repeat.
An unrelated active playback is not interrupted. `AbortMacro` or leaving the
profile cancels only the script-owned playback and queued repeats. The helper
rejects new macro starts during loading or profile deactivation. Delay-only
macros do not need a virtual input device. Hardware G-key and mouse-button
callbacks, direct key and mouse APIs, mode events and broader SDK functions
remain open. The supported lifecycle callbacks are bounded to five seconds
for activation and 200 ms for deactivation.

Profile schema 13 stores the optional Lua source and its opt-in. The service
protocol 38 reports the active script phase, recent log and failure. Import,
duplicate and edited-copy operations preserve source and disable execution.
The desktop editor enables, edits or removes a script through the regular
profile Save action. Support reports remain allowlisted and do not include
script source or log text.

## Verification

Rust tests run both lifecycle callbacks in the same interpreter, verify the
formatting, elapsed time, memory limit, cancelled and timed-out callbacks,
and the missing filesystem and process APIs. All 1,194 combined workspace
tests passed (71 ignored), as did Clippy. The store test verifies enabled
source roundtrip and disabled imports and copies. An integration test starts
the real daemon in private state, enables a saved script, verifies the exact
activation and deactivation log, and cancels a script-owned delay-only macro.
A manually started delay macro continues after a script calls AbortMacro.
The test emits no input events and needs no virtual keyboard. It also checks
that an infinite deactivation callback reports its time limit and the daemon
remains available. The integration also verifies separate loading and activation time budgets
with four seconds of work in each phase, plus the full loading, activation
and deactivation message allowances and playback of an 80-character Unicode
macro name. A service unit test checks that a pending abort cannot start a
queued repeat.

The private X11 application profile test uses genuine foreground windows and
verifies the script activates, deactivates, restarts on re-entry, follows a
persistent fallback override and stops after disabling the saved script.
Native X11 and Weston Wayland fixtures each edit the source, enable, save, confirm the
synthetic status, remove and save the script without running a hardware macro.
The fixtures exercise the UI separately from the actual daemon helper test.
The script link sits beside the name field to avoid adding width to the profile
toolbar. A native 101-command profile switch regression test locates the name
label, exercises multiple renamed drafts and confirms the existing save and
switch behavior with zero errors.
Physical G-key and mouse scripting remains unverified.

![Synthetic active Lua script](../images/profile-scripting/active-lua.png)

Named macro lookup reads at most two exact-name matches, preserving duplicate-name rejection. Queued playback checks the saved revision by ID. Unit and executable-daemon coverage checks queue saturation, sequential completion and revision invalidation.

A callback output batch processes queued replay once. An abort in that batch discards earlier queued repeats before an explicit playback command can accidentally start one.
