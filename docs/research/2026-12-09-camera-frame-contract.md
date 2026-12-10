# Webcam preview frame contract

This checkpoint restores the preserved Rust packet codec on the preview branch
after the published 0.9.0 release. It does not open a camera or provide live
preview. The [service checkpoint](2026-12-09-camera-preview-service-acceptance.md)
adds authenticated leases; the desktop reader remains unfinished in the
[preview plan](../superpowers/plans/2026-12-08-webcam-preview.md).
The later [isolated helper checkpoint](2026-12-09-camera-helper-acceptance.md)
adds process limits, cancellation and overall pipe deadlines.
The subsequent [decoder checkpoint](2026-12-09-camera-decode-acceptance.md)
adds generated-image conversion without opening a device.

The contract uses a 44-byte header with internal protocol version 1, a session
UUID and typed Hello, Frame, Stop, Stopped and Error packets. RGB8 frames must
have positive increasing sequence numbers, exact payload lengths and dimensions
within 1920×1080. Errors are nonempty UTF-8 bounded to 4096 bytes. Unexpected
directions, sessions, fields and lengths are rejected before payload allocation
or reading. A sequence is acknowledged only after a complete valid frame.
Writers validate packets before emitting their headers.

The existing five tests first failed because camera::frame was missing. Restoring
the implementation and module declaration makes them pass. They exercise RGB
round trips, control direction/UTF-8, malformed headers with a reader that refuses
payload access, duplicate sequence/truncation, and rejected writes that leave
the output empty. Logs: target/webcam-preview-codec-red.log and
target/webcam-preview-codec-green.log.

Socket/pipe owners must supply cancellation and an overall I/O deadline; generic
`Read`/`Write` parsing alone does not provide either. Capture-helper and
service/GUI lifecycle acceptance is still required. No physical video, image
controls, host service or personal profiles were touched. The preview target is
0.10.0/IPC10; the later [service checkpoint](2026-12-09-camera-preview-service-acceptance.md)
implements that version change. Profile schema5 stays unchanged.

At this packet checkpoint, 508 full and 384 headless tests, strict all-targets/
all-features Clippy and formatting all passed. These checks do not establish live capture.
