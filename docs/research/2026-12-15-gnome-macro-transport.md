# Draft GNOME Wayland text macro transport

In the draft build, the Macros page installs the bundled **Logilux Text Macros** GNOME Shell
extension into the current user's extensions directory. Sign out and back in
so GNOME Shell discovers it, then enable it from GNOME Extensions. The existing **Allow text playback** action then asks
GNOME Shell for permission. The Shell prompt assigns the grant to the
requesting session bus connection. The consent dialog shows the executable
path reported for that connection by the local D-Bus service and kernel. Denying the prompt keeps playback
unavailable. The connection ending, disabling the extension, revoking
access, or screen lock clears the grant.

The Rust worker sends ordinary Unicode text to the compositor input method
in chunks and sends Return and Tab as keys. The extension requires a
focused input-method target and checks that the foreground window still
matches. Logilux stops a subsequent text step if the window changed after
playback began. The extension declines password and sensitive input fields.
Text-only macros use the Shell connection without `/dev/uinput`; a mixed
macro uses the existing virtual keyboard for explicit key steps.

Some Wayland clients do not expose an input-method field. Those fields
cannot receive this route. GNOME Shell's focus state is an internal API
checked on the declared versions. General compositor and application
coverage remains open. See [the input-method experiments](2026-12-14-wayland-text-portal.md).

In nested GNOME Shell 46.2, the actual Logilux service saved and ran a
text-only macro in a native Chromium Wayland editor. The test denied and
then granted permission, replaced the selected text with the full Unicode
payload, and measured a real Return. It rejected a foreign D-Bus connection.
A second macro changed focus during a delay after its first text step. The
service stopped before typing the next step and left the second browser
window unchanged. Revoking permission prevented another run. The fixture
used a private desktop and no `/dev/uinput` or physical device.

A separate headless GNOME Shell 50.1 session ran the same Logilux service
against a native GTK 4 editor. It denied and granted access in the Shell
prompt, replaced the selected text with the full Unicode string, rejected a
second D-Bus connection, and refused playback after revocation. This case
used a generated editor. It refused a password field, and a simulated
Shell lock-mode transition ended the grant. After leaving lock mode,
playback required new consent. The fixture did not exercise a physical
lock screen. KDE's existing private portal tests and the
GNOME installer tests also passed locally.

## Delivery timing review

The Shell checks the grant, focused window and input context before each
request. Mutter queues text commits and virtual key events on the seat, so
the destination at delivery can differ from the checked field. Both
supported branches run the Mutter event filter before filters installed
later by an extension. GNOME playback remains in a draft while this
race is unresolved. The draft also rejects Shell modal focus and both
sensitive-input hints.

A separate test confirmed that the queued text event can be processed on
an explicit input focus. The event queue also receives physical events
from the input thread. Draining and reinserting those events can change
input ordering, and the test does not establish a safe production path.
Return and Tab also need a delivery-time target check and an ordering
check across text fields. [Mutter event queue](https://github.com/GNOME/mutter/blob/46.2/clutter/clutter/clutter-event.c)
· [Mutter event routing](https://github.com/GNOME/mutter/blob/50.1/src/core/events.c).

## Focus changes during dispatch

Two native GTK 4 editors ran in disposable GNOME Wayland sessions. Each
editor received its control string while focused. With a focus transfer
between queueing the commit and dispatch, the original editor still
contained its control string and the destination was empty on both
GNOME Shell 46.2 and 50.1.

The GNOME Shell 50.1 test also ran the draft Rust service with its normal
consent flow. A test-only focus transfer made the service report one
completed cycle and 42 events. The original editor contained only the
earlier control text and the destination was empty. In a separate
compositor fixture on the same version, a queued Return reached the
destination editor while the original editor recorded zero Return presses.
The fixtures used generated text and an isolated display.

The GJS direct-call probe resolved the abstract `Clutter.InputFocus`
virtual and reported that `commit_text` had no implementation on that
class. Mutter exposes event processing on a focus object, while its
input-method event constructor and synchronous focus commit are outside
the public headers for these versions. The draft needs a delivery path
that binds both text and special keys to the intended input context.
[Mutter 46.2 input method](https://github.com/GNOME/mutter/blob/46.2/clutter/clutter/clutter-input-method.c)
· [Mutter 50.1 input focus API](https://github.com/GNOME/mutter/blob/50.1/clutter/clutter/clutter-input-focus.h).
