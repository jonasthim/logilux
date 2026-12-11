# USB audio discovery

Gear previously depended on HID or video interfaces. A microphone, headset
or speaker already in the catalogue can now also appear from a USB ALSA
card. The kernel names the card `cardN` and creates child PCM devices with
separate capture and playback names. The local PRO X 2 sound card showed
both directions, and the StreamCam sound card had a capture child.
[Linux card creation](https://github.com/torvalds/linux/blob/v6.12/sound/core/init.c)
· [Linux PCM device names](https://github.com/torvalds/linux/blob/v6.12/sound/core/pcm.c)

Discovery requires a unique catalogue ID, an ALSA card inside the observed
physical USB ancestry and a PCM direction suitable for the model. USB port
and serial define the device ID. ALSA card renumbering and multiple cards
under the same port do not add duplicate entries. A matching HID device
keeps its existing entry. A webcam with a microphone remains a camera.

The existing audio route still verifies the PipeWire node. For an audio-only
device, the reported ALSA card must match the observed USB port, card
directory and PCM direction. A removed or replaced card invalidates that
observation. Software audio routing remains explicit and available through
the existing Microphone and Headphones workflows. Receiver controls still
require the PRO X 2 HID interface.

Generated tests cover Blue-branded Yeti discovery, incorrect directions,
unlisted devices, duplicate serials, multiple cards, HID deduplication
and card replacement. Native X11 and Weston Wayland fixtures selected
the synthetic Yeti over a camera input and completed Start and Stop.
The physical PRO X 2 and StreamCam still appear in a read-only inventory.
Physical acceptance with an audio-only catalogue device remains open.
