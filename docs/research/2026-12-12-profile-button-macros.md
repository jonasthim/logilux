# Profile-controlled HID++ button macros

The development build stores each binding by device ID and HID++ control ID.
Import and duplication preserve those bindings and reset automatic arming.
Profiles opt in explicitly. The service chooses the persistent override,
the ready foreground application's profile or the selected desktop fallback.
A foreground profile with arming off restores the preceding profile's buttons.
Every press checks the current saved profile before dispatch. The service
reuses the existing saved-revision macro validation, Linux input worker and
per-button restoration journal.

The service arms at most one missing control each profile pass, with a shared
300 ms hardware deadline for that attempt. Each endpoint has one passive
observer. Releases cancel only their own while-held tokens, and a toggle can
stop playback only from the same trigger. The worker serializes macro output.
The profile can finish arming its other bindings while that worker runs a
button-triggered macro. Outgoing restores retry independently of the incoming
bindings. Stop reads the effective saved revision so a just-saved revision
stays paused even if the next profile tick has yet to see it.

The IPC 22 candidate passed in CachyOS 7.3.8, CachyOS LTS 6.18.67 and Debian
13 6.12.117 guests. They armed three saved controls across two devices,
including two controls on one endpoint, and delivered generated Linux input.
An identical macro on another trigger left the active toggle running. Switching
to a persistent profile released a held Ctrl and restored the old mappings.
Stop preserved the restored settings until the saved opt-in changed. Removing
one emulated device left the other active. A separate two-slot fixture
restarted the daemon, recovered and rearmed both saved receiver units before
an explicit probe, preserved the replacement unit's flags and rearmed the
original on its return. The recovered device became available to the assignment
reader with the restored flags.

The X11 and Wayland desktop fixtures checked stage, Save, Discard, removal
and opt-in. The foreground profile preference ordering has unit coverage,
and the private X11 daemon fixture still matches executable and Steam app
links and recovers after display loss. The optional X11 guest test combines
real executable focus changes and emulated HID++ in one kernel. The linked
window change releases the desktop macro's Ctrl and the next press plays the
linked macro. An unrelated window restores the desktop binding. A separate
CachyOS guest ran the same transitions with private KWin Wayland and two native
Wayland clients. The emulated HID++ button reached the daemon through kernel
hidraw, and the fixture observed the app's key pair and the restored desktop
macro through kernel uinput. It verified Ctrl release during the switch and
confirmed that KWin was still running after the final key event. This case used
a local variant of the guest fixture. Physical receiver and device acceptance
remain open.
[Guest and desktop commands](../../CONTRIBUTING.md#kernel-level-macro-playback).
