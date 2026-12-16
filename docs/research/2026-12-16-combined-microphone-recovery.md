# Combined microphone startup and Stop verification

Two microphone fixes were built together on base commit `e6e88e7`.
One keeps the capture-link proxy alive until PipeWire acknowledges its
removal. The other rereads the matching retirement receipt if PipeWire
misses a metadata notification.
[Capture link lifetime](https://github.com/jonasthim/logilux/pull/344) ·
[Retirement receipts](https://github.com/jonasthim/logilux/pull/343).

The test combined `9ff065902e97d98d39585152abe3f1b7b6c6bff6` and
`a657cde02a2a36acbfbc62b4ed2ced750444161d`. The app and helper came from the
same optimized, headless build. The DSP and policy came from stable 0.60.0.

## Retained recording

The full forced and unforced graph suite passed on CachyOS with PipeWire
1.6.12 and on stock Ubuntu 26.04 with PipeWire 1.6.2. An existing recorder
kept its original input while the service processed Robot, restarted
WirePlumber, changed graph rates and restored dry capture on Stop. The
private audio defaults stayed unchanged. Ubuntu verified DSP activation
via the compatibility receipt. CachyOS used native PipeWire property
readback. On CachyOS, the targeted retirement regression also verified
that a stored matching receipt is accepted and absent or mismatched
receipts cannot confirm Stop.

## Recorder contention

On Ubuntu, the test repeatedly started and closed a second recorder while
retaining the first recorder on the regular microphone. Four private
sessions shared two CPUs per batch. All 24 candidate runs passed startup,
processed-signal, explicit Stop and dry-signal checks.

The public 0.60.0 Debian package ran the same fixture, with the same CPU
affinity and instrumentation. Twenty-one of 24 runs passed. In the other
three, Stop reported that WirePlumber had yet to confirm lease retirement.
The fixture used generated audio and no physical devices. Physical
microphone acceptance remains open.
[Stable 0.60.0 packages](https://github.com/jonasthim/logilux/releases/tag/v0.60.0).
