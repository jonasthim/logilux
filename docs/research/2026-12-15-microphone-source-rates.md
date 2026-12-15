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

The private service fixture uses generated mono and stereo inputs. It exercises
matching 32, 44.1, 48 and 96 kHz source and graph rates and a source advertising
96 kHz while the graph runs at 48 kHz. It checks Start, saved profile Restart,
recording activity, refusal to switch to a missing source and Stop. It also
checks that the same microphone stays selected, retains its processing lease
through Restart and creates no virtual microphone. A 24 kHz graph still uses
the virtual microphone and preserves the default. A separate private session
without the WirePlumber component verifies the missing-policy fallback.
[Run the private fixture](../../CONTRIBUTING.md#test-a-change).

Physical microphones advertising these rates remain to be verified.
