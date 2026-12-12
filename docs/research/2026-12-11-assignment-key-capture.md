# Focused assignment key capture

The saved Assignments editor uses the macro recorder's physical-key mapping
for manual input, output and modifier chord capture. Capture is active only
in its focused dialog. Escape or any focus loss cancels, including a loss and
return of focus in one frame. Keyboard events in the dialog stay out of profile
shortcuts and clipboard handling. The captured key stays consumed until release,
including any repeat events after the dialog closes.

The desktop library folds keypad keys into their main-keyboard equivalents and
exposes modifiers without distinguishing left from right. Capture uses the
number-row codes and represents Ctrl, Shift and Alt with their left-side codes.
Enter keypad or right-side modifier codes directly in the numeric fields. The
numeric chord editor continues to accept the full saved format.

Capture fills a form field, **Save binding to draft** adds to the profile
editor, and the ordinary save persists the existing binding format.
The saved profile schema and IPC are unchanged.

Rust coverage verifies physical-key precedence, focus cancellation, and held
Ctrl+S and Ctrl+K across separate frames. Single-key fields reject modified
keys and capture ignores repeats and missing physical key codes. The 24-command
desktop fixture passed on X11 and Weston Wayland. It exercised input and
output capture, Escape, Ctrl+S as chord input and the explicit profile save.
The saved profile contained the expected two bindings, with one save request
and zero device writes. Strict library Clippy and workflow lint also passed.
Physical assignment triggers remain open.

The 25-command fixture also passed on both desktops with the HID++ device
button table present. It confirms one automatic inventory read, one saved
profile and zero native mapping requests. [Button mappings](2026-12-11-assignment-controls.md).
