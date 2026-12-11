# Playback EQ on application focus

The route remains owned by the profile that started it. An opted-in
foreground profile can supply the running curve when it has saved EQ for
that device and its format matches. The worker keeps the same exported
sink and hardware target. It crossfades to the new equalizer using the
existing live EQ update path. Returning to the fallback restores the
last manually applied curve.

The service debounces focus changes and queues updates without waiting for
audio I/O. Disconnects, Stop and a new desired profile can cancel a pending
update. The playback status identifies the linked profile and revision once
the worker has accepted the update. Explicit start remains the entry point
for an audio route, including changes to its format.

A private PipeWire fixture played a generated 1 kHz tone. It measured
approximately 0.08 amplitude initially, 0.16 with the linked profile's
6 dB boost, and 0.08 after focusing a profile with an incompatible format.
The virtual sink index and serial and the output target identity stayed
the same, and the frame counter continued across the changes. The test
used a private null sink and retained the session's default devices on
PipeWire 0.3.48, 1.6.2 and 1.6.12.
