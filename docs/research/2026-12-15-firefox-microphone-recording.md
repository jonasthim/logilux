# Firefox recording on the original microphone in Logilux 0.54.0

Firefox 162.0 kept the same microphone recording open while Logilux applied
Giant, Chipmunk, Robot and Radio, then returned to Off. The test used Logilux,
its audio helper, the LADSPA module and WirePlumber policy extracted from the
0.54.0 candidate AppImage. The GitHub archive, its input tarball and all eight
release payloads passed SHA-256 verification. BUILD_INFO identifies merge
preview `d010b43a34c63ab65023e57614d902a13f7683d7` for PR head `9546a3f`.
[Package validation](https://github.com/jonasthim/logilux/actions/runs/49577170449).

The DEB, RPM, portable archive and AppImage contained byte-identical app,
audio helper and DSP binaries. The main executable and DSP required glibc
2.35 or earlier. The highest required helper version was 2.34. The AUR
recipe and its source metadata pinned the verified portable archive.

## Record and measure the same input

The test ran Firefox with a disposable headless profile and a localhost page
in a private network namespace. A private PipeWire server used the packaged
WirePlumber policy and PulseAudio compatibility service. It generated a
375 Hz tone with smaller 50 Hz and 12 kHz components and exposed the result
as its ordinary default microphone. The graph ran at 192 kHz. Firefox used
its PulseAudio backend and a 48 kHz Web Audio context.

The page called `getUserMedia` once with browser echo cancellation, noise
suppression and automatic gain disabled. It measured the active track using
a 16,384-sample Hann window. The service started microphone processing on the
generated source by name and serial. Each preset change saved the revision
and called the desktop's Restart operation. After each change, the checks
matched the same track ID, browser device ID, PulseAudio recording stream
and PipeWire source. The listed endpoints and default input and output were
identical throughout. The generated source and the baseline sink monitor
were the only available recording endpoints.

| Setting | Observation in the open Firefox recording |
| --- | --- |
| Off, before changes | 375 Hz at normalized amplitude 0.10986 |
| Giant | 250.28 Hz at amplitude 0.04290, with the original 375 Hz below 0.000001 |
| Chipmunk | 561.87 Hz at amplitude 0.12162, with the original 375 Hz below 0.000001 |
| Robot | 305 and 445 Hz sidebands each at amplitude 0.04120 |
| Radio | The 12 kHz tone fell 17.5 dB relative to the 375 Hz tone |
| Off, after changes | The 375 Hz and 12 kHz amplitudes returned to their initial measurements |

A separate run kept Robot active through a forced graph change from
192 to 96 to 48 and back to 192 kHz. `pw-top` reported each running rate.
The same Firefox track and PulseAudio stream measured both Robot sidebands
at every rate. The measurements confirm recovery after each change and do
not bound the duration of a possible transition gap.

The first tests covered local browser capture with generated audio. Physical speech,
remote call transport, other browsers and vendor DSP equivalence remain
separate. [Dilla rehearsal with the original input and output](2026-12-15-0.54.0-private-rehearsal.md).

## Change effects while browsers are already recording

Separate tests opened the original default microphone before starting
Logilux processing. Firefox 162.0 and Chrome for Testing 156.0.8078.4 kept
their original browser track and PulseAudio recording stream. The measured
signal followed Giant, Chipmunk, Robot and Radio, returned to the dry
signal with Off, and stayed dry when processing stopped. Each test
confirmed the same device list and default input and output.

A third Chrome run measured the received end of a WebRTC call between two
peers inside the private network namespace. The peers stayed connected
using Opus and the same incoming audio stream throughout Start, all four
effects, Off and Stop. In the received audio the 375 Hz input shifted to
250 Hz with Giant and 562 Hz with Chipmunk. Robot produced 305 and 445 Hz
sidebands. Radio reduced the 12 kHz tone relative to 375 Hz. Off and Stop
both restored the dry signal to within 2% of its initial measured levels.

This rehearsal used generated audio and the candidate AppImage from the
exact 0.54.0 package run. The browser profile, permission and localhost
peer setup were disposable. The loopback test involved no conferencing
service, external peer or physical microphone.
[Exact package run](https://github.com/jonasthim/logilux/actions/runs/49577170449).
