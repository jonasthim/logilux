# PRO X 2 surround LFE response

The existing read-only REA/Ghidra reference path identifies the exact PRO X 2
render component and its stream configuration and processing entry points.
[Original render reference](2026-12-11-pro-x2-spatial-reference.md). The retained
DLL SHA-256 remains
`c56348dc9857f35385808c0208e4c0a62b32adaa56baae7e3487a65c77894d0b`.

Two isolated Wine runs each measured 84 cases at 48 kHz, covering 5.1 and 7.1,
all three room selectors, and fourteen tones on input slot 3. Every buffer
remained guarded and finite. Both aggregate receipts matched SHA-256
`a258929f431acb75b9983de22ed7e4d4022bf15e1a0b10e07be3dd46934f23a7`.
The 48-case follow-up used twelve intermediate tones at 0.05 and 0.25 input
amplitudes in both layouts, again with duplicate matching receipts
`cad4a2f7c4efb3d395ea12d8c9be2688cad4f9addc1df51ffc5343094f9fdd3c`.
A separate 15-case refinement measured the attenuation near 140 and 3000 Hz
with duplicate receipt SHA-256
`21ef56bcc85835f1108484e5ccc6ec07e7fe205b623e5f349a15e927c3848a03`.
All reference sessions had no network, audio device, or host audio server.

The native render produced identical aggregate levels for each room selector
and both layouts. The reference's near- and far-ear differences on this slot
are small. The independent model keeps the LFE centered. Representative
per-ear amplitude ratios (input to output) are below.

| Frequency | Native average | Previous one-pole |
| ---: | ---: | ---: |
| 20 Hz | 0.241 | 0.247 |
| 40 Hz | 0.702 | 0.237 |
| 63 Hz | 1.548 | 0.221 |
| 80 Hz | 1.829 | 0.208 |
| 100 Hz | 1.228 | 0.192 |
| 120 Hz | 0.493 | 0.177 |
| 140 Hz | 0.0713 | 0.163 |
| 200 Hz | 0.0691 | 0.129 |
| 500 Hz | 0.0199 | 0.0584 |
| 1000 Hz | 0.00749 | 0.0298 |
| 4000 Hz | 0.000165 | 0.00758 |

## Independent implementation

The renderer uses standard high-pass, low-pass, peaking and high-shelf biquads
with a separate narrow attenuation filter. These were fitted to aggregate
measured RMS ratios with additional priority on bass frequencies. The
rounded design parameters produce approximately 0.63 dB RMS error on the
seven intermediate bass frequencies (30–180 Hz, including the fitted 140 Hz
attenuation), compared with 12.48 dB for the previous one-pole response. They
also improve the high-frequency attenuation substantially. The narrow
reference attenuation near 3000 Hz remains different, in a region whose
measured amplitude is below 0.001. The implementation uses independent
standard filter equations, with no imported vendor coefficients or PCM.

The same rate-specific f64 filter cascade processes the LFE channel in both
surround layouts and every room mode. Individual speaker gain is applied
before filtering, and the final stereo peak protection remains in effect.
The direct WirePlumber graph uses a new policy marker and LADSPA labels to
identify the updated playback renderer on upgrades. The virtual-output path
uses the same Rust response. Physical listening, measured phase and full
vendor binaural equivalence remain open.

## Linux verification

A generated tone regression checks ten measured frequencies at each of
44.1, 48, 88.2, 96, 176.4 and 192 kHz with a 2.5 dB bound. The existing
speaker-level, room, fragmented-frame and filter-resampling tests also pass.
The private direct and virtual-output playback fixtures now send simultaneous
80 Hz and 140 Hz tones on the LFE channel, compare both stereo output ears
and require the settled 80 Hz amplitude before accepting a measurement
window. The native reference ratio is approximately 25.7. Both layouts and
both routes passed with observed ratios near 27.3 (approximately 27.0 after
an EQ update). The separate 5.1 and 7.1 direct policy restart cases and the
late policy loading case also passed. All five private sessions reported zero
hardware devices, unchanged defaults and removal of owned audio servers.

The local optimized audio verification used the host's libturbojpeg because
CMake is unavailable in this environment. This is a local camera-library
linkage choice; the audio code, DSP plugin and policy were built from this
revision. The release workflow continues to build the bundled camera library.

The optimized full workspace passed 1,381 tests (74 ignored), formatting and
strict all-feature, all-target Clippy passed.
