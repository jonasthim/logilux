# Verify audio devices after restarting the session

A native WirePlumber reload on CachyOS produced a new active process and
loaded the Logilux microphone policy. The headset source and playback
device were still absent and PipeWire exposed a dummy output. A second
confirmed reload brought back the real headset. The direct microphone
probe then passed on that input. This observation covers routing
readiness. Actual speech was not recorded.

After the user confirms **Restart audio session…**, Logilux records the
current regular input and output defaults. If a direction uses the
dummy device, a monitor or a Logilux virtual endpoint, it remembers the
regular devices visible in that direction. Logilux verifies the new
service process and allows up to eight seconds for the previous devices
to appear in the PipeWire audio inventory. Device numbers can change
when the audio services restart, so the check compares their names.
[Audio inventory commands](https://manpages.ubuntu.com/manpages/noble/man1/pactl.1.html)

If it cannot confirm the devices are available, the app directs the user
to sound settings. It does not restart again automatically. When the
devices are back, the next effect start still verifies the actual route.

Nine Rust tests cover the restart transaction and device verification.
A private X11 fixture emulated a successful user-service restart while the
previous microphone stayed unavailable. The app displayed the sound settings
notice after the wait expired. In a separate Wayland fixture, the microphone
returned during the wait and the app prompted the user to retry the effect.
Each fixture observed exactly one restart request. The test data came from
the fixture and neither session accessed host audio.

## Verify the default selection after the devices return

The restart check now reads the effective default input and output after
the previous devices reappear. It tracks directions that had a regular
default before restart. The wait covers the time between device discovery
and restoration of the previous defaults. If a default remains different,
the notice sends the user to sound settings. Logilux leaves default selection
to the desktop.

The regression reproduced a changed default microphone while both original
devices were present. It now reports the changed selection. A separate
regression makes the previous output default return after the device
appears. Both checks use generated audio inventory.

Eleven Rust restart tests passed. The private X11 fixture showed the sound
settings notice when the default input stayed different. The Weston Wayland
fixture confirmed recovery when the original default returned during the
wait. Each fixture issued one restart and accessed only the test user manager
and test audio inventory.

## When virtual endpoints were the defaults

The public 0.64.0 native binary reported that audio devices were back when
only the generated HDMI output and webcam microphone returned. Its check
ended before the generated headset output and microphone were available.
Both defaults had been Logilux virtual endpoints before the restart.

The development version waits for each previously observed regular device
in a direction that had no regular default. It still checks the exact
previous selection where a regular default was available. A regression
returns the headset output and microphone separately and verifies that the
check waits until both are back. All 12 Rust restart tests passed.

The same partial return shows a sound settings notice on private X11.
When all four generated devices returned in a private Weston Wayland
fixture, the app confirmed recovery. Both used a mocked user manager
and inventory and issued exactly one restart.
