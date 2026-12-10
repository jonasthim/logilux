# Native factory-preset gate/compressor comparison

This extends the [default-component measurements](2026-12-10-gating-levels-and-quiet-release.md)
to the gate/compressor settings of **Warm and Vintage**, factory preset
`90e7c5d3-82c0-4df7-bfc5-a063b896c5cd`. This measures one component of that
preset, not its complete Blue VO!CE chain. Application DSP code is unchanged.

## Native configuration and capture

The reference remains capture APO SHA256
`21ab694f61b1558e092b5669c5564451065e9f3e81994e9c594562979763fc46`.
The preset comes from [the recovered factory settings](../../assets/bluevoice/pro-x2-presets.json),
whose SHA256 is `e9d943c1436ec81e95e01c1fe99551fc424b33189b8f65b5888e85a0939f74ab`.
Parameter offsets are grounded in the native update routine and preset schema:

| Parameter group | Values |
|---|---|
| Gate | Threshold −50 dB; maximum attenuation −20 dB; attack 5 ms; release 200 ms; hold 50 ms |
| Compressor | Threshold −15 dB; ratio 8; pre-gain 12 dB; post-gain 1 dB; attack 5 ms; release 130 ms |

The eleven float32 values occupy offsets 0–40 of the 52-byte native parameter
record. Gate and compressor are enabled at bytes 44/45. Native master enable,
padding and the SDK transition field retain their defaults. The harness logs
defaults separately from the configured record and checks that GetParameters
after Init returns that configured record exactly.

Three fresh instances process the same exact input PCM as the default experiment:
quiet tone, level changes/overload and asymmetric stereo. All 384 guarded Process
calls succeed at 48 kHz, two channels and 256 frames per call. Each capture has
196,608 finite input and output words, intact guards, a 26,560-byte reported
instance size and 256-frame reported latency. Separate Help and execution gates
pass in the reviewed private namespace, with no host audio or physical devices.

## Original Rust model and numerical difference

An original standalone parameterized Rust model reads the captured parameter
record. Rust 1.98.1, edition 2021, optimization and denied warnings produce:

| Configuration and case | Output words | Bit mismatches | Maximum absolute error |
|---|---:|---:|---:|
| Defaults, all three cases | 196,608 | 0 | 0 |
| Warm and Vintage, quiet tone | 65,536 | 0 | 0 |
| Warm and Vintage, level changes | 65,536 | 150 | 1.4901161 × 10⁻⁸ |
| Warm and Vintage, asymmetric stereo | 65,536 | 0 | 0 |

The unchanged default-only model fails on the Warm capture with 191,004 differing
words. This is a parameter-sensitive comparison, not a comparison of preset
labels. The parameterized model's strict bit-equality assertion still fails for
the 150 words above; those differences have not been rounded away.

A separate native scalar probe then evaluates the exact unique inputs used by
both model runs: 3,590 level-to-dB calls and 414 dB-to-linear-gain calls. All gain
results agree bit-for-bit. Five native level-to-dB results differ by one float32
step from the Linux math results. At one relevant level-change boundary, native
input `0.24994654953479767` returns `−12.04305648803711` dB, versus the Linux
result `−12.043057441711426` dB.

As a diagnostic control only, substituting those five measured scalar results
into a separate local model removes every mismatch in both full captures:
393,216 output words agree exactly. That control attributes the observed
difference to the numerical helper boundary. It is not a general logarithm
implementation and must not become a hardcoded application lookup table.

## Scope and next integration boundary

The captures support the recovered gate timing, hold, compressor ratio and
nonzero pre/post gain for this initial configuration. A subsequent
[factory and mono matrix](2026-12-10-gating-factory-matrix.md) covers the other
factory configurations, initial bypasses and the Linux math-library boundary.
Bypass transitions, live updates, other rates and the complete voice chain remain
open. Neither the ordinary model nor the diagnostic control is integrated into
the app.

## Retained provenance

Ignored research directories are `.analysis/rea-gating-warm-20261210` and
`.analysis/rea-gating-math-probe-20261210`. Their separate manifests pin sources,
executables, inputs, namespace runners and the reference DLL. Help precedes
execution; both experiments retain their 60-second deadline and 4 MiB per-stream
cap. Owned processes completed normally. No vendor binary or decompiled
implementation is distributed.

| Artifact | SHA256 |
|---|---|
| Preset harness C | `39e2bca65508abbf6eaae6114c485d84efb3bbde92d80828d3fc19dbb0e7b6c1` |
| Preset harness EXE | `24f078552025aa0fe92abea43a6c268e73de913de16211e5ecf0a9f40048a07b` |
| Preset namespace runner | `082bd9d36cafc5d1186633ffebe6e092b8ece8c60d9a2aac3cb511690eff2ed7` |
| Preset native stdout | `22f65a0c06202529fd0e506dd6c3088aec3a0a37e7b7bb3535b7712beb16df17` |
| Parameterized Rust model | `199fe61aa820f0cf379ce9a52601d0122142409c26e4ca0782e0a31f702f439f` |
| Scalar probe C | `94dea829abe19c45a10fb09e290487bae7281a5a8f5408df6d54a94a1b942b18` |
| Scalar probe EXE | `51de4089edf9b94a2d1d31923e926bfdf9025f3d50b81b1a1d034b8906adf8e8` |
| Scalar namespace runner | `ace9c167bb2a076e5c4c655d7ff0a0ca4e5520236bc23fa7ec938de5b82737e8` |
| Scalar native stdout | `be46a5f2d0b7761cbb13a80038921b8635fc8f5731145f74ac91e7acf6d8ede6` |
