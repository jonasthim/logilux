# Installer-owned device access

The user requires installation to set up Logilux's own device-access policy.
Access inherited from Solaar or another application is not installation proof.
This addendum extends the current 0.8.4 delivery plan. Existing autonomous
implementation and release authorization applies; no design questionnaire.

## Approach

Ship active-session uaccess rules in native packages, and use an explicit,
one-shot administrator helper for portable installations. A permanently
privileged daemon and mandatory manual commands would contradict the request.
The GUI and user-session service remain ordinary user processes.

The policy covers Logitech USB/Bluetooth hidraw, Logitech USB video controls,
the catalogue's Yeti b58e:9e84 hidraw interface, and uinput for implemented macro
playback. Do not grant raw input-event access, raw audio-device access, world
write permission or group membership. Policy precedes systemd seat-late rules.
Load uinput at boot and attempt activation during installation. Do not unload
it on removal. Active-seat ACLs are managed by logind; installed policy does
not establish access from SSH, an inactive seat or a sandbox.

Native files: /usr/lib/udev/rules.d/60-logilux.rules and
/usr/lib/modules-load.d/logilux.conf. Native post-install hooks reload rules,
load uinput and trigger the relevant interfaces, without starting Logilux.
No running udev in an offline container is a deferred-activation result, not a
failed file installation or a claim that ACLs were applied.

Portable setup writes fixed /etc paths with the same basenames as native
policy: 60-logilux.rules and logilux.conf. One effective precedence chain means
normal administrator masks apply to both installation formats. Only exact known
installer revisions may be updated; custom regular files are preserved. Setup
skips /etc files when current native files suffice,
respects administrative masks/overrides, refuses symlinks, and atomically
replaces only its own files in root-owned directories. A command-line root
helper accepts no destination or rule-content arguments. Use absolute trusted
system-tool paths and bounded activation commands. Never elevate the GUI,
user-session service or daemon RPC. AppImages elevate a trusted system shell first; that root process establishes
a private0700 extraction directory before invoking the original launcher. The
source launcher is used only when the executable belongs to its AppDir. The
private administrator cache is removed after the fixed helper returns.

The user installer invokes setup normally. GUI Gear and Settings expose
"Set up device access" when Logilux's policy is missing/outdated; only an
explicit click opens authentication, through pkexec in a separate thread.
Cancellation/failure is actionable and retryable; device reads and live audio
continue. Successful setup requests a fresh inventory and automatic getter
refresh. A terminal sudo fallback belongs to the installer, not GUI onboarding.
Removal preserves shared portable system policy and personal state.

## Verification

Use temporary filesystems for policy precedence, idempotent install, masks,
symlink refusal, fixed destinations, and tool failure/deferred activation.
Packaging tests must prove policy/module files and install hooks are in DEB,
RPM and AUR, and that the ordinary user installer requests setup. Validate
actual packages in disposable containers without host device access. Native
GUI checks prove setup discovery and cancellation while preserving drafts.
Do not install rules, trigger udev or load modules on the development host.
Record synthetic versus real active-seat acceptance separately.

References: [logind active-seat ACLs](https://www.freedesktop.org/software/systemd/man/latest/sd-login.html),
[kernel uinput](https://kernel.org/doc/html/latest/input/uinput.html).
