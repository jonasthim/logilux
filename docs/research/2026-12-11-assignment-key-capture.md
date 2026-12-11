# Focused assignment key capture

The saved Assignments editor uses the macro recorder's physical-key mapping
for manual input, output and modifier chord capture. Capture is active only
in its focused dialog. Escape cancels. Keyboard events handled while the
dialog is active stay out of profile shortcuts and clipboard handling. Keys
that the desktop cannot map can still be entered by Linux code. Chord capture
supports Ctrl, Shift and Alt with one physical key. The numeric chord editor
continues to accept the full saved format.

Capture fills a form field, **Save binding to draft** adds to the profile
editor, and the ordinary save persists the existing binding format.
The saved profile schema and IPC are unchanged.

The Rust test verifies physical-key precedence and rejects repeats, missing
physical key codes and modified keys in single-key fields. The 24-command
desktop fixture passed on X11 and Weston Wayland. It exercised input and
output capture, Escape, Ctrl+S as chord input and the explicit profile save.
The saved profile contained the expected two bindings, with one save request
and zero device writes. Strict library Clippy and workflow lint also passed.
Physical assignment triggers remain open.
