# Native microphone EQ and gate order

## Reference and scope

The PRO X 2 ClearVoice2 capture DLL has SHA-256
`21ab694f61b1558e092b5669c5564451065e9f3e81994e9c594562979763fc46`.
REA/Ghidra traced the original processing dispatcher at `0x180020d00`
(Evidence `ev_d8c4ec03c42ee8d43ba0b0079bc5d0831c8313575de0d0dd4fd0fd0166f84769`).
It calls high-pass, noise reduction, gating/compression, EQ and multiband
dynamics in that order. The standalone EQ initializer at `0x180026e10`
copies an 84-byte config and reads its 60-byte parameters at byte 24
(Evidence `ev_52ac15ee8c84e995834a8a2d7156134afacaf0dc809bbdb578b15a66bf113735`).
The update path supplies three band records to the filter initializer.
The reference probes left both additional outer filters at their inactive defaults.
[REA evidence scope](2026-12-09-rea-evidence-audit.md).

## Synthetic audio measurements

Guarded Wine runs used 48 kHz, 256-frame blocks and one or two input
channels. The namespace exposed no microphone, audio server, ordinary
Wine prefix or hardware. Parameters were checked after initialization, with
finite sample and allocation-guard checks at every block. The test binary
and extracted vendor DLL remained research inputs.

For each channel layout, four standalone EQ configurations completed 64
Process calls. Flat and disabled EQ returned the impulse bytes unchanged.
Broadcaster 1 and a 400 Hz mid-band boost matched the original Rust peaking
filters within 1e-6 on the bundled mono captures. The stereo fixture put its
right impulse at frame 137, and each impulse began at its original frame.

The ClearVoice2 wrapper completed 192 Process calls per layout across dry,
EQ-only, gate-only and both-enabled configurations. The tone alternated
between levels below and above the −30 dB gate threshold. The native
combined output matched the measured gate-only signal passed through the
400 Hz EQ to within 1.3e-5 absolute sample amplitude on both layouts.
The dry wrapper's first nonzero sample was 128 frames after the input's
first nonzero sample. With the gate enabled, the observed delay was 256
frames. The API reported 384 frames for the latter configuration.

Logilux previously ran three-band EQ before noise reduction and the
gate/compressor. The new regression measured a worst-case sample error of
0.04201822 with that order. Moving EQ after noise reduction and the
gate/compressor matched the native combined mono capture within 2e-5 over
irregular application reads after the wrapper and adapter delays were
aligned. The workspace, optimized and headless tests passed, and the saved
microphone profile workflow passed in private PipeWire sessions on both
the regular input and the virtual fallback. Full-chain equivalence, other
rates, runtime EQ transition matching and physical speech acceptance remain open.

## Capture provenance

| Artifact | SHA-256 |
|---|---|
| Standalone EQ harness source | `616e87f059a51e02d05bacd4f603cd8620ab4d830c902ec0f789d6c6281c1294` |
| Standalone EQ harness executable | `31cb4413f364945f9b2041a48d40ec78f7736cf9b4cba3f905202cf76d3f4877` |
| Standalone mono stream | `14e4a3cb108dba81a8ae3ec9fbccd9b5ed4d72ba2b773eae774c1c38b22ca367` |
| Standalone stereo stream | `f8741546ee3ed0425580f72c48709265a1f2cb1db83bd8c786ac7e4362169375` |
| ClearVoice2 order harness source | `1602397063c6243bb288c7ad16a660c048cc5f728a48f5b7254972a45f4e06df` |
| ClearVoice2 order harness executable | `76dcab9d160573f20fb0048cadc91770a9df393db72ccea0d2b6587c4c577e58` |
| ClearVoice2 mono stream | `3a5ba6c08eea65b280e26b32432793b1da5bcc88c3a134b5125d5567dd8bd91f` |
| ClearVoice2 stereo stream | `e332359ea494b5273678e27394a79de6130d583fc14d3831f9f9ecb4b4d7e1f1` |
| Broadcaster mono impulse | `88a16ee46ce8ab47f34f9fe9e992a0fe1bfd55eb5dfc9ab6e0b01b3d589b6dae` |
| Mid-band mono impulse | `452708558a0db5aa91963d6d42a9be74fda4b0d957c247da1a35eef89ca19c8a` |
| Dry gate-order PCM | `1931d3c811ba3cc138c245312f8028d1efd626abbd93204cc0c5213edb72f0c3` |
| Combined gate-order PCM | `8060e1e5448f9f29a55f6ad5f3da3ba015b06981428cb07e8e9fb3eb1d3172b0` |

[Fixture format and test setup](../../tests/fixtures/voice-eq/README.md).

[Native de-popper and de-esser isolation measurements](2026-12-13-native-voice-multiband.md).
