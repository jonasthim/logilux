# Camera preview decoding

This records the decoder component of the existing preview plan. The later
[isolated helper checkpoint](2026-12-09-camera-helper-acceptance.md) adds the
process resource limit. The subsequent service checkpoint adds leases; desktop
preview remains unfinished.
This checkpoint targeted 0.10.0/10; the subsequent
[service checkpoint](2026-12-09-camera-preview-service-acceptance.md) implements
the package/IPC change together.
No camera or microphone was opened for these checks.
The subsequent [capture core checkpoint](2026-12-09-camera-capture-core-acceptance.md)
adds native bindings and scripted lifecycle verification.

## Implemented boundary

The Rust decoder accepts negotiated MJPEG or YUYV plus explicit color encoding
and range. Input is bounded to 16 MiB, dimensions to 4096 per axis and pixel count
to 8,847,360. YUYV requires even width and a bounded stride large enough for each
row; final-row padding is optional. Only the active pixels are converted.

YUYV conversion covers BT.601/709 full and limited ranges, with independent
literal color fixtures derived from the [kernel color equations](https://www.kernel.org/doc/html/latest/userspace-api/media/v4l/colorspaces-details.html).
Native capture must resolve actual V4L2 metadata before constructing this typed
format; unsupported driver layouts are not inferred by the decoder.

MJPEG activates the pinned image 0.25.10 JPEG feature. Input is bounded before
constructing its [JpegDecoder](https://docs.rs/image/0.25.10/image/codecs/jpeg/struct.JpegDecoder.html).
Header dimensions must meet the input bounds and match the negotiated format.
RGB8 and grayscale decode into tight RGB8; checked output allocation precedes
pixel decoding. Aspect-preserving bilinear resizing fits 1920×1080 without
upscaling. It retains only the source and final RGB buffers, avoiding a large
floating-point intermediate image.

The pinned decoder's source was inspected: its allocation limit is non-strict,
and the JPEG implementation forwards dimension limits rather than enforcing
max_alloc. Logilux therefore validates its own input, dimensions and output
buffers. Its checked allocation bound is 64 MiB. This does not claim that every
internal library allocation has that bound; the planned 512 MiB capture-helper
address-space limit remains necessary and is not implemented at this checkpoint.

## Executed checks

Seven generated-input cases pass after the expected missing-module failure:
four color/range goldens, black/white and padded rows, invalid layouts/identity,
RGB/grayscale JPEGs, malformed/truncated/oversized headers, aspect bounds and
downsampling quality. An additional single-row oversized-stride case reproduced
an accepted invalid format before the bound was fixed.

The alternating black/white downsampling fixture expects gray. Deliberately
replacing horizontal blending with nearest-sample output fails it; exact source
restoration passes all seven cases. Full 515/headless 391, strict Clippy and fmt
pass, as do the existing 28 optimized DSP cases. Dependency notices were
regenerated for 436 resolved crates and remain byte-identical; the existing
bundle already contains image and the zune notices. No locked crate versions
changed.

Evidence: target/webcam-preview-decode-{red,stride-red,green,restored,full,headless,strict,fmt}.log,
target/webcam-preview-decode-resample-negative.log and
target/webcam-preview-decode-optimized-dsp.log. This is generated-image
verification, not physical preview or complete vendor behavior equivalence.
