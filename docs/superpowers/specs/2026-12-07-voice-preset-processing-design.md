# Functional PRO X2 voice preset processing

The user explicitly requests the missing Blue VO!CE features alongside the
reference-driven UI. Implement useful original Rust processing for the exact
12 recovered device preset configurations, while continuing independent native
measurements. Do not equate complete feature coverage with vendor bit equality.

## Kernel boundary

A focused dsp::bluevoice module owns typed serde settings using the recovered
protobuf snake_case stage names, plus immutable preset ID/name/settings assets.
BlueVoiceStream::new(rate:f32,settings:&BlueVoiceSettings) validates every field
before construction; support mono48kHz (44.1kHz optional if fully validated).
process(&mut self,samples:&mut[f32])->Result<()> validates the complete input
before state mutation and preserves arbitrary read chunking. All stages disabled
returns finite input bits unchanged. Enabled pipeline bounds normalized output.

Implement actual high-pass, three parametric voice-EQ bands (frequency/gain/Q),
noise reduction, gate with hold/attack/release/maximum attenuation, compressor
with ratio/pre/post gain/attack/release, de-esser, de-popper and final limiter.
Reuse measured high-pass. Other stages are original independent algorithms;
mark unverified timing/coefficients/algorithm equivalence in docs. Every exposed
parameter must have a meaningful effect or be explicitly not exposed.

Noise reduction must estimate stationary noise rather than merely duplicate
the noise gate. Band-sensitive de-essing/de-popping must measurably favor their
configured spectral ranges. Limiter must bound boosted finite input. If a stage
cannot be implemented and behavior-tested, do not claim it as available.

Exact preset numeric data comes from recovered PRO X2 defaults_override JSON
SHA e37944752b45ef020a11491cb4994c867effb8635a74bdbb3b77b4332497c8c5.
Keep factual numerical configs/provenance, no vendor executable/UI/artwork.
Do not apply volume/input-gain-card semantics that have not been established.

## Product integration (root owns)

VoiceConfig gains an optional blue_voice settings field, default None/omitted.
When present, its complete chain replaces legacy EQ/dynamics, retaining global
byte-preserving bypass and profile save/restart semantics. New profile/database
schemas and IPC protect the extra data from old writers; legacy imports remain.
The microphone UI selects real presets and exposes stage-specific controls,
advanced parameters and processing/compatibility status. No physical capture
starts during QA. Synthetic DSP/route tests verify actual effects/lifecycle.
