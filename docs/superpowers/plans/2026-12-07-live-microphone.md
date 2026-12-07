# Live Rust microphone path

Continue the full app with an explicitly started Linux microphone processor while native REA reconstruction proceeds. This adds independent Rust processing; vendor Blue VO!CE equivalence and DTS spatial playback remain separate work.

A background Rust job reads mono 48kHz float PCM from a selected PipeWire source via pw-cat, processes EQ/gate/compressor in Rust, and writes to a private0600 FIFO exported by module-pipe-source. Existing defaults and links are preserved. Consuming apps explicitly choose the new virtual microphone. Stop, failure and service shutdown terminate capture and remove owned resources. Our virtual sources are rejected as inputs to prevent recursion.

- [x] Write failing tests for voice config, PCM framing, bypass and measured processing; implement serde VoiceConfig/VoiceStream and backward-compatible profile defaults.
- [x] Write input inventory tests; implement typed bounded subprocess/FIFO lifecycle with cancellation/backpressure handling and IPC status.
- [x] Verify actual routing with synthetic null-device PCM; never capture the user's microphone during QA.
- [x] Add saved voice controls, source selection, Start/Stop and actual status to Acoustics. Capture begins only on Start.
- [x] Run tests/lint/build and fresh review; update parity/evidence and checkpoint. Keep the current user app running while they inspect it.
