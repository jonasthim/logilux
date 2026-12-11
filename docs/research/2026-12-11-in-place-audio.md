# Apply effects while keeping the selected audio device

Windows lets vendors register endpoint audio effects. G HUB can use that
audio path for processing. Logilux currently exposes **Logilux Microphone**
and **Logilux Headphones** as explicit routes for its Rust processor. This
works with the current service, but applications have to select those routes
individually. [Microsoft audio effects architecture](https://learn.microsoft.com/windows-hardware/drivers/audio/audio-processing-object-architecture)

## What the private PipeWire tests verified

On PipeWire 1.6.12 and WirePlumber 0.5.19, a private graph created one
synthetic capture device and a synthetic playback sink. Apps connected
to those original names. Adding target-specific smart filters redirected
the existing and newly opened streams. Stopping the filters restored their
direct routes. The two filter endpoints were still listed through PulseAudio.
[WirePlumber smart filters](https://pipewire.pages.freedesktop.org/wireplumber/policies/smart_filters.html)

A second private graph tested internal filter graphs. It attached a gain
filter to the capture device and to an application playback stream routed
to the existing sink. The generated signal measured 5656.5 RMS before
processing, 1414.2 RMS with the filter active, and 5656.5 RMS after removal.
Both directions kept their node IDs and the same visible device list.
The playback measurement used the sink monitor downstream of the filtered
application stream. Both private sessions retained the original defaults
and exposed zero host hardware devices.
[WirePlumber internal filter graphs](https://pipewire.pages.freedesktop.org/wireplumber/policies/software_dsp.html#internal-filter-graphs)

## Product integration still to verify

The first tests used a PipeWire gain stage. A follow-up loaded the Logilux
Rust voice and EQ processors into the same private graph.
[In-place processor evidence](2026-12-11-in-place-audio-processor.md).
The playback proof covers an application stream paired with its intended
sink. The monitor held its baseline signal when the gain graph was applied
to the synthetic sink itself.

A production implementation must match the selected device, preserve
existing links and defaults, avoid processing the application's own streams,
and detach its own filter on stop, disconnect or failure. Test the supported
PipeWire and WirePlumber versions and physical input/output separately.
