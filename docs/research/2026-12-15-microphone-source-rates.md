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
