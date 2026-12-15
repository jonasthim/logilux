# Restart the audio session from Logilux

A CachyOS desktop kept the 0.27.0 WirePlumber component loaded after a
package upgrade to Logilux 0.45.0. Read-only probes of the regular PRO X 2
input found the running component lacked the microphone retirement marker.
The corresponding playback EQ probe still succeeded on the selected output.
The packaged 0.47.0 helper reported the same results in that session.

WirePlumber reads component configuration at startup. The missing policy
guidance now offers **Restart audio session…** for native installations with
systemctl available. After explicit confirmation, Logilux checks that the
current user session runs `wireplumber.service`, asks that user manager to
restart it if it is active, and checks for a different active PID. The next
Start checks the real effects graph. The AppImage retains its separate setup
and sign-in workflow. [WirePlumber configuration](https://pipewire.pages.freedesktop.org/wireplumber/daemon/configuration.html)

## Verification

The native X11 and Weston Wayland fixtures each completed 18 commands. They
opened the dialog after stopping the fallback microphone, then dismissed it
with Escape. A separate X11 run used a test command inside a private mount and
D-Bus environment. Confirming requested one restart of the already active
user unit and verified its new PID. A second confirmation exercised a
failed restart and displayed the failure. Neither run accessed a desktop
audio service.

An isolated PipeWire session loaded the old 0.27.0 component while the
0.47.0 development service ran. Effects first started on the virtual input
and the ordinary recording stayed dry. After Stop, replacing the component
files and restarting the private WirePlumber process let the same service
start Robot on the original input. The original source, recorder and audio
defaults were retained. Stopping the effect returned the recording to the
dry signal. The audio test used generated signals.

A disposable Arch guest with the CachyOS 7.3.8 kernel and WirePlumber 0.5.21
also exercised the actual systemd user unit. The X11 fixture completed 21
commands, including confirming the restart from Logilux. The user manager
replaced the old process and loaded the updated component. A generated Robot
signal then reached the original recorder on the original input, with the
input and output defaults preserved. The guest had no hardware audio
devices or network adapter.
