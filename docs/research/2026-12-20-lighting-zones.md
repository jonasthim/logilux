# Independent HID++ lighting zones

The existing Lighting workspace discovered each HID++ `0x8070` or `0x8071`
zone and its available effects, but required a uniform saved effect for all
zones. As a result, a device could expose an effect on an individual zone
that the shared menu could not use. Zone location and effect indices are
already part of the discovered hardware response.
[Existing protocol and effect evidence](device-families.md#lighting-effect-availability) ·
[Pinned HID++ zone location and effect query reference](https://github.com/pwr-Solaar/Solaar/blob/e7304c4c451cc9bb4f206a914844525e67856a28/lib/logitech_receiver/hidpp20.py#L1236-L1300).

Profile schema 12 and service protocol 37 add an optional map of individual
zone settings. Each entry binds a lighting configuration to an observed zone
index and location. The existing shared configuration remains the fallback
for other zones. A saved profile without the map continues to use the shared
settings. The saved-revision hardware Apply and application profile controller
use the same zone plan, including restoration of earlier overrides. The
Lighting page lets the user choose a reported zone, customize it, return it
to shared settings, and review or remove unavailable overrides after a new
read. The Overview reports the saved override count. A stale layout never
silently transfers an override to the new location.

The adapter resolves the feature once, reads each zone's effects until it
finds the requested preferred variant, and validates all saved index/location
pairs and effect choices before any RGB setter. Both `0x8070` and `0x8071`
use the same RAM-only parameter encoding already verified in the generic
adapter. Different zones can use different effect types and parameters, and
Cycle still resolves each zone's preferred supported variant. For readable
`0x8070` devices, the adapter verifies every zone after the final setter.
The existing `0x8071` acknowledgement distinction is retained. The selected
effect preview uses original schematic artwork and does not claim per-device
LED placement correspondence.

Sixty wire adapter tests pass, including separate colour and breathing
commands with final readbacks, stale location and unsupported effect
preflight without writes, and mixed RGB RAM-only settings. The profile store
roundtrip verifies distinct zone settings, rejected invalid keys and values,
and the absence of overrides in an older profile. The automatic-profile
fixture checks that a zone-only difference is applied and restored even when
shared settings match.

The new native fixture completes 55 commands on each of X11 and Weston
Wayland. It customizes two generated zones with different supported effects,
saves and applies their exact settings, restores one to shared settings,
and verifies that a newly reported location leaves the saved override intact
until the user explicitly removes it. Three saved revisions and three matching
Apply requests reach the generated service. At 940 × 640 the zone selector
and reset action stay in view, and scrolling exposes the period control.
Both tests remove their private state and make no physical writes. The shared
lighting, Wave and both Litra desktop workflows also passed on both backends.
All ten flows completed 256 commands without errors. The full release workspace
passed 1,188 Rust tests with 71 explicitly ignored; formatting and workspace
Clippy passed.
[Zone 1 Cycle](../images/lighting-zones/zone-1-cycle.png) ·
[Zone 2 Breathing](../images/lighting-zones/zone-2-breathing.png) ·
[Compact workspace](../images/lighting-zones/zone-2-compact.png) ·
[Overview](../images/lighting-zones/zone-overview.png).

Physical RGB acceptance, physical LED placement, and additional transports
and effects remain open.
