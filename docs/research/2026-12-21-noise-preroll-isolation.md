# Noise attenuation after a silent microphone startup

## Isolating the remaining room-noise difference

The earlier [startup measurement](2026-12-16-startup-noise-estimate.md#early-room-noise)
showed larger waveform differences on quiet stationary backgrounds than on
recorded speech. The same 48 kHz stereo room-noise input was replayed with
Warm and Vintage and AM. The left channel contains quiet white noise and the
right channel strongly filtered fan-like noise. Both start after one second
of digital silence.

The guarded native reference used the same PRO X 2 capture DLL and preset
parameters as the earlier measurement. This time only maximum noise attenuation
was changed to 0 dB. All 2,880 processing calls across bypass and the two
presets preserved the allocation guards. Bypass reproduced the input bytes,
and both active chains reported 1,280 frames of latency. The Rust LADSPA
plugin was replayed with each complete preset and its zero-attenuation variant.
Alignment accounts for the Rust chain's additional 352 frames.

RMS results below use the 1.50–1.92-second window after the signal begins.
The error is sample difference divided by native output RMS. The level
comparison uses the original factory settings.

| Preset and background | Native / Rust level (dBFS) | Error with factory settings | Error at 0 dB attenuation |
| --- | ---: | ---: | ---: |
| Warm and Vintage, white | −23.04 / −29.81 | 56.02% | 0.0078% |
| Warm and Vintage, fan | −11.47 / −12.56 | 15.89% | 0.0249% |
| AM, white | −21.94 / −33.53 | 77.06% | 0.0010% |
| AM, fan | −17.71 / −21.82 | 48.74% | 0.0070% |

With attenuation set to zero, the measured downstream chain agrees closely.
The larger differences with the factory settings come from the noise stage
and its effect on the subsequent processors. The Rust startup calibration
maintains more room-noise attenuation here. The native output in this window
is within 0.14 dB of its own zero-attenuation result in all four cases. Changing
other cleanup stages to compensate for this difference would therefore alter
processing that already agrees closely in this test.

## Speech following startup calibration

The existing generated soft-speech and fan fixture was replayed with leading
silence of 0, 0.25, 0.60, 1.00, 1.30 and 3.00 seconds, using the isolated
noise stage with the original test settings. The background gain after
0.96–1.20 seconds of fan noise was 0.600–0.692. The first 80 ms speech
projection gain was 0.614–0.721 relative to the mixed input. In every case,
the speech projection was larger than the preceding background gain. The
regression now includes all six starts, checks the established room-noise
attenuation, and requires the onset projection to retain at least 0.55 and
at least 95% of the preceding background gain. The fixture contains generated
speech and noise and requires no proprietary component to run.

The test constrains this startup behavior independently of vendor waveform
agreement. Listening, arbitrary speech and physical microphone acceptance
remain open. No processing parameters changed in this comparison.

## Evidence

- Input PCM SHA-256 `f5b29ee1231b497af18620a4ea6a882e8d151d728f53c03f63ded9b4de1107d6`
- Original factory reference SHA-256 `6cf7ff1015ecf1b68fed01fff59623e32db68891313c8ab76c09890a1a58c0e1`
- Guarded zero-attenuation capture SHA-256 `922e04a26d3abcb1e34c727c79012be6924ec95221f82ff64526f6fe7bfb8e4c`
- Rust LADSPA replay binary SHA-256 `07c02be107a0b1bbe562260f41d4d60bb02b6f5655c1479972dbef3c3cf4b669`
