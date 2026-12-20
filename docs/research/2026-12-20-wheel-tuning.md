# Linux wheel tuning controls

The new-lg4ff driver documents global gain as a 16-bit integer from zero to
65,535. It operates independently of a game's force-feedback gain. The
Logitech direct-drive/TRUEFORCE driver documents `wheel_strength`,
`wheel_damping`, `wheel_trueforce` and `wheel_sensitivity` as percentages.
Its raw `gain` alias can refer to the same strength. The independent Rust
adapter uses the percentage strength attribute when present and otherwise
checks the raw gain interface. The G923 Xbox experimental force engine
can use its documented strength control, while damping and TRUEFORCE controls are confined to the direct-drive bases.
Sensitivity is offered only on the native RS50 USB ID `046d:c276`. The pinned
driver documents unsupported response-curve writes on the compatibility IDs
`046d:c268` and `046d:c272`, even though a cached sysfs value may be present. The percentage controls require
an observed desktop mode because onboard setting writes can persist immediately.
[New-lg4ff gain](https://github.com/berarma/new-lg4ff/blob/2092db19f7b40854e0427a1b2e39eda9f8d0c3cd/README.md#gain) ·
[TrueForce sysfs API](https://github.com/mescon/logitech-trueforce-linux-driver/blob/3a1fceb63722a904cd95e203891f14fc07decb54/docs/SYSFS_API.md#wheel_strength).

The implementation only considers the existing allowlisted wheel model and
bound driver. Each observed file records its connection and baseline. The
write worker opens exactly the observed attribute, rechecks the full reading
and connection before writing the bounded raw value, then confirms readback.
Ambiguous multi-interface readings become read-only when equal and disappear
when conflicting. The driver's existing access policy controls who can apply values.

Generated sysfs tests cover native 16-bit gain, percentage strength and its
raw alias, damping, TRUEFORCE, native RS50 sensitivity, unsupported driver attributes,
invalid values, stale baseline, replaced inode, onboard mode and ambiguous
interfaces. The real private daemon service also verifies the gain adjustment
and later snapshot. Physical wheel acceptance, motor behavior, firmware
storage and additional force-feedback controls remain open.

The referenced direct-drive driver returns cached driver settings from its show functions. The sensitivity field is explicitly a write-through cache because the hardware does not report that slider value. The Logilux receipt therefore confirms the driver state. Physical steering-response and motor-torque measurements remain open. [Pinned driver implementation](https://github.com/mescon/logitech-trueforce-linux-driver/blob/3a1fceb63722a904cd95e203891f14fc07decb54/mainline/hid-logitech-hidpp.c).

## Native editor verification

X11 and Weston Wayland each completed 42 commands with four verified tuning
requests, no profile saves or physical writes, and removal of the temporary
state. The fixture held an automatic background read while applying force
feedback strength, then confirmed that the independent damping draft remained
available. It applied damping, TRUEFORCE and sensitivity and checked the
read-only sensitivity state before enabling the synthetic permission. The
existing range, pedal and centering fixtures also passed on both backends.
The focused wheel tests passed 14 cases through the driver and service.

![Synthetic wheel tuning](../images/wheel-tuning/wheel-tuning.png)

The hosted X11 fixture recognized the correct damping confirmation as `RS5O`
when reading the model name. The screenshot assertion now allows that explicit
OCR alternative for the model glyph, while checking the full confirmation and
exact device ID for every adjustment request.
