# Keep onboard profile drafting available during automatic reads

The hosted G-SHIFT desktop case missed **Edit G-SHIFT** when a background
read occurred near the click. The Device page required an entirely idle
worker even for editing and copying an already loaded onboard backup.
The 0.66.0 public AppImage reproduces the failure with a held synthetic
camera read. The fixture locates Edit G-SHIFT beforehand, waits for the
camera's automatic read and clicks the known control once. No editor opens.

The onboard workspace now uses the existing foreground-idle rule. Local
editing and clipboard exports can use the current verified backup while one
read-only automatic operation is outstanding. An explicit onboard refresh
can also queue behind that work. The UI continues to check the selected
connection and backup epoch, discards a draft when a refresh is requested,
and clears stale observations after a disconnect.

The corrected build passed 44 native commands on X11 with generated
format-5 sectors and 44 on Wayland with format-7 sectors. Each held the
first background read while opening the draft and a second background read
while copying the edited backup. The tests compared the exported sector
changes and CRCs, verified the original backup, discarded and recreated a
draft, and refreshed the original profile directory. Both runs issued two
onboard reads and zero Apply, Save or host-control writes. No physical
hardware was used.

![Draft opened while a generated device read is held](../images/onboard-background-read/edit-during-read.png)

Physical onboard writes and additional memory formats remain open.
