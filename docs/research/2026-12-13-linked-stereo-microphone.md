# Linked stereo microphone dynamics

## Isolated Windows stages

The pinned ClearVoice2 capture DLL from the
[capture format comparison](2026-12-13-microphone-capture-formats.md)
ran each stage in isolation at 44.1 and 48 kHz on a stereo stream. Each
stage saw the same synthetic signals both with both channels driven and
with one channel silent. The tones and level changes differed between
channels. The 6,912 guarded 256-frame calls all returned finite output.

The table gives the RMS change in each active channel when the other input
is added to the same signal. Every silent input still produced zero output.

| Stage | 48 kHz left / right | 44.1 kHz left / right |
| --- | ---: | ---: |
| High-pass | 0 / 0 | 0 / 0 |
| Noise reduction | 0 / 0 | 0 / 0 |
| Gate and compressor | 0.12942 / 0.10449 | 0.13082 / 0.10358 |
| Voice EQ | 0 / 0 | 0 / 0 |
| De-popper and de-esser | 0 / 0 | 0 / 0 |
| Limiter | 0.02198 / 0.04621 | 0.02304 / 0.04387 |

## Linux processing and routing

The direct stereo graph passes both input channels to one Rust processor.
The gate, compressor and limiter use both channels for detection and apply
one gain to both outputs. High-pass, noise reduction, EQ, de-popping,
de-essing and character processing keep independent channel state. The
44.1 kHz converter keeps the stereo channels on the same resampling clock.

In private PipeWire sessions, a loud left tone and a quiet right tone ran
through the 6 dB limiter boost. The published 0.35.0 stereo route scaled the
channels by 1.092 and 1.995. The linked route scaled both by 1.092 at 44.1
and 48 kHz. Channel order, device list, effective defaults and recorder identity
survived Start and Stop. Stops returned each tone to its baseline amplitude.

A separate offline comparison used the 48 kHz Broadcaster 1 stereo capture
from the format study. After aligning by the reported reference delay and
Rust stream latency, RMS error fell from 0.07917 to 0.00051 on the left and
from 0.08276 to 0.00115 on the right. The linked output's peak sample errors
were 0.00269 and 0.00882. This comparison uses generated PCM and one preset.
44.1 kHz waveform equivalence, other stereo presets and physical speech
remain open.

A separate generated AUX0 recording through the ALSA PipeWire PCM verified
Giant, Chipmunk, Robot, Radio and Off on the original input. The published
0.35.0 helper and plugin passed at 48 kHz. At a forced 44.1 kHz graph rate,
0.35.0 could not attach the filter and the development build passed. Giant
shifted the 375 Hz tone to 250.28 Hz, Chipmunk shifted it to 561.87 Hz, Robot
produced 305 and 445 Hz sidebands, and Radio attenuated the 50 and 12,000 Hz
tones. Off and Stop restored the original signal. The recorder kept its
stream identity and the device list and defaults stayed the same. The clean
Arch package check now exercises this route at both rates.

Eight LADSPA tests include distinct left and right tones at both graph
rates. They verify shared gain, channel order and cross-channel leakage.
The 56 Rust stage and chain tests include gate-only, compressor-only and
combined stereo processing across regular and irregular reads. Each case
matches the stereo block processor after the 32-frame adapter delay. The
private service started, restarted and stopped the direct
route for mono and stereo at both rates. The packaged WirePlumber component
must be loaded for new routes to select the stereo plugin. A private test
with the released 0.35.0 WirePlumber component reproduced an apparently
successful stereo start with independent left and right gains of 1.092 and
1.995. The stereo route now checks for the component's advertised stereo
capability before starting. The existing mono policy remains usable with
that older component. If Logilux cannot verify the stereo capability, it
uses the virtual input and explains how to reload the audio session.

The private playback regression also verifies the output-specific disconnect
message. Recreating a sink under the same name rejects an update addressed to
the old serial. Removing the active sink exits the EQ helper while its owner
pipe is still open. Both checks passed with the updated helper and synthetic
devices after the Arch package run found assertions for the older wording.

## Capture provenance

| Capture | SHA-256 |
| --- | --- |
| 48 kHz isolated stages | `46041593b40528512f9ca6419db1e7b79c06d0432fb4ae6246a00648a2b9249b` |
| 44.1 kHz isolated stages | `bc8f1e86f607b7468006dc0f46accdf62174bfaec0db9308fa90c75638344080` |

The proprietary reference binary and raw harness output stay outside the
published source tree.
