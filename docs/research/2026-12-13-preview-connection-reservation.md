# Webcam preview reservation after USB reconnection

The native service records the camera's USB instance when Start reserves a
preview. In the owned helper, the selected USB unit must still match that
instance before the V4L2 probe and again after the capture node is opened.
The existing file-identity checks keep the opened node paired with its device
number. If the connection changed, the worker reports a preview error. Refresh
Gear and use **Retry preview** to make a new reservation.

An isolated daemon check reserved a synthetic USB webcam, replaced its USB
sysfs directory and kept the same reported device ID before sending Hello.
The downloaded 0.39.0 daemon proceeded as far as probing for the replacement's
capture node. The candidate rejected the old reservation. Retry took a new
reservation and reached normal node discovery for the replacement. The test
had no physical video nodes and captured no frames.

The Rust regression checks replacement before probing, replacement while a
probe is in progress, and a fresh reservation on the new connection. A separate
native-helper fixture verifies the original connection argument after a
replacement before Hello and the updated argument on Retry. The private
desktop fixture completed 33 commands each on X11 and Wayland. It
verified the changed-connection error, Retry and generated frames after retry.
Physical reconnection during startup remains open.
