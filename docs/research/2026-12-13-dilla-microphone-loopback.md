# Dilla microphone loopback on the original input

The installed Dilla 0.2.0-alpha.35 desktop opened its own **Voice** settings
and ran **Let’s check** twice. A private X11 desktop, local test instance
and isolated PipeWire 1.6.12 and WirePlumber 0.5.21 session kept the test
away from the host’s devices and preferences. The fixture generated
50 Hz, 375 Hz and 12 kHz tones on a 48 kHz mono AUX0 microphone.

Dilla left its input and output on **System default**. The private defaults
pointed to the generated microphone and a synthetic stereo output. PipeWire
identified Dilla’s capture and playback streams as ALSA clients. The Logilux
0.31.0 candidate audio helper and packaged DSP attached processing to the
original synthetic microphone. The test disabled Dilla’s noise suppression
and echo cancellation and used its push-to-talk mode, which disables the
voice gate in the mic test. The measurement recorded Dilla’s playback from
the synthetic output monitor.

| Setting | Signal measured in Dilla’s playback |
| --- | --- |
| Off at start | 375 Hz carrier |
| Giant | 250.28 Hz at amplitude 1,399, with the original carrier at 9 |
| Chipmunk | 561.87 Hz at amplitude 3,826, with the original carrier at 3 |
| Off after pitch effects | 375 Hz carrier returned at amplitude 3,515 |
| Robot | 305 Hz and 445 Hz sidebands at 1,334 and 1,307, with the original carrier at 879 |
| Radio | At 12 kHz, the amplitude relative to the 375 Hz carrier fell from 15.5% in Off to 2.1% in Radio |
| Off after Robot and Radio | The carrier and out-of-band tones returned |

Amplitudes are in signed 16-bit PCM units. The pitch changes and Robot/Radio
changes were measured in separate 10-second runs. Each run kept the same
Dilla capture stream and source throughout the setting changes. Dilla
released the stream when the test ended. The private audio checks found no
physical devices and verified the original defaults after cleanup.

The downloaded 0.31.0 AppImage passed both loopback runs after its checksum
was verified. Giant and Chipmunk again peaked at 250.28 Hz and 561.87 Hz.
Robot again produced sidebands at 305 Hz and 445 Hz, and Radio reduced the
12 kHz tone to 2.1% of the carrier amplitude. Dilla kept its original
input through every change.

The local test instance did not negotiate Dilla’s gateway version. These
measurements cover the local microphone test. Voice calls, physical speech
and listening remain open.

[Logilux 0.31.0 candidate](2026-12-12-0.31.0-candidate-acceptance.md).

[Dilla 0.2.0-alpha.36 PulseAudio input and output verification](2026-12-13-0.35.0-release-acceptance.md#dilla-with-its-regular-input-and-output).
