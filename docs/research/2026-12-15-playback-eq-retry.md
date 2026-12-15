# Retry playback EQ after the old route closes

The service previously put a runtime EQ failure in the same terminal state
as incomplete cleanup. A replaced output could leave the Headphones page
asking for another Stop even after its virtual output disappeared. The
private reproduction replaces a generated output before asking the service
to start on the new PipeWire object.

After a runtime failure, the service keeps the cause visible during and
after cleanup. Once the route closes, Headphones can start EQ again using
the saved curve. Start still resolves and verifies the selected output.
The original session stays bound to the original object, even if a different
output appears under the same name. When cleanup fails, the page keeps the
Stop action available to retry it.

Private PipeWire tests replaced the original output on the direct and
virtual routes. The old direct lease and virtual export disappeared.
An explicit Start accepted the new object with a different serial.
A delayed PulseAudio inventory check exercised the intermediate stopping
state and retained the timeout after cleanup finished. A blocked audio
server kept its recovery record. A failed startup needed another Stop
after its injected cleanup fault cleared. The service test also replaced the
output during an active session and accepted Start without a preceding
Stop. The same microphone kept processing through both service tests.

A private test paused WirePlumber and terminated the direct stereo helper
with its graph attached. It repeated the sequence with a replacement helper
whose graph was attached before the service saw its readiness reply. Start
and service replacement stayed blocked while either graph could still be
present. The fixture tried Shutdown during recovery and again after the
service reported pending cleanup. Both refusals preserved the independent
microphone. After WirePlumber resumed, Stop verified detachment and Start
worked on the original output. The live service retains the attempted graph
identity until it can verify cleanup. Physical headset reconnection remains
unverified.

The X11 and Weston desktop fixtures simulated a timeout, verified the
error and used the enabled Start control after retirement. The full X11
sequence also passed at 940 × 640, where the direct output guidance is now
above the graph. The screenshots use a synthetic headset.
[Headphones design and screenshot](../desktop-design.md#headphones-09-candidate).

The routing guidance moved the surround-format menu while EQ was running.
The saved-format and direct-surround fixtures now open the menu from its
label and check the same saved format, restart and update requests. Both
fixtures passed on private X11 and Weston sessions.

A separate private fixture waited for a synthetic output to suspend and
paused its WirePlumber process. The previous verifier reported `Detached`
when the suspended adapter returned no matching controls. The revised helper
requires a running adapter with the same running-state generation through
the entire readback. A short silent stream wakes the original output if
needed. The test checks that the verifier rejects the suspended read, then
that Stop, Start and an independent recorder work after WirePlumber resumes.
