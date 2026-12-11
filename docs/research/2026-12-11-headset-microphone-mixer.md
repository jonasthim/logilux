# PRO X 2 receiver microphone mixer

The USB PRO X 2 LIGHTSPEED receiver (`046d:0af7`) exposes one
`Mic Capture Volume` integer and one `Mic Capture Switch` boolean.
The connected receiver reported 74 of 74 steps and capture on. The Rust service's
read-only reply agreed with `amixer`. The ALSA node has the distribution's
active-seat `uaccess` tag. The implementation uses the existing user
permissions and opens the kernel control device directly.

The driver selects a unique ALSA control node whose USB ancestor matches
the current HID receiver. It verifies the device number on the opened
character device and checks the captured connection before and after the
transaction. The UI sends the exact observed gain and mute state so a
stale update fails before writing. Each action writes one control and
checks the driver's readback. Capture gain is expressed as a percentage
of the driver's available steps. It is separate from digital voice
processing and applies to apps using that receiver.
[ALSA control interface](https://www.alsa-project.org/alsa-doc/alsa-lib/group___control.html)

The service waits up to two seconds for an operation. It reports uncertainty
and keeps that operation as active work until it returns, so a retry cannot
overlap it. After an uncertain or rejected write, refresh the levels before
applying another change. Other mixer clients can still change this shared
device. Physical write, audio, and boom-mute acceptance remain open.

The scripted ALSA fixture covers read only, individual gain and mute writes,
duplicate serials, reconnection, wrong layout, stale updates, failed readback
and operation timeout. A C fixture checks sizes, offsets and ioctl numbers
against the installed Linux headers. The X11 and Wayland flow covers
restoring input gain to 100% with synthetic receiver state. This change
uses IPC 16 and retains saved-data schema 7.

The desktop worker discards replies from a receiver that reconnects during
a read or update. If the reconnect is already queued, the worker prevents
the old edit from reaching the service.
