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
captured. **The other algorithms are original implementations. Matching preset
parameters and two measured stages does not establish vendor full-chain timing,
coefficient or PCM equality.**

- EQ uses the actual three frequency/gain/Q tuples.
- Noise reduction uses a 512-point sqrt-Hann STFT with 128-sample hops, spectral
  power tracking and a stationary-noise estimate. It calibrates over the first
  32 non-silent frames (about 85 ms), then tracks noise slowly while excluding
  large spectral rises. Starting during speech can color the initial noise
  estimate. Sensitivity controls over-subtraction, bias raises the noise
  estimate, maximum attenuation sets the gain floor, and release controls gain
  recovery. It adds a fixed **512 samples / 10.67 ms** of latency. The last 512
  samples remain buffered until further input arrives; callers exporting a
  finite recording can append 512 zero samples and trim the leading delay.
- The gate uses a peak detector with 5 ms decay, a hold counter, and independent
  opening/closing gain smoothing. Its floor is the configured maximum
  attenuation; it does not replace stationary-noise estimation.
- The compressor applies pre-gain, detects peaks with a 5 ms decay, derives
  threshold/ratio reduction in dB, smooths it with attack/release, and applies
  post-gain.
- De-esser and de-popper use unity-center band-pass filters with configured
  frequency/Q. They reduce only the selected band, with threshold, attenuation
  floor and attack/release dynamics; remaining frequencies pass through.
- The limiter uses the reconstructed native linked peak/gain envelopes,
  smoothed dB boost, lookahead and hard normalized ceiling. The mono streaming
  adapter adds **160 samples / 3.33 ms** of latency (128 native ring samples plus
  32 samples of explicit buffering). Disabled limiting adds no delay. Noise
  reduction and limiting together add **672 samples / 14 ms**. Their buffered
  tail requires further input; a finite recording can append 672 zero samples
  and trim the leading delay when both are enabled.

All enabled chains normalize finite input to [−1, 1]. After the effects, the
limiter input is bounded to [−16, 16] as an application policy protecting its
accepted numerical domain; this policy is not proof of the vendor chain's
normalization. Final normalized output is clamped to [−1, 1], even if limiting
is disabled. A completely disabled chain preserves all finite PCM bits,
including signed zero and out-of-range finite values. Configuration and the
entire input read are validated before any state/sample mutation. History and
frame phase persist across arbitrary caller chunk boundaries.

Synthetic tests cover gain/frequency/Q, noise attenuation and tone preservation,
noise calibration after initial silence, STFT roundtrip/latency, gate hold and
envelopes, compressor response, frequency-selective band reduction, limiter
boost/bounds/timing, exact native-adapter integration with arbitrary reads,
160/672-sample impulse latency, parameter validation, bit-preserving disable and
chunk invariance for all twelve presets. These tests do not capture physical
microphones. The standalone limiter's native PCM fixtures are separate synthetic
reference evidence, not proof of complete preset-chain equivalence.
