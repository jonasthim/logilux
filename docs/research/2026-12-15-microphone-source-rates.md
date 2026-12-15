# Direct microphone source and graph rates

The 0.46.0 service rejected direct processing for a generated source that
advertised 32 kHz. The private server already ran at a supported 32 kHz graph
rate with the bundled WirePlumber component loaded. The service started a
virtual microphone because it checked the source's advertised sample rate
before calling the native helper. The same check excluded advertised 96 kHz.

The Rust service now asks the audio helper to check direct processing for a
regular input. The helper checks the WirePlumber policy, the exact source's
adapter and the live graph rate. Restart still verifies the selected input and
waits for the verified graph before accepting updated settings.

The first private service fixture used generated mono and stereo inputs. It exercised
matching 32, 44.1, 48 and 96 kHz source and graph rates and a source advertising
96 kHz while the graph ran at 48 kHz. It checked Start, saved profile Restart,
recording activity, refusal to switch to a missing source and Stop. The same
microphone stayed selected and retained its processing lease through Restart,
with no virtual microphone created. At the time, a 24 kHz graph still used
the virtual microphone and preserved the default. A separate private session
without the WirePlumber component verified the missing-policy fallback.
[Run the private fixture](../../CONTRIBUTING.md#test-a-change).

Physical microphones advertising these rates remain to be verified.

## 16 and 24 kHz graphs

The direct Rust filter now converts 16 and 24 kHz graph audio to its 48 kHz
voice chain and back. Its low-rate tests verify whole-buffer and split-buffer
output, shared stereo limiter gain, passband and alias rejection. With all
effects off, the filter preserves the original PCM sample words.

Private PipeWire 1.6.12 and WirePlumber 0.5.21 sessions verified Start,
profile Restart, active capture and Stop for generated mono and stereo inputs
advertising 16 or 24 kHz. The endpoint and defaults stayed the same.
The graph recovery fixture verified Robot's sidebands after forced switches
to both rates while the original recorder stayed open. A separate sequence
let PipeWire choose each rate when opening the next recorder and verified
that Logilux refreshed the effects lease on the same input. A 12 kHz graph
still exercises virtual fallback at Start and dry capture after recovery
fails. These runs used generated audio with hardware monitors disabled.

Dilla 0.2.0alpha38 also measured Giant, Chipmunk, Robot and Radio, followed
by Off, at both graph rates. The isolated test used an AUX0 generated input
advertising the matching rate. Dilla kept its original capture and playback
streams, and the device list and defaults stayed the same. Physical speech
and live calls still need verification.

## 88.2 kHz graphs

The same generated AUX0 input returned `MIC_POLICY 0.51.0 2 no` from the
previous helper with the graph fixed at 88.2 kHz. The development helper and
LADSPA module accept the 147:80 conversion ratio. Two roundings can leave
two graph frames pending at this rate. The converter keeps both frames
without changing the original rates' startup delay.

The private ALSA PipeWire fixture measured Giant at 250.28 Hz, Chipmunk at
561.87 Hz, Robot's 305 and 445 Hz sidebands and Radio's attenuation at 50 Hz
and 12 kHz. After Stop, the 375 Hz input returned to its original level.
The recorder, endpoints and defaults were preserved. A private service test
passed Start, profile Restart and Stop with mono and stereo inputs
advertising 88.2 kHz. A separate graph test switched to 88.2 kHz while a
recorder stayed connected. It also checked a switch made when an app opened
a recorder with an 88.2 kHz graph rate request while the default graph rate
was still 48 kHz. The LADSPA tests check one-frame calls, irregular calls,
stereo separation and the dry path.

At the pinned Windows reference DLL hash
`21ab694f61b1558e092b5669c5564451065e9f3e81994e9c594562979763fc46`,
REA and Ghidra observed matching input and output rate checks and internal
conversion around the 48 kHz chain. The evidence IDs are
`ev_e0517de91e7294568e4d1e59bf64ee0b88665578b77c1b3c32df87bd86b9b145`
for configuration validation at `0x1800222a0` and
`ev_332483f42baf0e3d19858402609146f288e58f4a5c634f8f5a3f82cf9e36af19`
for instance sizing at `0x18001e850`. A guarded offline capture ran 768
calls per layout at 88.2 kHz with Broadcaster 1 and reported 2,914 frames of
active delay. Replay of the original stereo input through the optimized
Logilux plugin measured 0.00195 left and 0.00405 right RMS error after a
shared fractional alignment. Peak errors were 0.09256 and 0.07021.
The replay covered frames 4,096 through 46,999 of the synthetic capture.
The native capture with input samples has SHA-256
`1b91b861637f59d3e25d366179beada628ac529d7bf28cec616e9cd8cdfbaba0`.
Sixteen separate 44.1 and 48 kHz LADSPA replays were bit-identical before
and after the change. Physical speech and waveform equivalence remain open.
