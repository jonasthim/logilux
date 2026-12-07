# Audio comparison and live microphone evidence

Reference release: G HUB2026.8.1032159/build894860. The official PROX2 INF chain maps USB046d:0af7 MI00 to the BlueVoice2 capture APO. The exact DLL SHA256 is21ab694f61b1558e092b5669c5564451065e9f3e81994e9c594562979763fc46,11073536bytes. Driver depot hashes and resource extraction are retained in ignored research data; no vendor binary is shipped.

REA resource/section evidence: ev_26b38482ac79bcb7bb4b48a33a3dcf10a7dca8da27370458ddbbb257e081459c and ev_1a30b54dbf97aedeb9f263acc31f53dc64bd665fc77649f00b8555d662ab54ea. Embedded audio/microphone protobuf descriptors supplied53/23 top-level messages and their exact field contracts. Native bounded disassembly established416-byte parameter and444-byte configuration boundaries; those offsets are not protobuf field numbers.

A cross-compiled analysis-only harness ran the exact DLL under Wine11.23 inside fresh bubblewrap namespaces, private tmpfs prefix, no hosthome/network/audio/USB/session mounts. Only three named defaults getters were called. All six calls (two initial fills each) returned success, expected NULL errors and passing guards. Untouched padding was identified rather than treated as parameters. Raw output SHA256ce7e537a7e694604473df242c3e62ca33b675dee0d75e0083c6b07ff9bd65879. This establishes a native getter reference without a WindowsVM; it does not establish a PCM oracle, WindowsAPO routing or vendor algorithm equivalence. Config/Init/Process reconstruction continues.

The Linux application now has an independent Rust microphone path: explicit PipeWire source selection, raw48kHz mono float capture, Rust EQ/gate/compressor, private0600 FIFO and a uniquely owned virtual microphone. No default input or existing links are deliberately changed. Capture begins only on Start, and the current consumer chooses the new input. The source cannot be our own virtual output. Node targeting is explicit with fallback/reconnection disabled.

Synthetic integration test recovered96000nonzero bytes through the exported source, with more than22000processed frames, finite bounded samples, and unchanged default microphone. Stop removed the virtual source/FIFO. Another real-IPC test verified deleting the processing profile stops capture even with another profile active. SIGKILL testing verified the capture child dies with the daemon and restart removes the orphan export/FIFO. No physical microphone was captured during QA.

Cleanup is checked against exact private FIFO path plus source ownership. Failure preserves the marker for retry rather than losing module ownership. Native rendering showed actual input inventory and saved controls; Start was not pressed on a physical input during UI QA. Independent DSP defaults are original product choices, not the vendor's recovered defaults.

See tests/voice_route.rs for explicit opt-in integration checks, and docs/parity.md for remaining full-app work.
