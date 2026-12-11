# Logilux processing on existing PipeWire devices

The developer LADSPA module uses the same Rust `VoiceStream` and
`Equalizer` as the current service. The microphone descriptor processes
mono float PCM at 48 kHz. A versioned port layout carries the saved voice
configuration, including all Blue VO!CE and character parameters. The EQ
descriptor handles one channel per instance, so the PipeWire graph can
apply the same curve to each playback channel.
[PipeWire filter-chain interface](https://docs.pipewire.org/page_module_filter_chain.html)
· [LADSPA ABI](https://github.com/swh/ladspa/blob/master/ladspa.h)

Voice and EQ tests compared the module output against the existing
processors, including split buffers, aliased ports, a Blue VO!CE preset
and pitch processing. Separate tests verified the control layout against
all bundled presets and tested invalid inputs.

On a private PipeWire 1.6.12 and WirePlumber 0.5.19 session, the optimized module
applied a 6 dB Blue VO!CE limiter boost to a generated microphone signal
and a 6 dB band at 1 kHz to an existing playback stream. RMS amplitude
increased by 1.99× on playback and 1.99× on capture. Removing the graphs restored the
baseline. The original source, playback route, endpoint IDs, device list
and defaults remained intact. The proof used zero physical devices.

Current releases still offer **Logilux Microphone** and **Logilux Headphones**.
The desktop service still needs a lifecycle for selecting, attaching and
removing its own in-place graph on the observed device. Packaging also
needs to install the module into the PipeWire server's LADSPA search path.
The private harness supplied its own search path. The current proof covers
microphone processing and playback EQ. Binaural surround, desktop version
matrix testing and physical PRO X 2 acceptance are open.
