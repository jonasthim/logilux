# USB microphone input association

The Microphone page uses the selected Logitech USB headset or standalone
microphone's verified HID connection. Logilux matches the PipeWire source's
ALSA card to that connection's USB ancestor. It then chooses the input only
when there is one compatible associated source. Playback monitors,
Logilux's processed output, virtual sources, mismatched native names and
unsupported channel layouts are excluded from automatic selection.
[PipeWire property reference](https://docs.pipewire.org/page_man_pipewire-props_7.html)

The desktop sends the advertised source name and PipeWire serial for an
automatic selection. Before capture, the service verifies the physical
association and serial using the same inventory that supplies the capture
target. A disconnected, ambiguous or replaced source stops the request
before the capture helper starts. The helper also proves it linked to the
selected PipeWire object. When processing uses Automatic input, its status carries the verified
source serial. The desktop uses a fresh association for the same USB device
on restart and checks that the reply confirms that source. An input from
another device with the same name is unavailable for automatic restart.

A read-only service snapshot on the development host matched the connected
PRO X 2 receiver (`046d:0af7`) to its single ALSA `aux0` capture input.
The StreamCam input and playback monitors did not belong to that receiver.
This verification opened no audio capture stream. Physical listening and
recording tests remain open. The fake sysfs tests cover identical receiver
serials and opposing names, node replacement, missing and conflicting
metadata, and source layouts that require a manual choice.

The private X11 and Wayland flows each passed 24 commands. They cover
misleading source names, ambiguous device inputs, explicit source activation,
and returning to automatic selection. The character voice, input switching,
and microphone restart flows also passed with generated audio server state.

## Separate selections for each Gear device

A synthetic PRO X 2 session used an explicitly selected camera microphone.
Opening the Yeti page used to display the camera input there as well. The
development desktop keeps explicit choices per Gear device. On the Yeti
page, Automatic input resolves the Yeti’s own associated input and offers
Restart. Navigation does not send an audio request. Explicit Restart uses
the verified Yeti association, and returning to the headset retains its
camera choice. X11 and Weston Wayland fixtures exercise both pages. No
physical recording ran during this test.

## Verify a manual choice by PipeWire serial

The desktop records the selected source's PipeWire serial alongside its name.
Start and Restart verify that pair before creating a capture route. If a new
source reuses the same name, the picker reports that the old input is
unavailable. The user can choose the replacement explicitly. Reopening the
desktop during an active session preserves the running selection and still
allows changing to Automatic input.

A private PipeWire test removed a generated microphone and recreated it under
the same name. The queued Start was refused without allocating an output.
A fresh Start succeeded, and a stale Restart left the verified route active.
The desktop test refused to start after the replacement without a new choice.
The X11 and Wayland selection and device-scope scenarios used generated
sources and made no physical device writes.
