# AppImage fallback shared-writer reproduction

The actual published 0.11.0 AppImage reproduces the previously observed
`Text file busy` fallback-launch failure under a controlled writer interleaving.
No runtime fix is included in 0.12.0. Private per-session TMPDIR in desktop QA
isolates tests; it does not fix concurrent ordinary launches using the same TMPDIR.

## Source and actual binary

The downloaded 0.11.0 AppImage's runtime version and release tool metadata identify
AppImage/type2-runtime commit `fedfad51acc2860b2916a1eef32ba4a500ff31ef`.
Official runtime asset SHA256 is
`617aa77314d57c8b8e4fae9c3f0b35af7b30d5529cb69e98f64f92510ed98a46`.
The 0.12.0 release's APPIMAGE_TOOLS.json is byte-identical to 0.11.0's.

The [pinned upstream source](https://github.com/AppImage/type2-runtime/blob/fedfad51acc2860b2916a1eef32ba4a500ff31ef/src/runtime/runtime.c)
derives an extraction path from TMPDIR and the AppImage's MD5. Concurrent launches
of the same image therefore target the same files. Extraction skips an existing
regular file only when its size matches; otherwise it writes that path in place
with `fopen("w+")` before launching AppRun. That allows another launcher to reach
the executable while a peer still holds its inode open for writing.

## Controlled actual-image reproduction

Three cold-cache attempts used the unmodified published AppImage and `--help`:

1. Pre-create only the owned temporary extraction/bin directories and watch the
   app executable's open event with inotify.
2. Pause that owned runtime process with SIGSTOP. `/proc/<pid>/fd` and fdinfo
   confirm an O_RDWR descriptor to the zero-byte extraction destination.
3. Run a second actual AppImage `--appimage-extract-and-run --help` with the same
   private TMPDIR. It finishes extraction but exits **126** with `Text file busy`.
4. Resume the first runtime; it prints help and exits **0**.

All three attempts reproduce. No user state is created; no daemon, audio stream,
device configuration or physical camera is started. This demonstrates the
shared-writer cause, not its frequency under normal scheduling.

## Other probes and limits

Four rounds of four ordinary concurrent cold-cache `--help` launches all exit 0;
some report symlink warnings. These 16 successful launches do not negate the
controlled failing interleaving or establish general concurrency safety.

A separate held-helper probe never sends camera Hello, so the camera factory is
not called. While it waits, a peer help launch exits0, but its extraction/helper
remain present. Stop-before-Hello then acknowledges and exits0. The proposed
cleanup-deletion reproduction therefore fails its expected-failure assertion.
Although the upstream source has a recursive cleanup path, this probe does not
establish an actual deletion-overlap failure. All these probes retain a cache
directory until the test's owned temporary root is removed.

Raw receipts and the pinned source/build/license audit are retained under
`.analysis/appimage-concurrency-20261210`. A fix still needs rebuilt-image
concurrency, cleanup ownership, retained helpers, installer/upgrade and release
provenance checks. No published runtime or asset has been modified.
