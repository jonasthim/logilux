# Direct microphone retry after an audio session upgrade

The installed Logilux 0.45.0 helper reported that the running WirePlumber
session lacked the microphone policy required for direct processing. The
package's policy was on disk. The current WirePlumber process had started
before that package was installed. The PRO X 2 LIGHTSPEED remained the
system's default input and output. The Logilux microphone was stopped, and
its last start had used the virtual fallback. These observations came from a
read-only graph check. They establish the reason for the route choice and
provide no measurement of physical speech.

The installed 0.45.0 application, helper, DSP and WirePlumber policy passed
Dilla's generated-audio test at 48 and 96 kHz in fresh private sessions.
Giant, Chipmunk, Robot, Radio and Off produced the expected signal responses.
Dilla stayed on the original synthetic microphone and playback device. The
same behavior was measured with the [public 0.45.0 AppImage](2026-12-14-0.45.0-release-acceptance.md#dilla-on-the-regular-microphone-and-playback-output).

The desktop now keeps its recovery instructions visible after the user stops
a fallback microphone. The message describes the previous start, and the
AppImage retains its Settings shortcut. The X11 and Wayland fixtures check
that a fresh page starts without this message and that the message remains
after Stop. The staged AppImage fixture opens the Settings card after Stop.
A private service test confirms that Stop retires the fallback
input, preserves the system default and retains the reason for the fallback.
[Synthetic screenshot](../images/in-place-microphone/microphone-policy-stopped.png).
