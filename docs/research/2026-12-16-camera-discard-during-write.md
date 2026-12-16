# Keep camera Discard available during a live write

A hosted X11 camera test stopped after clicking Discard with three generated
image-processing settings still changed. Its trace recorded the three writes
and no restoration request. [Hosted failure](https://github.com/jonasthim/logilux/actions/runs/49827638028/job/153532624541).

A separate test applied a brightness edit, held the following contrast write
and clicked Discard once. Both the hosted 0.64.0 CI executable and the
checksum-verified 0.65.0 preview AppImage left the editor open without
starting restoration. The camera dock disabled Discard while the write was
pending, even though its action already supported waiting for a write.

The camera dock and disconnected-device editor now use the same readiness
check as the Discard action. With the candidate, the dialog appeared before
the contrast write finished. The app restored contrast and brightness after
the response. The X11 and Weston Wayland tests each verified four camera
writes, zero saves or device Apply requests, and a clean Stop preview.
Both used generated frames and private device fixtures.

The combined Wayland test paused redraws while Discard waited for a held
contrast write. The preview stopped and released its capture lease. After
the write finished, Discard restored both settings in reverse order. The
fixture recorded four writes, one preview cleanup and no active preview.

![Discard waits for readback before restoring generated camera settings](../images/camera-discard-during-write.png)

Run the focused fixture with the matching desktop executable.

```sh
python3 tests/camera_live_acceptance.py --backend x11 --cases discard-inflight
python3 tests/camera_live_acceptance.py --backend wayland --cases discard-inflight
```
