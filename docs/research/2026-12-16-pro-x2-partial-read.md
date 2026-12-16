# Verify partial PRO X 2 reads

The previous service rejected a headset read when the battery payload was
invalid, even when the receiver could return sidetone. A synthetic Centurion
transport reproduced the failure. The candidate kept the verified sidetone
and reported the battery as unavailable. If none of the settings can be read,
the service returns the original error. A broken transport or offline headset
still follows the existing failure path.

The service drops a prior battery percentage after a partial read that lacks
a current one. The desktop tracks which individual settings were verified.
The X11 and Weston Wayland fixtures started with a valid battery percentage,
then returned a partial response to **Refresh headset**. Headphones showed the
battery as unavailable and kept its sidetone, sleep timer and onboard EQ
readings. Each desktop ran 15 commands, including inspection of the
diagnostic and checks that no hardware setting changes were sent. The
screenshot uses generated headset data.

Protocol 34 can return a headset state with an unavailable battery. The
profile schema stays at 11. A private state-directory check installed the
public 0.64.0 service with protocol 33, created a profile and upgraded it with
the candidate. The same saved profile remained available, and the 0.64.0
client could not replace the new service with an older one. The test stopped
the private service at the end. No physical headset read failure was needed
for these checks.
