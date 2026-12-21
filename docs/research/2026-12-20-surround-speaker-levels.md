# Independent headset surround speaker levels

The [Logitech G HUB surround controls](https://support.logi.com/hc/en-gb/articles/13086293456151-How-to-customize-surround-sound-with-Logitech-G-HUB)
document adjustable levels for the individual surround speakers. Logilux
implements that workflow in its existing independent SADIE-based binaural
renderer. The local 0–11 scale uses linear amplitudes, with mute at zero,
unity at 10 and a 10% boost at 11. Vendor adjustment coefficients and
full DTS behavior equivalence remain unverified.

Profiles store eight integers in canonical FL, FR, FC, LFE, RL, RR, SL, SR
order. The 5.1 renderer uses the first six, including streams that identify
their surround pair as side channels. The 7.1 renderer uses all eight.
Missing values default to unity so existing profiles retain their sound.
The stereo path leaves these controls inactive.

The renderer scales each input before convolution or the centered
low-pass LFE path. The export worker applies the saved mix in its
owned stream, while the direct PipeWire graph has separate level ports
on the surround LADSPA descriptor. WirePlumber verifies the visible
speaker levels and both EQ channels as one revision. A displaced stream
retains the last verified mix and the saved update can be applied when it
returns. Profile-follow updates carry the same mix. The direct surround
policy marker and LADSPA labels changed for the new port layout; an older
loaded component cannot establish a direct mixer lease. Reload the
installed audio component during a normal upgrade.

The synthetic impulse test verifies independent half-level and mute
responses for every supported input, including LFE. The LADSPA test
compares its in-place aliased stereo output against the Rust renderer
across six rates and a live mix change.

The profile fixture imports a previous schema with unity levels, verifies
saved 5.1 values including hidden side levels, and rejects a value above 11
without changing the persisted revision. The workspace passed 1,248 tests
with 71 ignored; the additional profile fixture passed separately.
Formatting and strict Clippy passed.

Six private audio sessions on PipeWire 1.6.12 and WirePlumber 0.5.21 verified
the direct and export routes with generated 5.1 and 7.1 tones. The initial
saved mute, a live mute and restore, and a 10% ratio bound for an unaffected
channel were measured in both routes. Existing side-channel 5.1, graph-clock
changes and both policy-restart scenarios passed. The direct update test also
verified that an unapplied speaker mute does not leak into a reattached
stream. All sessions reported zero hardware devices, unchanged defaults
and owned-runtime cleanup.

Six native desktop runs on X11 and Weston Wayland completed 210 commands
and 114 service requests. This includes the new speaker-level fixture and
both existing surround-mode workflows. Save alone retained the previous
running values; Update changed the saved revision. The 7.1 editor exposed
the additional side pair and restored the selected format after Stop and
Start. All runs completed without errors, physical writes or retained
fixture state.

![Synthetic 7.1 editor](../images/surround-speaker-levels/surround-speaker-levels.png)

### Stable directional capture references

The directional playback-service acceptance test now requires two
consecutive 12,000-frame windows before accepting a level reference. Both
windows must satisfy the existing directional, mute and transfer-ratio
thresholds, and the unmuted near/far and measured center magnitudes must
agree within ten percent. This guards against a startup window containing
only part of the continuous test tone. Host private-server runs verified
both the exported surround path and the original-output path with the
stricter criterion.
The same exported contract passed in a newly compiled Ubuntu 22.04 private
container, with default routes unchanged and no host audio devices.

## Calibrating steady fallback playback references

The hosted package build of the integrated wired G522 candidate (run
50727456372) failed in the Arch fallback surround fixture. With
Entertainment selected, the reference rear tone was measured at about
0.05805 and the center tone at about 0.01587. After switching to Gaming,
the measured rear and center tones were about 0.04878 and 0.02385,
outside the fixture's expected relative room ratios. The playback worker
was running. A second test inherited the poisoned fixture lock.

The fallback reference now must agree with the offline spatial renderer
fed the same saved starting settings and exact generated multichannel
input. Both consecutive live spectral windows must match that reference
within the existing ten percent tolerance and satisfy the directional
and muted-channel assertions. Subsequent room and per-speaker changes
still have to satisfy the previously measured independent gain ratios.
The exported player requests 25 ms latency and its input is long enough
to cover the bounded measurement sequence.

The revised directional fixture passed three optimized private host
runs and five isolated rootless Arch runs. The Arch session used
PipeWire 1.6.12 and WirePlumber 0.5.21, the locally built Rust test and
helper from this source, and no physical devices. All eleven fallback
playback-service tests also passed together in an isolated Arch session.
Defaults and private server liveness were preserved. These checks cover
synthetic output behavior; hosted package validation is pending.

The final fixture retains the low-latency player option only on the
fallback output. A final optimized host rerun of the exported surround
test and a separate direct 5.1/7.1 live-update regression with the
packaged DSP and current policy passed.
