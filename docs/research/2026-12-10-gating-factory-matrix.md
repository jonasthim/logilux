# Factory gate/compressor matrix and Linux numerical boundary

This continues the [Warm and Vintage measurement](2026-12-10-gating-factory-preset.md).
These are captured component comparisons; application DSP is unchanged.

## Native captures

All 12 recovered factory presets were configured in fresh native instances at
48 kHz, with two channels and 256 frames per call. Each processed the same three
exact synthetic signals as the earlier default experiment: quiet tone, level
changes/overload and asymmetric stereo. All 4,608 Process calls succeeded,
capturing 2,359,296 actual output words. Configured parameters were retained
exactly, all inputs matched the earlier capture byte-for-byte, all output was
finite and allocation guards remained intact through Release.

A second matrix configured one channel: all 12 presets plus Warm and Vintage
with only gate enabled, only compressor enabled, both disabled and master
disabled. All 6,144 Process calls succeeded, capturing 1,572,864 actual processed
output words. A second allocated buffer outside the configured channel count
remained unchanged in every call. Zero-filled second-channel files used by the
comparison model are placeholders, not additional native processed samples.

Both matrices retain reviewed private namespace execution, pinned DLL
`21ab694f61b1558e092b5669c5564451065e9f3e81994e9c594562979763fc46`,
separate Help/execution gates, a 60-second deadline and 4 MiB per-stream cap for
each candidate. The original C bodies differ from the accepted Warm harness
only in preset floats, configured channel count and enable flags. No host audio
or hardware was opened. Twelve presets contain eleven distinct gate/compressor
configurations: Broadcaster 1 and Broadcaster 2 have identical settings here.

## Signal delay and static bypass

| Initial mono configuration | Native latency report | Delay in captured signal |
|---|---:|---:|
| Gate and compressor enabled | 256 frames | 256 frames |
| Gate only | 256 frames | 128 frames |
| Compressor only | 256 frames | 128 frames |
| Both disabled | 0 frames | 0 frames; exact input bits |
| Master disabled | 0 frames | 0 frames; exact input bits |

For these generated signals, the first nonzero input is at frame 1. Output
begins at frames 257, 129 or 1 respectively. The original functional model with
128 frames per enabled stage matches the single-stage captures exactly. The
native report therefore overstates the measured single-stage signal delay.
This verifies initial bypass configurations, not transitions during processing.

## Rust comparisons across two Linux environments

On the host, the original float32 model matches all captures except Warm's
level-change case: 150 differing words in stereo and 75 actual mono words, with
maximum absolute error 1.4901161 × 10⁻⁸. All other preset and static-bypass
comparisons are bit-identical. The earlier scalar probe attributed Warm's small
difference to native logarithm results.

Running that same source with Rust 1.98.1 on Ubuntu 22.04 initially gives only
20 of 28 complete configuration comparisons with strict bit equality. FM,
Classic Radio and AM also differ; maximum absolute error is 3.0994415 × 10⁻⁶.
This initial cross-environment check failed its expected-result assertion and
is retained as a failure, not a passing portability check.

Original experimental variants isolate the conversion boundary. Evaluating the
logarithm in float64, rounding it to float32 **before** multiplying by 20, restores
the host result on both environments: 26 of 28 complete comparisons are exact,
with only the stated Warm stereo/mono differences remaining. Changing just the
exponential or power operation does not remove the extra Ubuntu differences.
A variant using float64 for all three transcendental operations gives the same
captured results. No measured-result lookup is used in these variants.

This establishes a tested numerical choice for a future original Rust port,
not universal bit equality across every math library or parameter. An integration
must make its numerical tolerance explicit and verify arbitrary read buffering,
validation before mutation and the additional transport delay. Live updates,
other rates, the rest of the voice chain and physical speech acceptance remain
open.

## Retained provenance

Ignored directories `.analysis/rea-gating-factory-matrix-20261210` and
`.analysis/rea-gating-mono-20261210` retain per-candidate source/EXE/input/runner
pins, configured records, complete native stdout, exact PCM and model results.
The host receipt is `stable-model-host-results.json`. Ubuntu receipts are under
`target/webcam-preview-release-build/gating-*-ubuntu22-results.json`.
Owned sessions completed normally. No vendor binary or decompiled implementation
is distributed.

| Original prototype | SHA256 |
|---|---|
| Initial enable-flag model | `fb8ff808e0282c12a21e505c4bc0b89b46fef675685295e820c3b992c6b6a1e4` |
| Float64 logarithm variant | `62829891265e9b944c0a9b63d817449a7cbb8be755c27dab994755e208e107d2` |
| Float64 transcendental variant | `6bcfc07e576e3c34ac9d40233993d6723b79b439f675877ef98eb528632e555d` |
