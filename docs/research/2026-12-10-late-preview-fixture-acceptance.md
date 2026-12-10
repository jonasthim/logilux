# Late preview cancellation fixture

PR Rust run [48456036219](https://github.com/jonasthim/logilux/actions/runs/48456036219)
failed the X11 late-cancel flow on635cb68: it recorded two StartCameraPreview
requests with different session UUIDs while requiring exactly one. Its retained
screenshot shows Starting and Stop preview. The exact frame receiving the later
click was not captured. The corresponding push Rust run48456026418 passed;
that does not invalidate the failed observation.

The flow performed whole-window OCR between starting a held request and clicking
Stop. The actual preview client has a five-second startup deadline. Its RPC path
does not retry the request, and the UI sends a new session only through an
explicit Start/Retry action. A coordinate recognized in an earlier frame can
therefore target a different button after the deadline changes the UI. The CI
trace did not measure the individual OCR durations, so it does not prove which
render transition coincided with the click.

The revised flow captures Starting/Stop pixels without OCR, immediately reuses
the previously observed header button location, then confirms Start preview is
visible before navigation. This proves explicit Stop reached Off rather than
letting later navigation mask a missed cancellation. It verifies the captured
Starting/Stop image after releasing the delayed response, outside the startup
deadline. It retains exactly one Start request, zero opened captures and actual
lease expiry/cleanup; no application timeout or lifecycle behavior is changed.

The late flow now contains14 commands. Navigation-only and close-only late
flows still exercise cancellation without pressing Stop. Both native backends
must consume every command and remove private state. These fixtures use generated
devices/frames and fake IPC, with no physical camera or host audio access.
Final CI and published-artifact acceptance remain separate gates.


The corrected development binary passes all six late/late-navigation/late-close
flows on private X11 and Weston/Pixman Wayland:74 consumed commands, exactly one
Start request per flow, zero opened captures, expired leases, no unexpected
errors and removed private state. Results are retained under
`target/apply-late-correction`; this is source verification, not publication.
