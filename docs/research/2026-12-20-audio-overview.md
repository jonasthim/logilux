# Standalone USB audio navigation

The 0.67.0 candidate presented headset sidetone, sleep and onboard EQ
shortcuts on the Overview of a generated standalone Yeti USB microphone.
G560 speakers shared the same headset shortcuts and could expose an
unimplemented onboard EQ tab. A private baseline run captured the Yeti
Overview and failed the expected voice-processing-only check.

Standalone microphones now offer voice processing on Overview. A speaker
has a stereo playback EQ shortcut, a Speakers sidebar and matching workspace
heading, with the same automatic compatible output selection as other audio
devices. Standalone microphone and speaker artwork is a schematic of the
appropriate device category.

During verification, the first corrected Overview still ignored clicks on
the shortcut text, even when held for 80 ms. The child label widgets covered
the button's rectangle. Overview now paints those labels directly, retains
the button's accessible name and displays its keyboard focus outline.

The X11 and Weston Wayland fixture each completed 21 commands. Each opened
Yeti voice processing directly from its Overview and opened G560 playback
EQ directly from its Overview. Start and Stop each reached the service once,
with the generated G560 sink `qa_g560_output`, index 8, serial 92 and saved
revision 1. The existing StreamCam Exposure shortcut also opened its Image
workspace. No physical writes, camera writes, microphone starts or hardware
Apply requests occurred. Both fixtures removed the private state. These
checks cover navigation, routing intent and controls on generated devices;
physical Yeti and G560 acceptance remains open. All 651 Rust library tests
passed, with 11 explicitly ignored. Formatting and release workspace Clippy
passed.

[Synthetic Yeti Overview](../images/audio-overview/yeti-overview.png) ·
[Synthetic Yeti microphone](../images/usb-audio-discovery/yeti-microphone.png) ·
[Synthetic G560 Overview](../images/audio-overview/g560-overview.png) ·
[Synthetic G560 playback](../images/audio-overview/g560-playback.png).
