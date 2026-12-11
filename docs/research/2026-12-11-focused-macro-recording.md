# Record a keyboard shortcut in the Macro editor

Select or create a macro, choose **Record**, and press the keys while
Logilux has focus. **F11** or **Finish recording** appends the sequence
to the existing draft. The editor displays the resulting press, release
and delay steps before **Save macro** writes them. **F12** or **Cancel
recording** discards the capture. Focus loss, leaving the editor,
minimizing, or exceeding the time or step limit also discards it.

The recorder uses the physical keyboard codes delivered to the Logilux
window. It supports the main keyboard, navigation keys, F1–F24 and Ctrl,
Alt and Shift combinations delivered by the desktop. Unmodified F11
and F12 control recording and are omitted from the sequence. Modifier sides and
some keypad keys are normalized by the window input API. Timing follows
UI event delivery. The recorder skips repeat events, text composition,
clipboard payloads and unsupported keys. A key held
when recording finishes receives a release so playback can finish cleanly.
[Window keyboard events](https://docs.rs/egui/0.38.0/egui/enum.Event.html#variant.Key)
· [Linux key definitions](https://github.com/torvalds/linux/blob/v6.18/include/uapi/linux/input-event-codes.h)

Recording runs in the editor and uses the existing macro format.
Device-selected capture, mouse events, hardware triggers and physical
playback acceptance remain open.

The private X11 and Weston Wayland fixtures each ran 23 commands. Both
discarded a recording with F12, kept one with F11, captured Ctrl+K and Ctrl+V as keys,
verified a timed gap and saved the exact appended sequence. Regular
copy, cut and paste passed on both desktops. The Rust suite passed 797
tests with all features and 608 with default features disabled.
