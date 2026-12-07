# Synthetic high-pass measurements

These are synthetic numerical input and measured native output, captured on
2026-12-07 from an isolated first-order high-pass instance at 48 kHz, stereo,
60 Hz, fresh initialization, eight blocks of 256 frames. No recorded voice,
executable code or vendor assets are included.

Each file is 16,384 bytes: eight blocks, each containing 256 left float32-LE
samples followed by 256 right samples. Tests interleave each block before
calling the Rust processor. sha256.json records the unchanged capture bytes.

Source: LOGI_AUDIO_DTS_CLEARVOICE_2_CAPTURE_APO.DLL, SHA-256
21ab694f61b1558e092b5669c5564451065e9f3e81994e9c594562979763fc46
(full identity and isolated execution procedure in
`docs/research/2026-12-07-native-dsp-reference.md`). The disabled outputs
preserve all input bytes; enabled outputs establish sample-bit comparison.
Other rates, cutoffs, channel counts and live parameter smoothing were not
captured and are not covered by this equivalence claim.
