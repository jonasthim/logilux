# Onboard editor review regressions

The selection and write offers are tied to the resolved HID++ endpoint and
its USB connection. Reading another device now preserves an existing offer
when that endpoint still matches. A service test exercises a wired device
with a resolved identity and a receiver child, then replaces the child and
rereads the current device to verify invalidation.

The stored sensitivity editor preserves disabled stage values within the
draft. Numeric input and drag operations select the supported 50-DPI grid,
with the actual DPI and step exposed to assistive technology. An AccessKit
tree test checks the four polling and stage selector label associations,
the stage-specific lift-off names, the X/Y DPI names, values and step, and
the programmatically named bunny-hopping timeout slider.

A sensitivity-only flash replay changes just the selected rate, X DPI and
checksum in the full 255-byte sector, then restores the original exactly.
Both button tables remain byte-identical. With missing button metadata,
the editor exposes recognized settings and clipboard export while withholding
in-app flash confirmation. The synthetic transport rejects an attempted
write with missing metadata before any flash report. A wireless format-7
PRO X Superlight 2 backup can still display and export a renamed profile;
the exact wired write allowlist remains enforced.

The final export and combined sensitivity/G-SHIFT desktop workflows passed on
X11 and Wayland with 110 commands and 51 service requests in total. Both
export workflows compared the full clipboard backup, and the combined
workflows observed a single confirmed write request. All four removed their
fixture state without physical writes or fixture errors.

Physical onboard writes remain unverified. These checks cover emulated
transport, private desktop fixtures and the application accessibility tree.
