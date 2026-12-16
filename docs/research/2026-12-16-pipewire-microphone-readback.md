# Microphone control readback on older PipeWire releases

In a disposable Ubuntu 26.04 container, the 0.56.0 public Debian package
and the 0.57.0 preview package both timed out while starting direct
microphone effects on PipeWire 1.6.2 and WirePlumber 0.5.13.

The private fixture measured the 305 and 445 Hz Robot sidebands on the
original input while Start was still pending. WirePlumber had registered
the effects and set the graph on the running source. The source returned
its ordinary mixer parameters without the effect controls Logilux requires
to confirm a direct start.

PipeWire 1.6.9 includes the upstream change that replaces the fixed
enumeration buffer. Its predecessor can omit the entire parameter record
when the graph controls exceed the available space.
[PipeWire Props buffer change](https://github.com/PipeWire/pipewire/commit/6e1394b6419b4e7e37c311cc6d0471ff4b5c492e).

Replacing only the audio converter with its PipeWire 1.6.12 counterpart
inside the disposable guest restored control readback. The same guest
could then install the public 0.56.0 Debian package and upgrade to the
0.57.0 preview through the real package manager. Eight simultaneous
clients reconnected after idle replacement. During an active upgrade the
old service retained the same recorder and effects until explicit Stop.
The replacement restored processing on that recorder.

Logilux now checks the connected server's version before it attempts a
direct microphone lease. Older PipeWire builds use the existing virtual
capture path, while newer builds retain control readback on the original
source. The check applies to the microphone graph. Stereo equalizer and
surround probing use their existing checks.

With the patched helper in the installed 0.57.0 preview package, the stock
PipeWire 1.6.2 guest preserved the original source and exposed **Logilux
Microphone**. A recording from that input measured both Robot sidebands.
The session kept the input and output defaults and removed its virtual
endpoint on Stop. A separate private PipeWire 1.6.12 check retained the
original recording stream, confirmed the meter against captured audio,
recovered processing through a WirePlumber restart and returned to dry
capture on Stop.

The compiled service test reads the private PipeWire server version when the
component is absent. A supported server prompts the user to load the
component. Older servers continue to display the virtual input instructions
without recommending a component reload. One test binary passed this check
on private Ubuntu 22.04, Ubuntu 26.04 and Arch audio stacks.

## DSP activation and removal on stock PipeWire 1.6.2

The regular microphone graph can process audio on the stock Ubuntu 26.04
server before Logilux can verify the route. An isolated fixture applied Robot,
raised its output by 6 dB, then removed the effect while one recorder stayed
on the same generated input. The 305 Hz sideband measured 1350 before the gain
update and 2693 after it. Removing the effect restored the dry 375 Hz tone.
The recorder, selected input, device list and defaults stayed the same.

The 1.6.2 server returned none of the 67 configured voice controls in `Props`.
The 1.6.12 comparison returned them all. Both continued to list all 67 names
in `PropInfo` after removal, even when the recorder was dry again. Filter graph
metadata therefore gives insufficient evidence for either the applied values
or the end of processing on the older stack.
[PipeWire filter graph control metadata](https://github.com/PipeWire/pipewire/blob/1.6.2/spa/plugins/filter-graph/filter-graph.c) ·
[PipeWire adapter enumeration](https://github.com/PipeWire/pipewire/blob/1.6.2/spa/plugins/audioconvert/audioconvert.c).

The prototype DSP reports the exact floating-point values it accepted at
activation through a versioned, graph-scoped meter mapping. The prototype
clears that record when the latest plugin instance is released. An older
instance cannot clear the newer instance's report. The generated AUX0 fixture
verified all 67 values after Start and after the gain change and observed the
record cleared after graph removal on both 1.6.2 and 1.6.12. This used
explicit writes in a private graph without system devices.

The service still uses its stock 1.6.2 virtual microphone fallback. Before
using the activation report in service decisions, verify it through normal
Start, Restart and Stop, stale and lost reports, idle graph reactivation,
WirePlumber restarts and daemon handoff. The prototype uses version 2 of the
meter mapping. A packaged change also needs a verified handoff when the live
PipeWire process still has the previous DSP module loaded.

To reproduce, build the DSP workspace member and run its `verification_graphs`
example with the module path and `--with-control-order` to generate the
fixture input. Run `tests/microphone_activation_receipt.py` through
`tests/private_audio.py` with the built DSP directory in `LADSPA_PATH` and
`--observe-activation` on the fixture. Use `--no-expect-props` on the stock
1.6.2 server and `--expect-props` on 1.6.12.
