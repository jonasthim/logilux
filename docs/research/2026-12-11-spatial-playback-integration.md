# Spatial playback integration

Headphones can open a private 5.1 or 7.1 playback export from a saved
profile. The service verifies the virtual PCM format and physical output
identity before starting. The renderer uses the selected 48 kHz
multichannel frames, measured left/right ear responses, and a centered
low-pass path for the LFE channel. The resulting stereo PCM runs through
the same EQ, native PipeWire helper and selected headset output used by
stereo playback. The original stereo path remains the profile default.

The service refuses a layout change on the running route. Stop and Start
replace it with the requested layout. A same-layout saved EQ update is
still live. The recovery marker retains the format for exact module
cleanup after interruption.

The focused service test saved each layout through the real private
IPC, played independent rear and side test tones in their proper
channels, and captured the resulting stereo mix from the existing
headset route. It verified that the expected ear had at least 1.6 times
the amplitude for all the tested tones, that changing format stopped
short of modifying the running route, and that teardown removed the
virtual output. It passed on private PipeWire 0.3.48, 1.6.2 and 1.6.12.
The servers had no actual hardware.

The renderer is independent. The filter selection, data conversion and
license are recorded beside the [bundled measurements](../../assets/audio/README.md).
The [Windows reference](2026-12-11-pro-x2-spatial-reference.md) records
measurements used to scope the work. Physical headset listening, game
routing compatibility and complete vendor behavior equivalence remain open.


The 25-command desktop fixture passed on each of X11 and Weston
Wayland. It saved and started 5.1, saved 7.1 while 5.1 was running,
verified that Update issued no request, then stopped and started in
7.1. Both fixtures cleaned up their state and reported no physical
writes.

The existing stereo playback graph flow also passed 82 commands on
each desktop, including updates from saved revisions and stopping
while a start was pending.


The combined 0.15.0 candidate passed 721 full and 541 headless Rust
tests, formatting and strict Clippy. The same six functional test
executables and app/helper pair passed all 35 private audio cases on
Ubuntu 22.04, Ubuntu 26.04, and Arch. The installed sound defaults stayed
in place and the private servers reported zero hardware devices.

A later hosted preview missed the 7.1 signal in the embedded service test.
The test compiled its renderer without optimization. Local timing of two
seconds of 7.1 PCM took 2.24 to 2.45 seconds in that build mode and 32 to 34
milliseconds with optimization. The package workflow now optimizes the
Logilux test package so the embedded renderer runs under conditions closer to
the shipped app. The PCM check retains its level, direction and timing
requirements and reports measured levels if a future run fails.
