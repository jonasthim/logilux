# G FITS USB audio processing

The catalogue contains G FITS as `EARBUDS` with USB identity `046d:0a7b`.
Previously the ALSA-only discovery path and the software-audio owner checks
accepted headsets, speakers or microphones, leaving this catalogue model
without usable audio pages. The shared playback and capture eligibility
checks now include earbuds. Discovery still requires a matching catalogue
identity and usable ALSA PCM direction. Binding an audio route still requires
a current USB ancestry observation and a unique associated device.

Gear opens the existing Headphones and Microphone workspaces for G FITS.
The Headphones page exposes stereo software EQ and its presets. The
Microphone page uses the existing capture cleanup and character controls
with a compatible source. A single associated route is selected automatically;
ambiguous routes retain their explicit selection behavior. G FITS does not
expose the PRO X 2 onboard EQ or headset surround format controls. Imported
non-stereo playback settings offer a correction to stereo, and the service
rejects a non-stereo start on earbuds.

## Verification

- A generated sysfs tree presents two identical G FITS USB units, one with
  capture and playback and another with playback only. Discovery associates
  each output with its own physical location, rejects capture on the
  playback-only unit, rejects an unusable third card and rejects a removed
  card using the earlier observation.
- Both X11 and Weston Wayland desktop fixtures present G FITS alongside a
  PRO X 2. Each completes 15 actions, starts and stops EQ on the G FITS
  output and starts and stops its associated microphone. They issue no
  hardware writes, and the selected audio source contains the expected
  device-associated identity. The fixture confirms that unrelated audio
  routes and the unsupported onboard and surround controls stay out of the
  G FITS playback page.
- A private PipeWire/WirePlumber service test presents an ALSA-only G FITS
  through a generated USB/card tree and a private stereo output. The saved
  profile starts direct stereo EQ on the original output, retains the list
  of sinks, stops, and rejects a subsequent surround start. The private
  graph had no hardware monitors or devices and the audio defaults stayed
  unchanged. The compiled audio suite now includes this case.

![G FITS stereo equalizer with synthetic audio metadata](../images/earbuds-audio/g-fits-playback.png)

![G FITS microphone page with synthetic audio metadata](../images/earbuds-audio/g-fits-microphone.png)

Physical G FITS testing, individual battery status, onboard controls and
Bluetooth routing remain open. No vendor DSP equivalence or physical
microphone quality is established by these checks.
