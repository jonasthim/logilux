# Litra white light controls

Logitech's G HUB documentation identifies power, brightness and color
temperature as configurable Litra Glow controls. The catalogue already
recognises Litra Glow (`046d:c900`), Beam and Beam LX. Their white light
feature is HID++ `0x1990` and the feature index is resolved at runtime.
The adapter uses the capability and range response fields from the protocol
analysis and Linux driver patch, including the big-endian minimum, maximum
and resolution fields for brightness and temperature. Version 1 also
reports the effective brightness maximum through function 12. The adapter
uses the tighter of the static and effective maxima, while preserving a
previously stored live level in the display even if the current limit is lower.
[Version-1 protocol analysis](https://github.com/cajus/litra-testbed/blob/b3501d5f078ec3be0979b76624ebb10249865abd/lib/features/1990_1.mjs#L107-L112).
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
remain available on a light that advertises RGB zones. RGB discovery and
preflight share one feature/zone scan, and the 0x8071 RAM setter retains its
acknowledgement-only result when no effect readback is available.

## Verification

Eleven Rust fixtures exercise the literal HID++ exchanges through the real
adapter and registry. They cover feature discovery on a direct USB light,
hidden and missing feature handling, dynamic advertised ranges, power
ordering, big-endian values, range rejection, wrong readback and lost
connection before writing. Added cases cover a reduced effective brightness
maximum, rejection above that limit, combined white and RGB settings for both
0x8070 and 0x8071, and interruption between RGB zone writes. The generated registry case proves that reading a
catalogue light stays on the direct endpoint and does not scan receiver slots.

The native desktop fixture runs on X11 and Weston Wayland. Each of the 22
commands opens Lighting, edits power, brightness to 120 lm and temperature
to 4600 K, saves once, verifies the synthetic live settings remain unchanged,
and applies the saved revision exactly once. Both backends resize to 940 ×
640 with the same controls and remove their temporary state. No physical
hardware changes are made. The combined build with the merged G FITS support
passed 650 library tests and 57 HID++ control tests. Private X11 and Wayland
checks repeated the reduced-range light workflow and the G FITS audio workflow. Two further 11-command desktop runs reproduce a
stored live level of 45 lm with an effective maximum of 30 lm. **Use available
values** explicitly selects 30 lm for the draft, with the original level
retained in the synthetic live state until Apply. The footer remains available while the draft is
edited and after Save, avoiding layout changes during adjustment.

![Litra Glow Lighting with synthetic initial values](../images/litra-light/litra-white-light.png)

![Litra Glow edited output at the minimum window size](../images/litra-light/litra-white-light-compact.png)

![Litra Glow with a reduced effective brightness limit](../images/litra-light/litra-limited-range.png)

The Litra models have no physical acceptance in this study. Raw-only or
Bluetooth transports, camera-linked power behavior, physical G-key assignments
remain open.

## Foreground profile switching

A linked application profile and the selected desktop fallback must contain
white light values for the same recognized HID++ light. Enable **Apply device
settings when active** in the linked profile and save it. After focus settles,
the service reads the current light and validates both saved settings against
the available ranges. The shared white-light setter confirms each change and
verifies the full state and connection at the end of the automatic transaction.
Leaving the application or shutting down restores the last validated fallback
only while the light still reports a state that the service may have set.
An observed external change relinquishes the override. An interrupted write
retains ownership of the exact last attempted state and any confirmed preceding
partial change, so a failed multi-setting transaction can restore its fallback
on the same unit. A delayed retry accepts only a state the interrupted operation
could own. If a manual adjustment intervenes, the controller relinquishes the
target until the active saved values change. An already matching light is
validated without acquiring new restoration ownership. A replaced connection
never receives restoration.

The Rust foreground fixture uses the real controller and HID++ setter for
twelve scenarios, including power ordering in both directions, a changed light,
a reduced effective maximum, a replacement after the first setter, and lost
acknowledgments before or after a first or later setter takes effect. The four
additional scenarios confirm already matching settings, successful owned retries,
and suppression of retries after unowned or externally changed settings. All
cases passed. The manual white and RGB light adapter cases passed in the full
657-test library run. The native application-profile and Litra Lighting flows
also passed on X11 and Weston Wayland with one saved profile per flow, and the
manual light flow sends one synthetic Apply. No physical lights were connected.
