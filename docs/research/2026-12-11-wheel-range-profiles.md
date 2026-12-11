# Save steering range per game

Open the wheel's **Device** page. Enter a value in **New range**, choose
**Use range in profile**, then **Save profile**. To send that saved range
immediately, choose **Apply saved settings**. The live range and the
profile draft remain independently visible.

Use **Make active** on a profile to make it the desktop fallback. Save a
range for the same wheel in both this profile and the application's linked
profile. Enable **Apply saved steering range when active** in the linked
profile. After focus settles, Logilux sends the game's saved value. When
focus leaves the game, it sends the desktop fallback's saved value.
Enabling a persistent profile stops game-driven switching. Both values
must fit the driver's bounds before automatic activation. If the
fallback becomes incompatible during play, Logilux keeps the last
compatible fallback for restoration.

The same bounded worker handles explicit and automatic adjustments. It
revalidates the driver, device identity and current range before a write,
and verifies the requested range by rereading the same connection. While
an application profile owns the range, its restoration takes priority.
The driver must grant write access to its sysfs range. G PRO and RS50
retain their desktop-mode restriction. Physical acceptance remains open.

Schema 8 adds an optional steering range and an independent application
opt-in, which defaults off for existing, copied and imported profiles.
**Save edited copy** and draft recovery exports also reset the opt-in
and preserve the saved steering value.
IPC 20 updates both app and daemon together. The schema guard prevents an
older build from opening a state database already opened by schema 8.

The generated G920 driver test covered manual Apply with an exact saved
revision, an out-of-range fallback, focus transitions and restoration
after a fallback edit. The private X11 and Weston Wayland fixtures each
saved the profile without changing the displayed live range, then sent
one explicit Apply for its saved revision. The prior wheel range, pedal
and readback fixtures also passed on both backends. Together the ten
desktop runs exercised 146 commands. The Rust suite passed 793 tests
with all features and 608 with default features disabled.
