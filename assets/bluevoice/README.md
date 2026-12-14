# PRO X 2 voice preset parameters

`pro-x2-presets.json` contains the exact IDs, names and processing parameters of
the twelve recovered PRO X 2 presets. These are factual configuration data,
not vendor code, UI or artwork. `provenance.json` identifies the original
plaintext hashes and byte ranges.

The source is G HUB Windows 2026.8.1032159, build 894860, device depot
`097fdd67-a78f-4e1f-8807-f2fc4f951705`. Its SHA256 is
`b1d97c9e94ce81d2f0df57dd862e61eb4c5f6cb3b01588159ee1add814faaad9`.
The decrypted `pro_x2_wireless_headset_defaults_override.json` is 37,038 bytes,
SHA256 `e37944752b45ef020a11491cb4994c867effb8635a74bdbb3b77b4332497c8c5`.
Decryption used an already available public content key; extracted JSON hashes
matched the depot header. Digital signatures were not independently verified.

The default assigned preset is **Broadcaster 1**, ID
`c99c2242-ccb7-42bd-bca0-44ba5edd9312`. It includes high-pass 70 Hz and EQ bands
150 Hz/+11 dB/Q 0.5, 400 Hz/−12 dB/Q 1 and 6200 Hz/+8 dB/Q 5. The displayed
noise reduction value of 5 dB means **sensitivity**, while maximum attenuation
is −10 dB. All numeric processing parameters have been preserved exactly.

Settings use the recovered `logi.protocol.microphone.BlueVoice2.Settings` stage
and field names in snake_case. Frequency is Hz; gain, sensitivity, bias,
threshold and attenuation are dB; attack, release and hold time are ms; Q and
compression ratio are dimensionless. Validation uses the recovered UI ranges,
including the low-band frequency minimum override of 5 Hz. UI limits are not
claims about native DSP validator limits.

Volume, input gain and gain-card references are deliberately excluded because
their application semantics are unproven. FM's misspelled `innputGainCardId`
is also excluded rather than silently corrected. Optional AGC fields are absent
from these presets and are unsupported. Unknown fields in a settings payload
are rejected.

## Independent Rust processing

`BlueVoiceStream` processes mono 48 kHz float PCM without device access. Stages
are separate replaceable components: reused high-pass, three RBJ peaking EQ
filters, spectral noise reduction, gate, broadband compressor, de-popper,
de-esser, and the reconstructed native limiter. The high-pass has previously
captured 48 kHz/stereo/60 Hz comparisons. The limiter matches 24,576 captured
native output words from fresh default 48 kHz/stereo instances. Its mono adapter
uses the same reconstructed channel-independent core. Nondefault limiter
parameters follow recovered source formulas and have not been independently
captured. Gate/compressor factory configurations now have stereo/mono synthetic
captures, with [explicit numerical and timing boundaries](../../docs/research/2026-12-10-gating-factory-matrix.md).
**The other algorithms are original implementations. Matching preset parameters
and these component captures does not establish vendor full-chain timing,
coefficient or PCM equality.**

- EQ uses the actual three frequency/gain/Q tuples.
- Noise reduction uses a 1,024-point transform, a sine window, 512-sample hops
  and 32 frequency bands. The band envelopes follow the measured 48 kHz mono
  reference. The adapter adds one 256-frame block of causal buffering to the
  native 768-frame delay, for **1,024 samples / 21.33 ms**. At the standard
  saved Release value of 270 ms, the slow gain envelope uses measured opening
  timing. Logilux uses that value when loading a factory preset. The recovered
  AM asset stores 130 ms. Both values produced identical native PCM, and
  270 ms gives the closer Logilux response. Custom Release values adjust gain
  recovery. Fully silent input
  frames preserve the learned room estimate. See the
  [native model measurements](https://github.com/jonasthim/logilux/pull/139).
- Gate/compressor processing uses measured per-stage peak histories shared across
  channels, 32-frame
  gain interpolation, quantized gate hold, dual gate envelopes and cascaded
  compressor envelopes. It preserves the configured threshold, attenuation,
  ratio, pre/post gain and timing controls. Eleven preset entries (ten distinct gate/compressor configurations) match
  captured PCM exactly on tested builds; Warm's level-change case has at most
  75 differing mono words, bounded by 2e-8 absolute error. This is a captured
  component boundary, not a universal bit-equality claim.
- Each enabled gate/compressor stage adds 128 samples of core signal delay.
  The combined mono adapter adds another 32 samples: **288 samples / 6 ms**
  with both stages enabled, **160 samples / 3.33 ms** with one and zero with
  neither. The initial gate envelope is open. Even a 0 dB gate floor retains
  the enabled stage's delay. Changes use the existing explicit restart workflow;
  native live parameter/bypass transitions remain unverified.
- De-esser and de-popper share a two-band cleanup stage. Detectors use twice
  the saved Q, and the gain filters use half that Q. Each band follows its saved
  threshold, attenuation limit, attack and release with a shared 4:1 compression
  ratio. The stage detects both bands before applying reductions and uses a
  128-frame lookahead plus one 32-frame causal buffering block. Either band
  enabled adds **160 samples / 3.33 ms** to the mono live chain. [Captured
  mixed transients](../../tests/fixtures/native-cleanup-bands/README.md).
- The limiter uses the reconstructed native linked peak/gain envelopes,
  smoothed dB boost, lookahead and hard normalized ceiling. The mono streaming
  adapter adds **160 samples / 3.33 ms** of latency (128 native ring samples plus
  32 samples of explicit buffering). Disabled limiting adds no delay. Noise
  reduction and limiting together add **1,184 samples / 24.67 ms**. With gate
  and compressor also enabled, those stages total **1,472 samples / 30.67 ms**.
  Adding the band cleanup stage brings all buffered cleanup to **1,632 samples /
  34 ms**. Buffered tails require further input. A finite recording can append
  the total enabled-stage delay in zero samples and trim that leading delay.

All enabled chains normalize finite input to [−1, 1]. The gate/compressor input
and the later limiter input are bounded to [−16, 16] as application policies protecting each
accepted numerical domain; these policies are not proof of the vendor chain's
normalization. Final normalized output is clamped to [−1, 1], even if limiting
is disabled. A completely disabled chain preserves all finite PCM bits,
including signed zero and out-of-range finite values. Configuration and the
entire input read are validated before any state/sample mutation. History and
frame phase persist across arbitrary caller chunk boundaries.

Noise reduction shares its fixed transform tables within the audio process.
The benchmark compares the same generated input through the isolated stage
and complete chain. [Processing measurements](../../docs/research/2026-12-13-noise-fft-performance.md).

Synthetic tests cover gain/frequency/Q, noise attenuation and tone preservation,
noise calibration after initial silence, STFT roundtrip/latency, measured gating,
compressor response, frequency-selective band reduction, limiter boost/bounds/timing,
exact captured component integration with arbitrary reads, 160/672/960-sample
impulse latency, parameter validation, bit-preserving disable and chunk invariance
for all twelve presets. These tests do not capture physical microphones.
The [gate/compressor native fixtures](../../tests/fixtures/gating/README.md) and
standalone limiter fixtures cover individual stages. The [full preset captures](../../tests/fixtures/native-cleanup-presets/README.md)
compare all cleanup stages for Warm and Vintage, Broadcaster 1 and AM on
generated 48 kHz mono input after aligning the stream delays. Physical speech and wider
preset coverage remain open.
