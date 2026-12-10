# Native camera capture core

The preview branch now contains a Rust V4L2 MMAP adapter and a shared capture
engine. No physical camera was opened. The subsequent
[isolated helper checkpoint](2026-12-09-camera-helper-acceptance.md) adds process
limits and generated-child lifecycle checks. A later
[service checkpoint](2026-12-09-camera-preview-service-acceptance.md) implements
authenticated leases. Desktop preview remains unfinished.

## Ownership and cleanup

The resolver returns its already-open file instead of reopening a selected path.
It checks the selected USB identity again after probing and validates the real
character-device number. Synthetic tests retain an opened payload after path
removal and reject an identity change during probing. Those tests do not establish
physical USB/camera acceptance.

The native adapter bounds format/mode/interval enumeration, prefers 1280×720 and
negotiates the frame rate. It validates the actual returned format, row/image
bounds and supported color metadata. One pinned FD owns at most four mappings,
each bounded to 16MiB. Only dequeued mappings can be read; requeue retires that
read ownership. Polling checks cancellation in 25ms slices. Blocking driver
ioctls still require the planned isolated process/deadline protection.

Eight scripted lifecycle cases cover negotiated frames, buffer counts/lengths,
every partial initialization stage, damaged frames, invalid indices, decoder
failure, cancellation and cleanup retry. Known buffers are requeued even on a
decode failure. Cancellation arriving during decode does not confirm a frame.
Cleanup failures retain the remaining resources for retry.

The [kernel streaming reference](https://www.kernel.org/doc/html/latest/userspace-api/media/v4l/vidioc-streamon.html)
states that failed STREAMON can leave queued buffers. Cleanup therefore calls
STREAMOFF after queue attempts, then unmaps before releasing buffers, following
the [MMAP interface](https://www.kernel.org/doc/html/latest/userspace-api/media/v4l/mmap.html).
Native cleanup issues no stream/release ioctl before this instance owns buffers.
That ownership regression first failed against a regular temporary file, then
passed after the guards were added.

## ABI and verification

A C program compiled against the installed userspace kernel headers checks Rust
structure sizes/offsets and all fourteen used ioctl values. This includes the
208-byte format, 88-byte buffer and 104-byte capability layouts on x86_64.
Mode/color tests exercise adjusted dimensions, discrete/ranged preferences and
rejection of unsupported field, color, transfer and image sizes.

The original core checkpoint passed full 529/headless 405, strict Clippy and
formatting. The camera library cases
and scripted lifecycle suite also pass independently. No device controls,
default audio routes, installed service, profiles or host policy were changed.

The first full run exposed an older playback test's peer-closure assumption
while process-creating ABI checks ran. A controlled fork/exec experiment
confirmed that CLOEXEC takes effect at exec: a forked process can temporarily
retain the socket peer. The fixture now establishes kernel-observed HUP/ERR
before asserting that the unchanged playback transfer rejects output. Its
assertion remains intact; no retry or serialization hides a failure.

Evidence: target/webcam-preview-{capture,native}-*.log and
target/webcam-preview-fork-peer-proof.json. These are scripted/ABI boundaries;
physical streaming, startup/Stop bounds under a real driver and vendor behavior
equivalence remain separate acceptance work.

## Corrective node-reuse check

A subsequent synthetic test kept the selected USB unit present through its
metadata node while reassigning its video-node name to another camera during
probing. Checking only the overall selected USB identity incorrectly accepted
the reassigned node. The test reproduced that result before the correction.

Selection now checks that the individual video node still belongs to the selected
USB parent immediately after probing. Native opening also compares filesystem
device, inode and device number against the pinned file, rejecting replacement
of a node with the same device number. A temporary-file test covers that object
replacement without hardware. The current full 531/headless 407, strict Clippy
and formatting checks pass. Logs are retained under
target/webcam-preview-capture-{reassignment-red,file-object-red,identity-*}.log.
