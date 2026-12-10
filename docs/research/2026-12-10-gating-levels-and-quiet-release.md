# Native gate/compressor levels and Rust model comparisons

This follows the [standalone native reference](2026-12-10-gating-compressor-reference.md).
The application DSP is unchanged. The results below verify captured boundaries of original Rust prototypes. They
do not establish the complete gate/compressor contract or Blue VO!CE chain.

## Controlled native input

The same capture APO SHA256
`21ab694f61b1558e092b5669c5564451065e9f3e81994e9c594562979763fc46`
processed three new generated cases with its defaults unchanged: quiet tone,
quiet/loud/overload level changes, and a quiet left channel while the right
channel changes level. Each fresh instance processed 128 blocks of 256 frames
at 48 kHz, with two planar float32 channels. The harness captured exact input
words before each Process call and exact output words afterward.

The reviewed namespace boundary remains private: no host audio,
display, USB, ordinary Wine prefix, home, repository tree, `/run` or `/sys`.
Only the exact DLL/harness, synthetic account files and read-only system libraries
are exposed. This candidate uses a 60-second deadline and a 4 MiB per-stream cap;
its stdout is 3,183,127 bytes. It has separate source/EXE/runner pins and Help gate,
preserving the earlier successful reference unchanged.

All three instances initialized/released successfully and all 384 Process calls
passed. Input and output contain 196,608 finite sample words each; guards remain
intact and GetParameters matches native defaults throughout initialization.
Instances again report 26,560 bytes and 256 frames of latency.

The following gains are least-squares fits over 48-frame windows, with output
aligned by the reported 256-frame delay. Frame numbers refer to the input:

| Case and window start | Left gain | Right gain |
|---|---:|---:|
| Constant quiet, frame 0 | 1.00000000 | 1.00000000 |
| Constant quiet, frame 4,032 | 0.72004218 | 0.72004218 |
| Constant quiet, frame 32,400 | 0.07132024 | 0.07132024 |
| Right-only changing levels, frame 8,000 | 0.51860378 | 0.51860378 |
| Right-only changing levels, frame 16,000 | 0.99999976 | 0.99999976 |
| Right-only changing levels, frame 20,000 | 0.59460364 | 0.59460363 |

The quiet left input remains unchanged while its gain responds to the right
channel's loud/overload segments. This establishes channel coupling for these
default stimuli. It does not characterize every possible linking mode. The
closing quiet envelope has not settled by the end of the 0.683-second capture.

## Recovered math and original prototype

Thirteen further REA/Ghidra procedure observations cover initialization, smoothing,
level detection, numerical conversions and chunk selection. At 48 kHz, chunk
selection returns 32 samples. The smoothing helper updates state from a target
and a time-derived coefficient; processing interpolates gain within chunks.
These observations support an original mathematical model. Key evidence IDs are:

- Chunk size: `ev_2c9594dfa7f48205d9243f5f3d8dd108d1444a44803ace2fb34c605532ab12d0`.
- Time coefficient: `ev_5e640edc63a3e13e42a29e98ea2174e6533718a5307eb7a061501c151f5b022a`.
- Smoothing: `ev_14d9103afae68360f0b1f5956ba507ac62aee20b6f6def32c7f2a81bf46e2402`.

An original standalone Rust 1.98.1 prototype models only the constant quiet
case's default release. It uses float32 arithmetic, an initial seven-chunk hold,
the recovered closing time coefficient, a target floor and linear interpolation.
It applies gain with a 128-sample alignment inside the total 256-sample signal
delay. The coefficient bits are `3b2e8800`; the floor bits are `3b8273a5`.

Compiled with optimization and warnings denied, the model matches all 65,536
captured quiet-case output words with zero bit mismatches and zero absolute error.
Deliberately wrong gain alignments of 0 and 256 samples instead produce 63,668
and 63,480 mismatches. These controls establish timing sensitivity in comparisons of nonzero samples.

The first quiet-release prototype contains no general detector or compressor.
Two subsequent original prototypes add the recovered level/gain behavior:

| Original Rust comparison | Captured words | Bit mismatches | Maximum error |
|---|---:|---:|---:|
| Default quiet release | 65,536 | 0 | 0 |
| Gate with opening/closing and stereo prefixes before compression | 129,536 | 0 | 0 |
| Default gate/compressor, all three full cases | 196,608 | 0 | 0 |

These comparisons reuse overlapping parts of the same captures. The default
component model includes the shared peak history, chunk smoothing/interpolation,
gating and cascaded compressor envelopes. It matches quiet release, level changes,
opening/closing, overload compression and stereo-asymmetric signals in this fixed
initial configuration. The third smoothing-helper observation is
`ev_6722cf2a16cb6bb556f194104465182780f77dd4b9e0103b1d9659815ffceb07`.

A subsequent [factory-preset comparison](2026-12-10-gating-factory-preset.md)
traces a numerical-helper difference; the later
[factory/mono matrix](2026-12-10-gating-factory-matrix.md) covers all factory
configurations, initial bypasses and two Linux environments. Live updates,
bypass transitions, other rates and additional parameter boundaries remain to
be verified. No prototype is integrated into the application DSP.

## Retained provenance

Research remains ignored under `.analysis/rea-gating-levels-20261210`; the three
static traces are under `.analysis/rea-gating-math-20261210` and
`.analysis/rea-gating-math2-20261210` and `.analysis/rea-gating-math3-20261210`.
Their owned sessions closed normally. No
vendor binary or decompiled implementation is distributed.

| Artifact | SHA256 |
|---|---|
| Native harness C | `2fccb1690e5bae6d1742120098b2cb71aa5335f5944164b2fe6dca523ecc2ac8` |
| Native harness EXE | `3b1cb787c07a3b7d3b61e7ad079d77ecce4b782d94dce7d5dff200d0ecfb35f2` |
| Namespace runner | `70493c1c37813f7d304233f13375e0ec518d339994e2c81c881d2ff546ed4a39` |
| Native stdout | `d319df87bcf3b687f00ee195d27eaa64a3dca9599c35a8432b07b1cd77cd26d1` |
| Original Rust prototype | `2093c7ccf2a3bbf30f384486764ddb07c1d982cf97d75eb661f1fd5ab32182c3` |


The full default-component prototype `gating_compressor_model.rs` has SHA256
`9d5cd707f87676e07ca25b8c824b048d590eaa1a6a618bfb146aab06386fcd14`;
its three-case result is retained in `target/gating-default-component-model.log`.
