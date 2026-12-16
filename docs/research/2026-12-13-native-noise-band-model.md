# Native microphone noise band model

The reference is the PRO X 2 ClearVoice2 capture DLL with SHA-256
`21ab694f61b1558e092b5669c5564451065e9f3e81994e9c594562979763fc46`.
The observations cover the standalone noise-reduction API at 48 kHz, mono,
with 256-frame calls and metering disabled.
[Earlier noise-reduction measurements](2026-12-13-native-voice-noise.md).

## Recovery after a falling background level

Five generated sequences held noise at one level for two seconds, lowered it,
then returned to the starting level. Two control sequences stayed at the lower
level. Each sequence completed 3,600 guarded native calls across bypass,
zero attenuation and −30 dB maximum attenuation. The settings used sensitivity
5 and bias 2. Reduction below is relative to the zero-attenuation result
with the native 768-frame delay aligned. The “existing Rust candidate”
contains the background scaling and rising-noise change in PR #137.

| Noise and level drop | Native at 100–250 ms | Existing Rust candidate at 100–250 ms |
|---|---:|---:|
| White, 20.0 dB | −13.58 dB | −1.79 dB |
| White, 12.0 dB | −9.91 dB | −2.56 dB |
| White, 6.0 dB | −7.79 dB | −4.45 dB |
| Quiet white, 9.5 dB | −21.78 dB | −12.70 dB |
| Fan-like, 17.9 dB | −13.64 dB | −2.83 dB |

The 20 dB white-noise drop still measured −20.91 dB after 2.2 seconds. With the
same quiet white noise from startup it measured −12.04 dB in that window.
The fan-like noise drop reached −18.04 dB at 250–400 ms and declined to
−13.47 dB at 2.2–2.6 seconds. The distinct trajectories guided the band model.

## Frequency bands and level tracking

REA with Ghidra identified a 1,024-point transform, a sine window and a
512-frame hop at 48 kHz. The frame helper sums FFT power into 32 weighted
bands. The band centers follow a logarithmic frequency scale with a 700 Hz
offset and 22,050 Hz endpoint, with 33 equal divisions and centers at
indices 1 through 32. Linear interpolation between adjacent centers
reproduces the 32 × 512 coefficient matrix to within 3.0e-8 absolute error.
The frequency weights are calculated from this formula. Raw vendor tables
are kept outside the project source.

The frame helper converts the weighted levels to decibels, updates two
level trackers with different fall times, and calculates band gains from
both tracked levels and the current frame. The gain calculation uses the
current and previous frame’s thresholds and two gain envelopes. At the
standalone API boundary, the maximum attenuation scales the resulting wet
reduction. The recovered parameter conversion reads sensitivity, bias,
maximum attenuation and enable. The measured initial Release values
0, 270 and 1,000 ms produced the same PCM. A separate 6,000-call run
changed Release to 0 and then 1,000 while processing the falling white-noise
sequence. The native API read back both changes and all 307,200 output sample
words matched the unchanged stream. Changing bias in a positive control
changed the following output by up to 0.00651 sample amplitude. This tests
one sequence on the standalone API. The larger G HUB signal chain remains
open.

| Observation | REA evidence ID |
|---|---|
| Input framing at `0x18002e210` | `ev_13455cbeb205c5dd2ae70cd60f00f1e0967dd5c1db42d736cc284fd57d9b5500` |
| Weighting, envelopes and output overlap at `0x18002e410` | `ev_50a39450099e4d0fcd15b9d8ffad7a4e81341eb7d830afdf6413ab9850714078` |
| Frequency weight bytes at `0x180223050` | `ev_218fa77ea5231412f75d95533fb2326b31e4baecc5106b17765c15cffc430594` |
| Level and gain update at `0x18003a470` | `ev_14d9103afae68360f0b1f5956ba507ac62aee20b6f6def32c7f2a81bf46e2402` |
| Transform and tracker initialization at `0x18002da20` | `ev_46ab15fd1072116569073de18fd6fb21aa9564feffb3637947c12a71c199605f` |
| Parameter conversion at `0x1800284a0` | `ev_3e2cbd1645ccdbbe84db387c41e7fd848f7c89352587763ff21999774c494deb` |

## Original Rust prototype

The original Rust prototype calculates its own weights and uses the existing
Rust FFT arithmetic. Of 40 aligned enabled configurations, 39 matched
native output within 3.04e-7 absolute sample amplitude. The remaining
speech-over-fan case had a 4.56e-5 peak error and 1.31e-6 RMS error.
The comparison includes 20 configurations across the level transitions,
constant backgrounds and three generated sentences, plus 20 configurations
sweeping sensitivity, bias, initial Release and maximum attenuation on
two generated signals. Bypass was used to verify the input bytes.

Processing each input in blocks of 157 or 509 samples produced identical
Rust output. The prototype waits for the first 256-frame input block before
emitting native-aligned results, so its causal streaming delay is 1,024
frames. The comparison accounts for the additional 256 frames explicitly.
The 48 kHz mono prototype remains outside the shipping audio path. Integration
still needs latency, saved-control behavior, stereo, live routes and physical
speech verification.

The harness, raw captures, evidence and original model are retained under
ignored `.analysis/rea-voice-noise-20261213/band-model`. The Rust model source
has SHA-256 `76ccd9a4bafc96a93b27c47b8c7bbabebfdfecdce13ee37e51f5d95b3edb8594`.

A subset of the experiment is reproducible from the application candidate.
It tracks the falling-noise input, native output and zero-attenuation
capture. The golden test compares the application output after the causal
adapter and exercises varying read sizes.
[Golden tests](https://github.com/jonasthim/logilux/blob/81e33b9bd3e852eb9b7f39fa49f020c9758858d5/tests/bluevoice.rs) ·
[Fixture source and test command](https://github.com/jonasthim/logilux/blob/81e33b9bd3e852eb9b7f39fa49f020c9758858d5/tests/fixtures/native-noise-band/README.md).

## Stereo isolation and recovery from digital silence

The standalone 48 kHz reference processed unequal left and right signals.
The left channel used changing levels of white noise. The right used a
filtered background and a tone with its own level changes. Each sequence
tested stereo bypass, both channels active, either channel silent, swapped
channels, and each mono channel separately. The experiment repeated those
seven cases with independent intervals of digital silence in the two
inputs. All 10,528 calls used 256-frame blocks, intact allocation guards
and generated PCM. Settings were sensitivity 5, bias 2, maximum attenuation
−30 dB and Release 270 ms.

Bypass returned the input exactly. Either active channel matched its mono
run sample for sample, regardless of the other channel. Swapping the inputs
swapped every output word. The reference reported 768 frames of delay when
enabled. The published 0.59.0 stereo LADSPA plugin processed the same inputs
in 157-frame calls. Accounting for its additional 256 frames, the largest
error without the digital silence intervals was 4.51 × 10⁻⁷ in absolute
sample amplitude and 4.02 × 10⁻⁸ RMS.

Logilux retains the learned background during extended digital silence.
The replay differed from the vendor reference after each silent channel
resumed. At 250–500 ms after the left channel resumed, Logilux attenuation
was 12.73 dB and the reference attenuation was 0.11 dB relative to dry PCM.
The right channel measured 6.59 dB and 0.14 dB in the same interval. The
channel histories remained independent in both implementations. The Rust
regression checks stereo independence against two equivalent mono runs
across read boundaries. Existing tests cover retaining noise calibration
through mute. Physical speech and live parameter changes remain open.

| Generated capture | SHA-256 |
| --- | --- |
| Stereo isolation | `94c65ce1e0c95886de00b5886a548d12dc5371e829058e3243e1ee3f65ebf66f` |
| Stereo with digital silence intervals | `f6d6870ad2851a7c1d4407e5ba28790e2089f236dfe5a30c247b892dacadda18` |

[0.59.0 public packages](https://github.com/jonasthim/logilux/releases/tag/v0.59.0).
