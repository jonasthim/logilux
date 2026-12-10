# Synthetic native gate/compressor fixtures

These are generated signal captures, with no microphone, device or private user
state. The reference DLL is not included. `provenance.json` records hashes,
parameters' source records and the exact byte transformations. See the
[factory/mono matrix](../../../docs/research/2026-12-10-gating-factory-matrix.md)
for the native execution boundary and numerical limits.

All files are float32 little-endian at 48 kHz, with 32,768 frames. `mono` files
have one channel. `stereo` files interleave left/right words. Factory indices
follow `assets/bluevoice/pro-x2-presets.json`; both Broadcaster presets are kept
even though their component settings are identical.

Inputs are actual captured input bytes. Expected outputs come only from the
native reference. Warm's level-change comparison allows at most 75 differing
mono words and absolute error 2e-8; other selected outputs have exact-bit
expectations. No measured scalar lookup is part of production processing.

With a single stage enabled, actual signal delay is 128 frames despite the
native API's 256-frame report. The live Rust adapter additionally buffers 32
frames; compare it to these core captures with that explicit alignment.
