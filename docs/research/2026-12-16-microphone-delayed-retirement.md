# Direct microphone Stop with delayed WirePlumber retirement

The Arch package preview once failed its AUX0 ALSA fixture at 48 kHz
while waiting for the retirement receipt. Six isolated repetitions passed.
Under contention, three of twelve runs reported the same timeout and still
had an active lease record in WirePlumber's journal. A fourth stalled while
recording. This establishes that delayed retirement can reach the helper's
deadline. The original host failure's cause remains open.
[Arch package preview](https://github.com/jonasthim/logilux/actions/runs/49837577246/job/153580842982).

A controlled case paused only the WirePlumber process owned by a private
Arch audio test. The 0.65.0 preview helper rejected Stop after the old wait
expired when WirePlumber was paused for 1.05 seconds. The candidate helper
confirmed retirement through the same fixture. Aux input, recorder identity,
regular device routes and audio defaults stayed the same.

The installed executable pair then ran the graph recovery fixture. A 1.85
second WirePlumber pause made the previous service report Failed. With the
candidate pair, Stop returned Stopped in 1.896 seconds. The same recorder
returned to dry capture on the original input. The fixture also verified
WirePlumber restart, graph-rate recovery and unchanged defaults. The tested
stack used PipeWire 1.6.12, WirePlumber 0.5.21 and ALSA utils 1.2.16. Both
tests used generated audio.

The helper keeps the retirement receipt and DSP release checks. It waits
up to 1.5 seconds for direct microphone retirement. The service allows
startup overhead for that helper, then retains its existing separate,
bounded recovery check for unresolved graphs.
