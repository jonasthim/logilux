# Camera reconnect from the installed desktop

An Arch guest on CachyOS 7.3.8 installed the development Arch package that
updates Gear's connection hint. The desktop and its service ran under an
ordinary signed-in user on X11. The USB gadget used the BRIO 4K Stream
Edition identity, the Linux `uvcvideo` driver and generated Motion-JPEG
frames. The guest had no physical USB or audio devices.

Gear started empty. Attaching the gadget added one BRIO and showed a verified
read without clicking Refresh. The Image page showed its brightness control
before capture started. The previous Gear copy advised users to refresh even
when this same device had already appeared and been read. The new copy explains
automatic detection in the empty view and next to an existing device. The
count reads **1 device detected** for a single connected device.
[Empty Gear](../images/automatic-gear/empty.png) ·
[Automatic discovery](../images/automatic-gear/detected.png).

After the user started preview, disconnecting the gadget removed its V4L2
nodes, cleared the picture and released the service's preview session. On
reconnect, the same Image page automatically read brightness again and left
the preview off. It showed frames after an explicit Start. Stop released the
second session. The saved profile was unchanged. The guest recorded udev
add and remove events for the video nodes throughout the session.
[Restarted preview](../images/automatic-gear/reconnected-preview.png).

The empty Gear copy and single-device count also passed private X11 and
Wayland fixtures. Those fixtures used synthetic service replies. The installed
Arch reconnect check exercised the native kernel and service together with
generated video. Physical webcam reconnect remains open.
