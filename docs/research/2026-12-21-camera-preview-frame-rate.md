# Webcam preview frame-rate selection

The existing resolution inventory accepts a requested size and returns the
frame intervals that the V4L2 driver advertises for that size. The native
implementation uses exact time-per-frame fractions, deduplicates equivalent
fractions, and includes valid representative rates for continuous or stepwise
interval descriptors. The helper does not negotiate a capture format during
inventory. The service validates the result against the request and current
camera connection. IPC advances to 63.

The desktop offers **Auto fps** after a size has been selected. An explicit
rate applies to that size and is stored with the per-camera private preview
preferences. A different resolution resets to Auto. During capture, switching
the rate uses the same owned stop-and-reopen path as changing resolution.

Exact rate selection checks the advertised interval before changing the format,
checks the accepted pixel format and size, requires a readable original rate,
and checks both the returned interval and live driver readback. A driver that
cannot verify the desired rate causes a preview error. Cleanup restores the
prior capture format and interval. The automatic path retains the established
near-30-fps preference and can use driver defaults where no interval inventory
is available.

## Verification

- Twenty-five scripted native negotiation checks passed. Added cases cover
  exact fractional intervals, equivalent advertised fractions, unsupported
  and substituted rates, and stepwise range boundaries.
- Two isolated QEMU guests with generated UVC cameras on CachyOS 7.3.10-1
  and 6.18.69-1 LTS verified an unchanged capture configuration after reading
  inventory. Each advertised 15 and 30 fps for 320×240, delivered three complete RGB frames at
  each chosen rate, and returned exactly 1/15 and 1/30 through `v4l2-ctl` while
  the preview was running. A 120 fps request was rejected and the original
  capture format and rate were restored after each session.
- The generated X11 and Wayland desktop flows selected 60 fps at 320×240, switched to 15
  fps live, then chose 640×360. The new size offered 15 and 30 fps and reset
  the rate to Auto. It accepted 30 fps and preserved that choice through
  navigation and reopening. Five capture sessions were released on Stop or
  navigation. The synthetic 60 fps screenshot verifies the chosen setting;
  it does not measure physical-camera throughput.
- Regression checks covered resolution switching, compact controls, read
  failures and independent Mirror and Grid preferences. All ten flows
  completed 326 fixture commands and 168 service requests without fixture
  errors, physical writes or retained private state.
- The full workspace passed 1,358 tests with 73 ignored integration contracts.
  Strict Clippy, the native build and the focused preference round-trip passed.

Physical acceptance and high-rate capture performance remain open.
