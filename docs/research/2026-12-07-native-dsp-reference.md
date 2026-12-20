# Native ClearVoice2 reference measurements

The PRO X2 capture APO identified by the recovered driver mapping was exercised
with synthetic PCM in an isolated Wine namespace. No microphone, audio server,
USB device, ordinary Wine prefix, host home or session socket was exposed.
The DLL remains an ignored research input and is not shipped with the Rust app.

Target SHA-256:
`21ab694f61b1558e092b5669c5564451065e9f3e81994e9c594562979763fc46`.
Source mapping/resources were investigated with REA; the measurements below
come from the separately reviewed native harness, not a claim that static
analysis observed execution.

Each explicit stage created three fresh instances: silence, impulse and 1 kHz
tone, each processed for eight 256-frame blocks at 48 kHz with two planar float32
channels. The 444-byte configuration contains the recovered 416-byte parameters.
Configuration and instance/pointer/sample guards, exact parameter readback,
bounded instance size and finite PCM checks passed. Each toggle changes exactly
one recovered enable byte before initialization.

| Variant | Parameter byte | Left impulse peak frame | Peak delay at 48 kHz |
|---|---:|---:|---:|
| Native defaults | unchanged |1280|26.667ms|
| Master chain disabled |0x08|0|0ms|
| High-pass disabled |0x14|1280|26.667ms|
| Whole gate disabled |0x62|1024|21.333ms|
| Limiter disabled |0x150|1152|24ms|

The master bypass reproduced all input bytes for every case. A separate fresh
baseline reproduced every original output byte, establishing repeatability at
this boundary. The baseline's dominant impulse peak is distinct from its first
tiny nonzero output, which begins at frame 512.

For these low-level impulse and tone inputs, removing the limiter and advancing
the result by 128 frames produces numerically identical overlapping samples.
That does not establish limiting behavior for larger inputs. Removing the whole
gate reduces delay by 256 frames and still changes amplitude after alignment;
its contribution cannot be reconstructed as a delay alone. The high-pass toggle
changes the response without changing the dominant peak delay.

Retained declarations, exact source/build hashes, raw JSONL/PCM and comparison
records are under `.analysis/dsp-reference/stage-toggle-*`. They distinguish
the synthetic inputs, native defaults, one-byte mutations and each stage's
output. The product still uses independent Rust EQ/gating/compression. Matching
the complete chain remains an acceptance requirement. The isolated first-order
high-pass is now implemented and compared below.


## Isolated first-order high-pass

A separate guarded native instance used the recovered 40-byte configuration,
1,168-byte instance allocation, 48 kHz/stereo/256-frame blocks, first order,
60 Hz and fresh initialization. Disabled and enabled runs passed allocation,
parameter-readback, finite-output and buffer-guard checks for silence, impulse
and 1 kHz tone. The unchanged synthetic fixtures and hashes are retained in
`tests/fixtures/highpass`; no native binary is distributed.

The Rust implementation matches all 24,576 captured output float32 words
exactly, including signed zeros. Its coefficient construction rounds PI times
cutoff and division to float32 before double tan, then returns to float32.
DF2T operations retain their original ordering without fused multiply-add.
Each channel has independent history; state below the strict ±1e-15 boundary
is cleared after each 256 chronological frames, independent of pipe read sizes.
The 1 kHz native amplitude ratio is0.9982099164 with phase+0.0598429694 rad.

This comparison covers normalized synthetic PCM, fresh instances and the
specified default. Other supported rates (44.1/48 kHz), channel counts (1–8)
and cutoffs (20–400 Hz) follow recovered source and separate numerical tests.
Enabled Rust processing normalizes finite input before filtering to prevent
overflow; disabled and whole-stream bypass preserve input bits. Dynamic cutoff
interpolation, enable-mix smoothing, noise reduction, the complete gate,
limiting and spatial playback are not established by these captures. The subsequent
[live high-pass comparison](2026-12-20-live-highpass.md) measures cutoff
interpolation and enable-mix transitions.

The working Windows G HUB2026.8 reference additionally recognized PRO X2.
The initially disabled Blue VO!CE page selected Broadcaster1 when enabled;
that preset showed a70Hz high-pass and three voice-EQ bands150/400/6200Hz.
Signal Cleanup exposed noise reduction, gate, compressor, de-esser, de-popper
and limiter. These are observed UI settings, not measured acoustic output.
Blue VO!CE was restored disabled before returning the receiver to Linux.
No mic-test recording, onboard-DAC update or firmware action was invoked.
