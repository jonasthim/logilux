# HID++ LIGHTSYNC saturation and Wave direction

The decoded G HUB device definitions advertise saturation-capable Cycle and
Wave effects for 26 and 25 model definitions respectively. For example,
the G915 X LIGHTSPEED TKL definition in `devices_0034.json` lists saturated Cycle on the
primary and branding zones and saturated Wave on the combined zone. Its
SHA-256 is `a0dd55a9b48a260164255c4f38457f3a579ed8bb5db15da8b70aad5140a01ea1`.
The definition describes capabilities and cannot certify a device's runtime
feature layout or visual effect.

The independently published HID++ layouts distinguish legacy Cycle `0x03`,
saturated Cycle `0x15`, and saturated Wave `0x16`. The saturated variants have
one-byte saturation and intensity and a two-byte period; Wave has a subsequent
direction byte. Logilux calculates saturation as a rounded mapping of the
saved 0–100 percent to 0–255. It sends a direction of 0 for device cycle,
1 for horizontal, 2 for vertical, 6 for reverse horizontal, and 7 for reverse
vertical. These are the four explicit directions already represented by the
profile model. Additional geometry-specific directions remain open.
[Effect layouts](https://github.com/pwr-Solaar/Solaar/blob/e7304c4c451cc9bb4f206a914844525e67856a28/lib/logitech_receiver/hidpp20.py#L1249-L1258) ·
[Direction definitions](https://github.com/pwr-Solaar/Solaar/blob/e7304c4c451cc9bb4f206a914844525e67856a28/lib/logitech_receiver/hidpp20.py#L1188-L1202).

Full saturation keeps the existing priority for legacy Cycle. Reduced
saturation requires `0x15` before any zone setter can be issued, even when
an earlier descriptor offers `0x03`. The legacy Wave ID `0x04` remains
unavailable because the reference notes that its layout is an assumption.
Existing binding, location, guarded RAM writes and readable effect
verification continue to apply. Profiles without optional saturation or
direction retain the previous wire defaults. The profile format already
stores both controls and requires no schema change.

## Verification

All 61 HID++ wire tests passed, including mixed variants at full saturation,
selection of `0x15` at reduced saturation when `0x03` also exists, rejection
of an unsupported second zone before writing, exact Wave readback for the
five supported direction choices, and the 8071 RAM destination. Physical
visual acceptance remains open.

Native X11 and Weston Wayland fixtures each saved a 60% Cycle saturation,
then changed to Wave with reverse horizontal direction, retained the exact
parameters and checked access at 940 × 640. Two additional mixed-Cycle
fixtures verified that an unsupported saved saturation stays visible and
can be restored to 100%. The existing unavailable-effect and zone-override
workflows also passed on both desktops. The eight sessions completed 250
commands and 103 service requests with no errors, physical writes or retained
fixture state. The screenshots in the design documentation are synthetic.
