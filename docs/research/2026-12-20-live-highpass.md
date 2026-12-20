# Live microphone high-pass transitions

## Native measurement

The standalone first-order high-pass in the PRO X 2 capture APO was measured
at 48 kHz mono and stereo in a private Wine namespace. The guarded harness
exercised an unchanged baseline, a no-op update, a cutoff change from 60 to
250 Hz, enable and disable changes, and matching fresh-instance resets.
Each independently repeated run completed 384 guarded processing calls per
layout. Additional repeated 192-call probes covered disable followed by
re-enable and a cutoff change during dry processing. All parameter and buffer
guards were intact, readback was exact, and reported latency was zero.

| Receipt | SHA-256 |
| --- | --- |
| Main mono | `e982de1a2590b9d6d92cca995b500689e57b1ecf954170a0fa35acaedeecc785` |
| Main stereo | `7de0a90b1a55e4ebddda7b91da8678536162c641b160394c162c311382959295` |
| Cycle mono | `6c0fda29b9c9c8cbf680fba3593f8d67e78babe1cad9d9bdeefee3b5f99749e8` |
| Cycle stereo | `d80d2f4733905c51057463105805d2f561988f3272fd6456fa1e116f666353b3` |

The dynamic results confirm the earlier static observations in
[the initial high-pass reference](2026-12-07-native-dsp-reference.md).
The cutoff approaches its target at each configured 256-frame boundary
using 0.9 of the current value and 0.1 of the target. It snaps near the target
and retains the filter state. Wet/dry enable transitions use an exponential
mix with a 50 ms default settling time to a −100 dB residual, and settle at a
block boundary. The filter state clears once the signal is fully dry. A cutoff
edit continues to converge while dry.

## Independent Rust implementation and comparison

Logilux retains the existing first-order recurrence, interpolation target,
wet/dry mix and chronological block phase. It updates coefficients at the
configured frame boundary and advances the same mix once per frame for every
channel. Stable dry PCM retains its original bits, and a fully dry stage
restarts with clean filter state. This leaves fresh initialization behavior
unchanged.

Offline replay through the built Rust LADSPA module used the exact captured
synthetic input at 48 kHz, with high-pass as the sole enabled effect. The
baseline, no-op update and live cutoff edit matched the native PCM exactly in
both layouts. The maximum absolute normalized sample error was 1.49e-8 for
mono disable, 7.45e-9 for live enable, and 2.40e-6 for stereo disable. The
cycle and cutoff-while-dry comparisons cover the overlapping first 12,288
frames of their recordings. They match within 2.40e-6, including re-enable
with a cleared state. The remaining stereo discrepancy occurs near the end
of the fade, where Logilux retains the same mix for both channels.

The native binary and raw comparison captures remain private research inputs.
Full vendor cleanup-chain equivalence and physical speech remain open.

## Regular input and fallback behavior

Compatible high-pass changes use the same verified live-control update as
noise attenuation and three-band EQ. At the native 48 kHz rate the regular
microphone can also move smoothly between an isolated high-pass and fully dry
processing. The native helper requires an active DSP receipt and the verified
running clock for this dry boundary. On resampled direct graphs, entering or
leaving the fully dry path uses the established graph replacement so stable dry
PCM stays sample-transparent. The virtual microphone's native-rate processing
uses the same Rust high-pass transitions for compatible linked profiles.

Private native helper fixtures on PipeWire 1.6.12 and stock Ubuntu PipeWire
1.6.2 verified an isolated high-pass on the original input, including enable
at 250 Hz, cutoff change to 60 Hz and disable. The measured 50 Hz sinusoid
amplitude was 599.95 dry, 117.66 at 250 Hz, 384.10 at 60 Hz and 599.95 after
disable in 16-bit PCM units. Each edit advanced the DSP receipt once and
opened only the helper's existing reader connection. The original source and
recorder remained connected. The receipt-only fixtures also verified active
high-pass edits after their mapping server closed. All these sessions passed
with zero hardware devices and unchanged defaults.
The full service fixture on PipeWire 1.6.12 also applied saved high-pass-only
profiles and toggled their dry boundary on the original input at 44.1 kHz
mono and 48 kHz stereo. The existing microphone lease and source stayed
selected and prior noise attenuation, EQ and recorder-reconnection checks
passed. The retained recorder measured dry, high-pass and restored low-band
RMS of 0.001190, 0.000135 and 0.001225 at 44.1 kHz mono, and 0.001166,
0.000158 and 0.001131 at 48 kHz stereo. Broadband RMS returned to its original
level after disabling. All three measured intervals delivered continuous finite
PCM. Late policy loading passed with the revised marker.

Microphone policy version 4 identifies the updated graph component. Other
incompatible or unconfirmed microphone changes retain the verified graph
replacement and rollback behavior.
