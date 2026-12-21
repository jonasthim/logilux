# PRO X 2 surround speaker voicing

The existing read-only REA/Ghidra reference path identifies the exact PRO X 2
render component and its stream configuration and Process entry point.
[Original render reference](2026-12-11-pro-x2-spatial-reference.md). The retained
DLL SHA-256 remains
`c56348dc9857f35385808c0208e4c0a62b32adaa56baae7e3487a65c77894d0b`.

Two isolated Wine runs each measured 120 cases at 48 kHz, covering 5.1 and
7.1, the Gaming room and all non-LFE input positions with ten tones. Both
receipts were identical and every buffer guard remained intact. The aggregate
receipt SHA-256 is
`73ca805d16188c28af64bf757f80493cd5d7d9e5f7cee5cbe230c6dd38367222`.
A separate 240-case matrix used ten intermediate frequencies and two input
amplitudes (0.05 and 0.2). Its duplicate receipt SHA-256 was
`59f8eda3165c27ca744ac43801f0342c0b75368e93538a5b188fdac1a8a64520`.
A third 120-case matrix exercised ten new frequencies at amplitude 0.07,
with duplicate receipt SHA-256
`bd93ff08a4b605de6649bf844f28ae6860c4286ce0c73291c6293c14d9ca58c4`.
All reference sessions were isolated from hardware, host audio and the network.

## Independent response design

The baseline renderer often undershoots the measured native aggregate energy,
particularly for low bass and parts of the midrange. For each of five
speaker groups, the two public ear impulse responses are retained. The
independent input voicing applies one fixed broadband gain and two broad
standard peaking filters at 63 and 500 Hz. Their rounded settings are fitted
to the first tone matrix; the intermediate-frequency matrix informs the
choice of two broad filters rather than narrower or more numerous filters.
Both ears and mirrored speaker positions receive the same input shaping,
preserving the open directional responses and their relative timings.

The third matrix is separate from the fit and design selection. It compares
the two-ear energy (averaging left/right counterparts when present) at ten
frequencies from 50 to 15000 Hz. The error below is RMS magnitude error in dB.
The final two columns restrict the same matrix to frequencies below 4 kHz.

| Speaker group | Previous | Shaped | Previous below 4 kHz | Shaped below 4 kHz |
| --- | ---: | ---: | ---: | ---: |
| Front | 4.74 | 2.70 | 4.82 | 2.43 |
| Center | 6.01 | 4.46 | 5.57 | 2.74 |
| 5.1 rear | 6.86 | 4.70 | 6.83 | 3.10 |
| 7.1 rear | 7.35 | 4.73 | 6.44 | 2.56 |
| 7.1 side | 8.12 | 4.65 | 8.04 | 2.23 |

Across all five groups the aggregate RMS magnitude error improves from
6.72 to 4.32 dB. High-frequency directional resonances and cancellation
still differ at individual ears. The independent shaping contains no vendor
PCM or imported filter coefficients. Physical listening, mixed-source
perception and full vendor binaural impulse-response equivalence remain open.

The shared Rust renderer applies each input's saved speaker and room gain
before frequency shaping and convolution. The LFE path and final stereo
peak protection retain their existing behavior. The filter coefficients are
computed for each supported graph rate and use separate channel histories.

## Local verification

The optimized Rust workspace passed 1,384 tests (74 ignored), including seven
spatial renderer tests, with zero failures. Strict workspace Clippy passed.
The private PipeWire server rendered 5.1 and 7.1 on both the in-place and
exported playback paths, including comparisons with the independent offline
renderer and live room and gain changes. Both in-place surround layouts
also recovered their last applied curve after a private WirePlumber restart.
All four sessions completed without hardware devices or default changes.
Local native builds used the system libturbojpeg; hosted builds use the
vendored static library. Physical listening remains outstanding.

## Policy and plugin version agreement

The new voicing uses policy marker `logilux-in-place-surround-v5` and distinct
`logilux_surround_51_voicing` and `logilux_surround_71_voicing` LADSPA labels.
An application cannot use an earlier surround policy to confirm the new
renderer. The release test harness models the preceding policy's marker and
label requests in a private copy. It lists the live metadata to verify that
only the preceding surround marker is present, then selects Automatic and
requires the exported renderer for both layouts. The measured PCM follows
the updated Rust renderer, including live gain and room adjustments.
The fixture keeps its original baseline as the automatic output.

Five private sessions verified the earlier-policy fallback, updated direct
surround with live controls, both direct policy-restart recovery cases, and
late policy loading. All passed with zero hardware devices and unchanged
defaults. The compiled audio driver passed its 11 Python tests; the release
workflow now runs the previous-policy case using the same tested binaries.
