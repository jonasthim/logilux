# Microphone noise calibration across a mute

An offline replay compared a digital-zero mute with the same mute containing
a residual of `1e-9` on both channels. The 0.63.0 release source preserved
its noise estimate through zeros. The residual let the estimate decay and
the first background after unmute came through louder. The candidate treats
samples below half a step of signed 24-bit PCM as silent for noise learning.
The residual still passes through the signal path.

The existing calibrated-background test failed when the three-second mute
contained that residual. Resumed gain was 0.999 in the first measured
return window, with 0.513 in an uninterrupted run. The updated test covers
both mute levels with high-pass enabled and disabled. All 41 BlueVoice
integration tests and five noise-stage unit tests passed.

## Recorded-speech comparison

The two stereo inputs each contain 245,760 frames at 48 kHz. A generated
background starts at frame zero. The mute covers frames 48,128 through
72,063 and speech starts at frame 99,840. The speech is the first 122,880
frames of the normalized 0.60-second lead-in example from the
[startup study](2026-12-16-startup-noise-estimate.md), with
LibriSpeech utterances `1580-141083-0000` and `1089-134686-0000`.
[LibriSpeech dataset and license](https://www.openslr.org/12).

The generated backgrounds use independent white noise from NumPy PCG64,
seed 16122026, then the recursive filter
`y[n] = a × y[n-1] + (1-a) × x[n]`, starting at zero.
The left background uses `a = 0.90` and RMS 0.004 throughout.
The right starts at `a = 0.93` and RMS 0.008. When the mute ends, the right
uses another generated background at `a = 0.97` and RMS 0.002.

The release comparison uses Rust source `cbaf198e5aef8a207af2441b0b883587e7785e1e`
and the same guarded PRO X 2 ClearVoice2 capture reference as the
[factory cleanup tests](2026-12-16-recorded-speech-cleanup.md). Each pair
ran bypass and all 12 presets for 12,480 guarded native calls. Native
latency was 1,280 frames, and the Rust chain added 352 frames in this replay.
Native bypass returned the exact input PCM.

| Input | Float32 PCM SHA-256 | Guarded capture SHA-256 |
| --- | --- | --- |
| Digital zero | `ad1820884dfa0d01abf5b4616dc3f55e9823e57d6f2e6927f5ab745452767aed` | `211a07f6330bb0963d1c8a47e8b1f08283c7ddb9d4d74876f02ab8738d944b65` |
| Residual | `4b622b4c26c83292ea91f6541cba735809d6f244aefbda600c7176b28ebc03c0` | `d3ff42354a258845768a689638f2d8194f961911d5ebbd6f1903fe7f8cd1d83e` |

For each build, the table compares the two mute inputs using aligned RMS
sample difference divided by the RMS of that build's digital-zero render.
It reports the largest value across the 12 presets and both channels.

| Window | Native reference | 0.63.0 Rust | Candidate |
| --- | ---: | ---: | ---: |
| First 200 ms of background after mute | 0.0072% | 262.77% | 0.00005% |
| First 500 ms after speech starts | 0.0083% | 908.76% | 0.00009% |
| Rest of the recorded speech | 0.0084% | 24.63% | 0.00116% |

The large relative numbers use the attenuated baseline as denominator.
Across the presets, the native reference's background during the first
200 ms after mute was 3.05–10.46 dB louder than the current Rust
digital-zero path. The candidate preserves the existing Rust calibration
policy for both inputs. All 12 digital-zero candidate renders match the
previous Rust renders byte for byte. Voice quality on a physical microphone
and full-chain vendor equivalence remain open.

## Replay through the regular PipeWire source

Four private PipeWire sessions compared the two mute inputs using AM with
the checksum-verified 0.63.0 package preview and the candidate. WirePlumber
0.5.21 ran the package's policy on PipeWire 1.6.12 with hardware monitors
disabled. A paced FIFO fed the regular 48 kHz stereo source. One PulseAudio
recorder stayed connected through the mute, speech and Stop in each run.
The source and recorder retained their object identities and the default
input, default output and visible source list stayed the same.

An initial run used the default graph quantum and captured the two candidate
inputs at different phases of the DSP's 512-frame hop. It measured up to
23.13% RMS difference. The controlled comparison below uses a 512-frame
PipeWire quantum and 512-frame FIFO writes. The measured capture offsets
were multiples of 512 frames for all four runs.

| Window | 0.63.0 preview | Candidate |
| --- | ---: | ---: |
| First 200 ms of background after mute | 267.28% | 0.045% |
| Later background before speech | 899.42% | 0.075% |
| First 500 ms after speech starts | 911.47% | 0.070% |
| Rest of the recorded speech | 24.61% | 0.0072% |

The values are the larger of the two channels' RMS differences between
the digital-zero and residual captures, relative to the digital-zero
capture of the same build. These checks cover one preset and matched
48 kHz stereo transport. They used recorded speech and generated noise.

## 96 kHz session with conversion around the 48 kHz chain

A second four-session AM comparison doubled each input frame to feed a
96 kHz stereo source. PipeWire used a fixed 1,024-frame quantum and the
FIFO used 1,024-frame writes. The microphone chain still ran at 48 kHz
through Logilux's rate conversion. The measured recorder offset was the
same in all four captures. Each recorder stayed on its original source
through Stop, and the visible sources and defaults stayed the same.

| Window | 0.63.0 preview | Candidate |
| --- | ---: | ---: |
| First 200 ms of background after mute | 264.88% | 0.0166% |
| Later background before speech | 919.51% | 0.0277% |
| First 500 ms after speech starts | 889.56% | 0.0248% |
| Rest of the recorded speech | 24.15% | 0.0027% |

The percentages use the same paired RMS measure as the 48 kHz comparison.
The 96 kHz input SHA-256 values were
`5e2694457e9c2a6aaa53d068f70513a675e8e23f44e63166c505f1238beba96d`
for zero and
`e963218764444e9a9bfa66ef793afae61ef4114eeefd3e3a557e73b32e4f5573`
for the residual.
