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
after its injected cleanup fault cleared. The microphone continued
processing throughout that separate test.

The native desktop fixture simulates a timeout, releases the old route and
verifies the error and enabled Start control. The screenshot uses a
synthetic headset. No physical headset routing was changed.
[Headphones design and screenshot](../desktop-design.md#headphones-09-candidate).
