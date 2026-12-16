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
