# Litra white light controls

Logitech's G HUB documentation identifies power, brightness and color
temperature as configurable Litra Glow controls. The catalogue already
recognises Litra Glow (`046d:c900`), Beam and Beam LX. Their white light
feature is HID++ `0x1990` and the feature index is resolved at runtime.
The adapter uses the capability and range response fields from the protocol
analysis and Linux driver patch, including the big-endian minimum, maximum
and resolution fields for brightness and temperature.
[Logitech product specification](https://support.logi.com/hc/es/articles/4418106727447-Specification-Litra-Glow) ·
[HID++ feature analysis](https://github.com/cajus/litra-testbed#functions) ·
[Linux illumination patch](https://lkml.iu.edu/2212.1/07246.html).

The Rust discovery path reads power and both advertised ranges from an
observed catalogue light with a HID++ control interface. It keeps white light
state separate from RGB zone lighting. Hidden or missing illumination
features leave white controls unavailable. Values must be on the device's
advertised range and resolution. A saved profile keeps the previous values
until edited, and the UI offers to copy the current readings into the draft.
The profile may save power, brightness in lumens and color temperature in
kelvin, then explicitly Apply using the existing hardware workflow.

Apply resolves the feature again, validates both saved levels against the
fresh ranges before sending a setting, checks the selected connection before
and after each change, and verifies the returned power or level. It confirms
brightness and color temperature before turning an off light on. When the
requested power is off, it turns off the light before changing levels. A
failed read, rejected value or connection change stops the remaining writes.
The result reports the changes that were confirmed. Existing RGB controls
remain available on a light that advertises RGB zones.

## Verification

Six Rust fixtures exercise the literal HID++ exchanges through the real
adapter and registry. They cover feature discovery on a direct USB light,
hidden and missing feature handling, dynamic advertised ranges, power
ordering, big-endian values, range rejection, wrong readback and lost
connection before writing. The generated registry case proves that reading a
catalogue light stays on the direct endpoint and does not scan receiver slots.

The native desktop fixture runs on X11 and Weston Wayland. Each of the 22
commands opens Lighting, edits power, brightness to 120 lm and temperature
to 4600 K, saves once, verifies the synthetic live settings remain unchanged,
and applies the saved revision exactly once. Both backends resize to 940 ×
640 with the same controls and remove their temporary state. No physical
hardware changes are made. The footer remains available while the draft is
edited and after Save, avoiding layout changes during adjustment.

![Litra Glow Lighting with synthetic initial values](../images/litra-light/litra-white-light.png)

![Litra Glow edited output at the minimum window size](../images/litra-light/litra-white-light-compact.png)

The Litra models have no physical acceptance in this study. Raw-only or
Bluetooth transports, camera-linked power behavior, physical G-key assignments
and application-profile switching of white illumination remain open.
