# Reference evidence and native decompiler readiness

The reference application should supply recoverable vendor behavior before we
implement it. Linux interfaces also require inspection of their real metadata
before synthetic fixtures are written. A passing fixture built around an
incorrect assumption is insufficient evidence.

## Readiness checked on 9 December

The retained REA CLI is6.7.0. Its initial provider report had no configured
native decompiler: Ghidra was unconfigured and Hopper/IDA/Kuna unavailable.
Earlier resource, descriptor, AST, disassembly and isolated native-output
evidence remains valid at its stated boundary; it never established that the
entire G HUB native implementation had been decompiled.

Official [Ghidra12.1.4](https://github.com/NationalSecurityAgency/ghidra/releases/tag/Ghidra_12.1.4_build)
was downloaded into ignored research storage and verified against release
SHA256 `ddac49f903da9d5bac833e5cc79395098b9c33cfd3279be5f31bd00387d2d4db`.
With GHIDRA_INSTALL_DIR set, REA reports the native Linux/x86-64 decompiler,
headless launcher and installed full JDK27 available. No system service,
hardware permission or ordinary audio stream was changed.

Actual native decompilation then succeeded for the pinned capture APO:

- DLL SHA256: `21ab694f61b1558e092b5669c5564451065e9f3e81994e9c594562979763fc46`.
- ClearVoice2 Process at0x180020d00:
  `ev_d8c4ec03c42ee8d43ba0b0079bc5d0831c8313575de0d0dd4fd0fd0166f84769`.
- GatingCompressor Process at0x180023bd0:
  `ev_add4320fcdb9093d9912424aa89330c7da2b10bda96e90c50916abc854f20844`.
- Provider: Ghidra12.1.4, completed default auto-analysis, observed pseudocode.
  Artifact and complete evidence remain ignored research inputs.

The dispatcher identifies sample-rate conversion, metering, high-pass, noise
reduction, gating/compression, multiband processing, vocal changes, modulation,
delay, reverb and limiting. Conditional paths and helper calls must be traced
before assigning a complete chain order or enable-field meaning. The gating
entry includes stateful enable/mix transitions and unnamed helper calls; those
helpers and isolated response measurements remain necessary for reconstruction.
These are static observations, not proof the Rust chain is equivalent.

## Evidence boundaries

| Area | Established evidence | Still required |
| --- | --- | --- |
| UI, catalogue and presets | Retained shipped-artifact/AST/descriptor projections;150 model identifiers and12 PRO X2 presets | Runtime behavior and implemented adapters; catalogue/preset values do not prove support or DSP equivalence |
| Native DSP | Prior guarded synthetic measurements; new REA/Ghidra processing and gating pseudocode | Trace unnamed helpers, validate exact state/parameter meaning and compare isolated/full-chain PCM |
| High-pass/default limiter | Captured native fixtures and Rust comparisons at documented boundaries | Unmeasured transitions/configurations and complete chain acceptance |
| PRO X2 onboard EQ | Public protocol/reference payload goldens and physical getter observations | Explain the reported Apply/readback mismatch without assuming payload agreement proves success |
| Linux playback ownership | Private PipeWire graph and actual stream/client inventory | Complete owned Rust route and processed-output acceptance; the PID is on the client, not the stream row |
| Service/install integration | Process/socket regressions, real hosted user-unit handoff and disposable distro package checks | Final-head CI/public-artifact checks and separate physical active-seat acceptance |

The Linux playback fixture initially placed application.process.id on a stream
row without checking real inventory. The private graph exposed that error; a
native-structure regression failed before the client-identity join was corrected.
Future fixtures must follow actual sanitized observations or a documented ABI.

## Continuing method

For each remaining vendor behavior, record the exact artifact hash and relevant
REA evidence, trace the implementing functions/data and identify unresolved
dependencies. Use isolated synthetic measurements to test that interpretation
before changing Rust behavior. Preserve unknowns explicitly. Firmware state,
driver interaction and runtime configuration may require additional observation
even after the corresponding application code is recovered.

No vendor binary or decompiled implementation is distributed. Product changes
remain original Rust and must carry their own tests and documentation.
