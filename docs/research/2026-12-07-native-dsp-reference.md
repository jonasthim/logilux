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
these measurements is a future acceptance requirement, not a completed feature.
