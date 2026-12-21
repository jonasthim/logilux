# Camera preview appearance

## Reference and scope

The retained G HUB device definitions for C930s, C930n, Brio 500, Brio 501,
Brio 505, MX Brio, MX Brio 705 and Reach declare both the mirror and grid
preview options under their deep webcam settings. The declared defaults are
false for each. The two controls concern the local preview. Logilux provides
them for its existing camera preview, regardless of hardware-control access.

The implementation mirrors the texture through horizontal texture coordinates
and overlays two equally spaced guides in each axis, clipped to the actual
image rectangle. The original decoded frames, capture negotiation, service
protocol and hardware settings are unaffected. The toggles are accessible
checkbox controls in the existing preview card. Interface preferences remember
the options independently by camera identity, across profiles and previews.
Both defaults remove the corresponding preference entry. The existing private
atomic preferences file now supports up to 64 KiB, sufficient for a larger
remembered camera inventory, and enforces the same bound on save and load. A
pre-existing preferences file without camera entries uses the false defaults.

## Verification

The generated preview uses distinct static colors for the two image halves.
Native screenshot tests check that mirroring exchanges their actual positions
and that the grid changes pixels at one-third and two-thirds of the fitted
image in both axes. Disabling either choice removes its effect; the compact
preview test fits the grid to the image inside the letterbox. The tests check
that changing Mirror and Grid leaves the preview session active, navigation
cleans it up, and reopening it preserves the chosen appearance. The fixture
also reads the private preference file and checks its permissions.

[Synthetic wide appearance](../images/camera-preview-mirror-grid.png) ·
[Synthetic compact appearance](../images/camera-preview-mirror-grid-compact.png).

Earlier successful X11 and Weston Wayland trials also reran the core preview
and compact-controls flows, completing 114 commands, with all previews
cleaned up, no errors and no physical writes. The initial appearance trial
verified the image correctly but the whole-window OCR missed the compact
Mirror label; restricting the click to the label's observed region corrected
that fixture issue.

The final two-camera appearance tests completed 45 commands and 14 service
requests on each backend. In each, a second camera initially showed the
unmodified image. Selecting its grid retained the first camera's mirrored
grid. Reopening the first camera restored its own appearance, and clearing
its two options preserved the second camera's grid preference. Both sessions
started and stopped exactly three generated captures, removed their private
state and made zero physical or hardware-profile writes.

The preferences unit test covers independent camera entries, defaults and a
50-camera remembered inventory exceeding the former file-size limit.

The full workspace passed 1,350 tests (73 ignored integration contracts),
strict Clippy and the native build. Across the final appearance pair and
the four earlier preview-regression trials, 204 commands and 115 service
requests completed successfully.
