# Explicit webcam preview in Logilux

User confirmation: “shouldnt we have video preview of webcams?” This fills the
already-listed webcam gap within the existing full Linux G HUB goal. Implement it
after the read-status base; routine execution/design and merge/release authority
remain delegated. This is native Rust, existing egui design, no unrelated features.

## Product behavior

The selected camera's Image page offers Start preview and Stop preview. Starting
shows live video with its original aspect ratio alongside camera controls. Preview
works before a profile exists, before Read controls, and when controls return an
empty list. Existing control reads remain independent. Camera capture begins only
for an explicit Start and an active authenticated preview consumer. Stop, leaving
the camera page, selecting another device, disconnect and closing the window end
that session; returning to the page does not automatically reopen the camera.

Show Off, Starting, Live, Stopping and a recoverable error with retry. Show Live
only after a valid frame. Clear the last image when capture ends. Camera busy,
permissions, unsupported formats, unplug and stalled capture are explicit errors;
saved settings/dirty drafts and microphone processing remain intact. Settings
apply remains deliberate through the existing controls. Recording, snapshots,
background capture, HDR and stabilization are not part of this request.

At1280x800 use a stable preview pane beside a scrollable controls pane. At940x640
use a compact preview above scrollable controls; Start/Stop, Read controls and the
save footer remain reachable. Controls can be adjusted while viewing preview.
Use existing charcoal/lime tokens, typography and native camera illustration for
the Off placeholder. A synthetic moving image supplies repository screenshots.

## Approaches and selected architecture

1. GUI-owned V4L2 capture is a small data path, but would move physical access into
   the desktop and require another native-fixture injection boundary.
2. Frames in ordinary JSON IPC fit the existing client, but serialize large pixel
   buffers through the control queue and can delay saves or microphone operations.
3. Service-owned native capture with a dedicated binary frame lease preserves the
   device boundary and gives preview an independent bounded data/cancel path.

Use3. A Rust helper mode in the same binary owns V4L2 streaming. Process isolation
allows startup/Stop deadlines even when driver ioctls stall. The service owns and
reaps the helper; parent-death cleanup follows the microphone capture pattern.
A fresh UUID session is correlated across Start, its response and all GUI frames.
Only the matching still-visible page may connect after the Start response. A late
response after navigation expires without starting capture.

The control RPC resolves the current device ID through fresh device discovery,
without opening a video stream. After subscription, the helper re-resolves the
selected identity and uses identity-checked V4L2 discovery. Its resolver returns an
opened, validated capture FD instead of finding a path then reopening it. All streaming ioctls use that pinned FD. USB identity and
capture capability must match; ambiguous interfaces fail clearly. No VID/PID-only
fallback. Existing camera.find_node already checks USB ID plus serial/bus identity.

The control RPC establishes a short-lived authenticated local session, then the GUI
uses a binary Unix stream. Prefer a random Linux abstract socket name to avoid
filesystem path limits; check same-UID peer credentials and the session handshake.
No capture helper opens before a valid subscriber arrives. Unclaimed sessions
expire after3seconds. Allow at most4 service sessions, at most1 per camera, and
reject duplicate sessions; stopping one session
cannot cancel another window's session. Session shutdown/consumer loss cancels its
helper independently of the ordinary service request queue.

The GUI owns a cancellable Start RPC as well as a dedicated frame reader. Its
overall Start deadline is5seconds including the RPC. A timed-out late response
never connects. Ordinary client timeouts remain unchanged. The frame reader
validates lengths/dimensions/session generation
and updates one latest-frame slot, then requests repaint. Render an egui texture;
never accumulate a frame queue. Frame transport is tight RGB8 with a versioned
bounded header, sequence number and a bounded error/Stopped message. The service
validates complete helper frames before forwarding. Socket writes have a short
timeout, so a slow/nonreading consumer releases its capture session. The duplex stream carries a Stop control message; frame writes have a200ms
timeout so the monitor returns to control handling promptly. Stop acknowledgement follows capture
cleanup/reaping; timeout shows pending/error rather than claiming success.

## Capture, limits and cleanup

Use native V4L2 MMAP streaming with MJPEG and YUYV support. Enumerate driver formats
and modes, prefer a suitable1280x720/30 preview mode, and respect the negotiated
format. Fall back to supported modes; unsupported formats fail with a useful error.
Decode MJPEG using statically linked vendored libjpeg-turbo through pinned
turbojpeg-sys1.2.0; stop on warnings and validate dimensions/allocation limits
before allocating pixels. The initial image0.25.10 choice was superseded after
generated scan-truncation tests demonstrated recovery of malformed frames even
with the underlying decoder's strict mode. Keep the Rust helper boundary and
its process caps; build the native codec with CMake/NASM and retain its notices.
YUYV conversion respects stride, quantization and
advertised colour encoding; cover common601/709 limited/full-range cases. Reject
unsupported colour layouts rather than rendering misleading colours.

Bound input to4096pixels per axis,8,847,360pixels total and16MiB and checked decoded allocations to64MiB; cap the helper address space at512MiB; output preview at most
1920x1080 RGB8. Validate arithmetic, even YUYV width, mapped buffer indices/lengths,
bytesused, driver-adjusted dimensions and short/corrupt frames. Do not retain
frames on disk. Saved preferences and image-control values do not change during stream
negotiation; capture format is temporary session configuration.

Starting must produce a valid frame within5seconds. Data/capture stalls have a
bounded timeout; Stop wakes poll/read operations, requests graceful cleanup then
kills/reaps an unresponsive helper. Expected software cleanup is bounded to1second;
if kernel cleanup cannot finish, retain ownership and report pending/error instead
of detaching a live helper or starting a competing capture. STREAMOFF/unmap/buffer
release and FD closure happen on all ordinary and failed-start paths. Daemon crash
kills the helper. No implicit default-camera fallback after identity changes.

IPC becomes 10; profile schema stays5. No migration for pre1.0 builds. Update old-
service guidance, dependencies/licenses and release packaging; publish 0.10.0 after
review and verified assets. The separate general device-I/O/microphone Stop-latency
and Apply revision audits remain open and must not be declared completed here.

## Verification

- V4L2 ABI checks against Linux headers and scripted ioctl tests: capabilities,
  negotiation adjustments, buffer bounds, cancellation, partial init and cleanup.
- Pure decode/colour/stride/overflow/JPEG limits tests with generated/public fixtures.
- Real private binary socket/helper lifecycle tests with synthetic producers:
  handshake/UID/session rejection, no-consumer expiry with zero camera opens,
  late reply/navigation, slow reader, stop during startup/live/stall, child death,
  daemon crash, resource reaping and wrong-camera requests. No shipping QA flags.
- Native synthetic IPC/frame fixtures show changing pixels, explicit Start/Stop,
  controls alongside video, empty/unread controls, dirty drafts, disconnect,
  failed start/retry and actual minimum-size button input on X11/private Wayland.
  This also closes the deferred940x640 read-retry test gap from0.8.2.
- Existing save, character, microphone and package checks remain green. Docs,
  current synthetic images, release notes, all9 assets and downloaded AppImage
  acceptance accompany delivery.
- Actual webcam capture acceptance is separate: obtain consent only after a
  concrete runnable preview exists. Metadata enumeration is not live capture.

## Evidence already gathered

Read-only enumeration of /dev/video0 reports YUYV and MJPG modes including640x480,
1280x720 and1920x1080. No streaming/capture command was issued. Raw metadata is
ignored at target/webcam-preview-formats.txt. Current lock has image0.25.10;
activating jpeg needs dependency/license review. Builder can settle ordinary
module names, header encoding details, mode ranking and exact UI spacings within
these bounds; do not ask the user to pick implementation details.

Primary references:
- https://www.kernel.org/doc/html/latest/userspace-api/media/v4l/mmap.html
- https://www.kernel.org/doc/html/latest/userspace-api/media/v4l/vidioc-streamon.html
- https://docs.rs/image/0.25.10/image/codecs/jpeg/struct.JpegDecoder.html

Fresh builder check completed with “nothing important left”. Architecture and
limits are builder decisions under the user's standing execution delegation.
