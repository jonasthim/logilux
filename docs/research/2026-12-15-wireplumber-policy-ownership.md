# Direct audio policy ownership

A private PipeWire 1.6.12 session ran WirePlumber 0.5.21 without the Logilux
component. A generated AUX0 recording was already active when a second
WirePlumber process loaded only the Logilux effects profile. The native audio
helper found the in-place microphone and EQ policies. The existing recorder
measured Robot's 305 Hz and 445 Hz sidebands on the original input. Stopping
the effect returned to the original 375 Hz tone. The recorder and source IDs,
listed audio devices and default input and output stayed the same throughout.
[WirePlumber profiles](https://pipewire.pages.freedesktop.org/wireplumber/daemon/configuration/components_and_profiles.html).

Starting two copies of that profile in the same private session registered
two objects for each Logilux policy marker. The 0.47.0 preview accepted the
last microphone marker and reported the policy available. The development
audio helper now reports a conflict when different objects claim the same
policy role. The same conflict check applies to microphone retirement,
playback EQ and surround. A connection that has seen a conflict fails even
if the registry later changes. A fresh probe can use the single owner after
the duplicate exits.

When a second owner appears during an active microphone lease, the helper
exits with the same conflict. The retained recorder returns to dry audio.
The fixture also checks the microphone and EQ probes while both owners are
present and verifies that the remaining owner becomes available again. This is a private-session test of
late loading. Normal installations still use the packaged component and the
existing audio-session reload procedure. Physical acceptance and an automatic
single-owner startup path remain open.
[Run the private fixture](../../CONTRIBUTING.md#test-a-change).

After the source-rate fix merged, the combined build passed the direct
microphone rate test and the live duplicate-owner fixture. The latter
kept the recorder, source and defaults, then restored dry audio when the
lease closed.
