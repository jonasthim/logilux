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
Start checks the real effects graph. [WirePlumber configuration](https://pipewire.pages.freedesktop.org/wireplumber/daemon/configuration.html)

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

## Reload the AppImage setup

The Settings card offers the confirmed restart after the staged files match
the AppImage and the native policy check finds no conflicting system copy.
On confirmation, Logilux checks the files again and requests a user manager
configuration reload. The reload runs the manager's environment generators.
Logilux checks the effective user manager environment for the exact staged
configuration and LADSPA paths. It then asks systemd to restart the active
PipeWire and WirePlumber units in one transaction, including PipeWire’s
PulseAudio service if it is running. Logilux checks that each targeted unit
reports a new active process. If either path is missing, Settings offers
sign-in guidance and keeps the current audio services running. [systemd environment generators](https://freedesktop.org/software/systemd/man/latest/systemd.environment-generator.html) · [systemd D-Bus manager interface](https://www.freedesktop.org/software/systemd/man/latest/org.freedesktop.systemd1.html).

In an isolated Arch guest with systemd 262.2 and WirePlumber 0.5.21, the
user manager gained both portable paths after reloading. Restarting only
WirePlumber exposed the policy marker, but the original PipeWire server
still searched its old LADSPA paths and failed to load the staged DSP.
This guest had no native Logilux policy or DSP installed.

Restarting all three active user services gave the new PipeWire process the
staged LADSPA path. A generated 375 Hz input through the kernel ALSA loopback
device recorded as 438.92 units before Start. Robot added 305 and 445 Hz
sidebands at 164.59 and 164.61 units. Stop removed both sidebands and the
375 Hz level returned to 438.92. The regular source, its recorder and the
available endpoints stayed the same throughout effect Start and Stop. The
recorder was opened after the restart. The guest used emulated ALSA hardware
and had no physical audio devices or network adapter.

The synthetic X11 and Weston Wayland Settings fixtures verified that an
outdated setup must be updated before the restart is offered. Each dismissed
the confirmation, then reopened it and removed the staged files from another
process before confirming. Settings reported the change and refreshed before
any restart command. A separate X11 fixture confirmed the action through an
emulated user manager and checked the reload, restart and replacement PIDs.
When the simulated user manager omitted the staged paths, Logilux showed
sign-in guidance after the configuration reload and sent no restart
command. Another fixture staged matching files alongside a conflicting
native policy and verified that Settings withheld the restart action.
