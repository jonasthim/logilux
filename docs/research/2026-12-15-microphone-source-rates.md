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

### Conversion and combined cleanup

A conversion-only impulse run averaged all 147 phases of the 88.2 kHz
conversion clock. The reference impulse peak arrived 528 frames after the
input, and Logilux’s arrived after 91 frames. Passband phase added −0.387
and +0.381 frames respectively. At 22 kHz the two-way converter retained
0.777 of the input amplitude in the reference and 0.520 in Logilux. Both
were within 0.003 of unity at 6 kHz.

Using the offset predicted by those impulses and the known 48 kHz adapter
delays, the conversion-only rich stereo replay had 0.00030 left and
0.00020 right RMS error. The same signal through the full Broadcaster 1
preset measured 0.00589 and 0.00724. Omitting EQ on both sides lowered the
errors to 0.00111 and 0.00167. Omitting the band cleanup stage lowered them
to 0.00204 and 0.00180. The source of the combined-stage difference remains
open.

| 88.2 kHz stereo reference capture | Guarded calls | SHA-256 |
| --- | ---: | --- |
| Conversion impulses | 576 | `e2ac9924527b8942ee0e9f7c80e1a20613ba40d8c18b6c96fd890e32bf7f5e04` |
| Individually enabled stages and full preset | 1,728 | `0cc9d476b02e4672a20a184f6d811d7192fc20956ecd4604a59908201ab665b1` |
| Individual stage omitted and full preset | 1,536 | `cf45cd4f944e2feca3e75e456901f47204938356653c97a9ddb6f0c2f64c433f` |

## 22.05, 176.4 and 192 kHz graphs

The same native configuration validator accepts matching input and output
rates from 22,050 to 192,000 Hz. Guarded runs with Broadcaster 1 completed
768 calls per stereo rate at 22.05, 176.4 and 192 kHz. The development
PipeWire route converts these standard graph rates to 48 kHz and back.
At 176.4 kHz it can keep up to four graph frames pending across a conversion
boundary. Its dry path preserves sample words.

Private graph checks verified the actual 22.05, 176.4 and 192 kHz clocks
during rate changes and preserved the original recorder, input and defaults.
The service exercised Start, saved-profile Restart and Stop with mono and
stereo sources at all three rates. Separate ALSA PipeWire runs at 176.4 and
192 kHz verified all four character voices, both band-cleanup controls
and Stop through the same recorder. The first runs of the two highest rates
alongside the other local suites missed tone-amplitude checks. Both passed
with the same assertions when run one at a time, as in the Arch package
workflow. Performance under competing load and physical inputs remains open.

| Stereo reference rate | Reported native delay, frames | SHA-256 |
| --- | ---: | --- |
| 22.05 kHz | 763 | `c186df6a5dd6e2cb466aaa25365a5c9340d5b5d41859a7025316a150396e48ce` |
| 176.4 kHz | 5,812 | `6d8f6bc2309708188d5d4a4ad5d9a59507f07ef5ef1911a84d350cf737d573ec` |
| 192 kHz | 6,326 | `a797e2a1c2dbdeb21ec1d473872f96d6670cf7438322acf3e0d69118682a525b` |

### ALSA measurement stimulus

In a 176.4 kHz run, the recorded 12 kHz tone jumped about 2.1 radians
within a measurement window while the fixture's `pw-cat` error count rose
from 2 to 6. The de-popper check measured a 0.706 gain for that tone.
Shorter windows on either side of the discontinuity retained the tone's
amplitude. Generating the PCM file at the graph rate still produced
player errors.

The ALSA measurement now generates the same three tones with PipeWire's
built-in oscillators and mixer. All original assertions passed in three
runs each at 176.4 and 192 kHz and in runs at 32, 44.1, 48 and 88.2 kHz.
The retained recorder, endpoints and defaults were preserved. PipeWire
still reported some errors on the fixture nodes, so these runs establish
repeatable measurements within the tested conditions. The recovery tests
keep the file-backed fixture. The oscillator depends on a monitor link and
stopped supplying PCM in a private WirePlumber restart trial.
[PipeWire filter chain](https://docs.pipewire.org/page_module_filter_chain.html).

### Dilla on a 192 kHz graph

Dilla 0.2.0alpha39's built-in mic test ran against the 0.52.0 candidate
in a private PipeWire 1.6.12 and WirePlumber 0.5.21 session. The graph
ran at 192 kHz. Dilla captured the generated AUX0 source through its
48 kHz stereo ALSA PipeWire stream. The original capture stream,
playback stream, endpoint list and defaults stayed the same throughout
Giant, Chipmunk, Robot, Radio and Off. No virtual Logilux input appeared.

A recording of Dilla's playback measured the expected Giant and Chipmunk
pitches at 250.28 and 561.87 Hz. Robot produced 305 and 445 Hz sidebands.
Radio reduced the 12 kHz to 375 Hz amplitude ratio to about 11% of its
initial value. Off returned the dominant tone to 375 Hz. This check used
generated audio. Physical speech and a live call remain open.

## Stereo conversion callback cost

The development converter mirrors its stereo history so a filter window is
contiguous and shares each coefficient across the two channels. It accumulates
each channel in the original sample order. The mono converter uses the
scalar circular history.

The benchmark ran optimized LADSPA modules on one core of an AMD Ryzen 7
7800X3D. Each trial processed two seconds of generated input in 1,024-frame
callbacks. The stereo input used 375 and 6,170 Hz on the left and 1,650 and
14,500 Hz on the right, with independent amplitudes. Both modules used the
same input, Broadcaster 1 controls and benchmark process. The table gives
median thread CPU time across three paired batches of five measured
trials. The callback column gives the median of the three per-batch 95th
percentiles after warmup.

| Stereo graph rate | Previous CPU time per two seconds | Development CPU time per two seconds | Previous and development callback p95 |
| --- | ---: | ---: | ---: |
| 88.2 kHz | 37.15 ms | 30.50 ms | 276.7 µs / 229.3 µs |
| 176.4 kHz | 49.49 ms | 33.58 ms | 206.9 µs / 145.5 µs |
| 192 kHz | 49.21 ms | 35.07 ms | 199.1 µs / 145.0 µs |

All 28 combinations of mono or stereo, seven graph rates and two control
settings produced the same PCM hashes in both modules. The unit test also
compares the two stereo outputs with independent mono runs across
conversion windows.

In a separate monitored replay, both baseline ALSA fixtures passed while
sharing one CPU and their retained recorders reported zero errors in
`pw-top`. The setup streams recorded errors during the run. The cause of
the earlier missed amplitude checks with several local suites running
remains open.

## Upper passband on fast graphs

An isolated native stereo reference ran 2,040 guarded calls at each of
88.2, 96, 176.4 and 192 kHz. The conversion-only case used generated impulses
to cover every clock phase. A separate generated 20 kHz tone through the
optimized Rust plugin confirmed the impulse measurement. The columns give
retained amplitude as a percentage of the original.

| PipeWire graph | Native reference | Previous Rust converter | Development converter |
| --- | ---: | ---: | ---: |
| 88.2 kHz | 99.93% | 98.06% | 99.77% |
| 96 kHz | 99.94% | 96.94% | 99.73% |
| 176.4 kHz | 99.93% | 83.60% | 93.84% |
| 192 kHz | 99.93% | 81.48% | 91.94% |

The exact development module also processed a 30 kHz test tone on each
graph. Its 18 kHz alias stayed below 0.09% of the input amplitude. The alias
rose from 0.036% to 0.085% at 176.4 kHz, and fell from 0.140% to 0.039% at
192 kHz. Generated stereo conversion replays from 16 through 48 kHz matched
the previous module byte for byte.

The first wider filter changed the delay into the 48 kHz cleanup chain
and increased the 176.4 kHz Broadcaster 1 waveform error in two independent
synthetic captures. The revised design retains the 64-tap input delay at
176.4 and 192 kHz and uses a lighter taper there. Its left and right RMS
errors on the first 176.4 kHz capture fell from 0.001773 and 0.004585 to
0.001578 and 0.004352. Both channels also improved in the second capture.
The additional 96 kHz and 192 kHz captures measured small increases on
their right channels. These are sample comparisons after latency
alignment. Physical listening, other presets at these rates and exact
reference conversion remain open.

Private PipeWire 1.6.12 sessions replayed all four character effects, signal
cleanup and Stop at 88.2, 96, 176.4 and 192 kHz. Each ALSA capture retained
the same stream, the selected synthetic AUX0 input and the original default
devices. The DSP tests also compare stereo with separately processed mono
channels and check passband and anti-alias behavior across the tested rates.
