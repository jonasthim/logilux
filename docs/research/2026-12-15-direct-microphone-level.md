# Direct microphone level

The Microphone page uses the level from the existing PipeWire effects graph
when another app records the regular input. The mono and stereo LADSPA
processors publish the peak of the outgoing samples, including samples in
bypass. The stereo peak represents the louder channel. Each graph gets its
own meter, so the readout can clear while activity is unknown or when
Logilux switches inputs or rebuilds the graph.

Each graph can connect to a local socket owned by the Logilux user during
activation. The socket transfers a fixed-size sealed memory file. The audio
callback updates the peak and frame count through shared atomics. Meter setup
is optional and audio continues when an older DSP component cannot report a
level. Only the meter’s peak and frame count leave the graph through this
connection.

## Validation

The private PipeWire graph-recovery fixture keeps the original recorder,
source, available endpoints and defaults. It compares the service meter with
the peaks in the recorder’s PCM before and after a character voice and a live
limiter boost. In the 48 kHz Robot run the recorder measured a peak of
0.291 before the boost and 0.577 after it. The meter reported the same values
at that precision. The fixture also checks the level after a graph rebuild
and checks that the readout clears when recording is idle, after graph loss
and after Stop.

A separate stereo run measured peaks of 0.244 on the left and 0.585 on the
right, with a meter reading of 0.585. The same client and controls also ran
with the 0.50.0 release candidate’s DSP library. It produced the same PCM
peaks while the level readout stayed hidden.

The X11 and Wayland fixtures exercise the displayed level and its removal
when activity becomes unknown. The source is synthetic. Physical microphone
acceptance is open.

## Desktop refresh

Before this change the native desktop requested a full inventory about once
every three seconds, including while it displayed the live microphone meter.
The development desktop requests the microphone status every 250 ms on the
visible Microphone page while effects are running. The service reads the
existing audio job and looks up its bound profile. Full discovery retains its
normal cadence. One short status request can be pending at a time, and
explicit requests use the same serial worker.

The native fixture supplies a second peak exclusively through the microphone
status request. It checks the changed readout, the polling cadence, and that
the faster requests end away from the Microphone page and after Stop. The
private PipeWire graph test reads the same status request and compares its
reported peak with the original recorder's samples. In the 48 kHz Robot run
the status and recorder both measured 0.292 before a limiter boost and 0.582
after it, with the original recorder, source and system defaults preserved.

Hosted X11 recorded zero microphone status requests after Stop and two
inventory requests in the same interval. The desktop test checks the meter's
requests directly. A separate worker test verifies that four meter reads add
no inventory requests while the periodic poll is idle, then delivers a fake
device event and verifies the immediate inventory refresh.
[Hosted diagnostic run](https://github.com/jonasthim/logilux/actions/runs/49525235827/job/152480384042).
