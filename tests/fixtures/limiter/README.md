# Native limiter synthetic goldens

These files contain synthetic PCM only. Inputs and independent native outputs came from the reviewed standalone limiter oracle, not the Rust implementation. See `provenance.json` for hashes, exact format and the bit-preserving planar-to-interleaved transform.

Fresh default 48 kHz stereo instances: enabled attack 5 ms, release 250 ms, boost 0 dB; disabled changes the enable byte alone. Each file has 2,048 interleaved stereo frames. The overloads exercise linked attenuation and final ±1 clipping; the quiet right probe stays 0.125 in the input. Enabled raw native delay is 128 frames.

Bit equality is established only for these fixed-default captures. Other configuration values use source-backed formulas without captured parity claims. Mono expectations select the captured left channel: its peak dominates the right probe in every 32-frame detector block. The stream-adapter test adds an explicit 32-frame transport buffer to those independent goldens.
