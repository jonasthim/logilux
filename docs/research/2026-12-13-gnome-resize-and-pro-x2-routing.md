# GNOME Wayland resizing and PRO X 2 audio eligibility

## GNOME Wayland resizing

The 0.31.0 candidate AppImage executable passed pointer-driven resize checks
in private GNOME Shell 46.0 and 50.1 Wayland sessions. Each shell used a
1600 × 1000 logical virtual output. At 125%, the output had 2000 × 1250
physical pixels and the client received a fractional scale of 1.25. Mutter
first configured a smaller provisional size. Logilux opened at 1280 × 800
after receiving its logical output dimensions.

| Check | 100% | 125% |
|---|---:|---:|
| Startup after receiving logical dimensions | 1280 × 800 | 1280 × 800 |
| East edge | 1340 × 800 | 1220 × 800 |
| Southeast corner | 1375 × 825 | 1185 × 775 |
| Northwest corner | 1400 × 845 | 1210 × 795 |
| Drag to the minimum | 940 × 640 | 940 × 640 |
| Drag while maximized | 1600 × 968 | 1600 × 968 |
| Restore | 940 × 640 | 940 × 640 |
| Close | Clean exit | Clean exit |

At 125%, the test dragged the first two grips inward to keep the pointer
within the virtual output. A test-only GNOME extension read the app's
committed frame dimensions. Mutter's private RemoteDesktop session drove
pointer events. Each of the four ordinary drags sent a native resize request.
The maximized drag sent none. The fixture used a private bus
and sent only synthetic empty device snapshots to the app. Physical input
and mixed-scale monitor transitions remain open.

A separate check exposed both a virtual pointer and a keyboard to the
private seat. Dragging the empty title bar moved the window 120 logical
points at 125% on both GNOME versions. The trace contained the native
Wayland move request and the window kept its original dimensions.

The 0.56.0 candidate repeated the resize and title-bar checks on private
GNOME Shell 46.0 and 50.1 at 100% and 125%. The 46.0 run used the
checksum-verified GitHub CI executables for the release pull request.
The first 46.0 run at 125% reached the expected startup size, then the
fixture timed out before it received pointer focus. Both a repeat with
the original motion and a repeat that moved the pointer into the
window from outside passed. Every completed run reached the sizes
in the table, exited cleanly and sent only three snapshot requests.
[0.56.0 native CI build](https://github.com/jonasthim/logilux/actions/runs/49648284108).

## Physical PRO X 2 eligibility

The same candidate's packaged helper checked the physical PRO X 2 LIGHTSPEED
through the running PipeWire session. The regular headset input and output
were the system defaults before and after the probes.

| Endpoint | Reported format | Read-only policy probe |
|---|---|---|
| Microphone | 48 kHz mono AUX0 | Direct processing eligible |
| Headphones | 48 kHz stereo AUX0/AUX1 | Direct EQ eligible |

PipeWire reported the same object identity on both sides of each probe.
The probe read device and policy metadata. Physical speech, listening and
Dilla's in-app microphone test remain open.

Candidate source `0fceb725df6b4fc7b51279829b2c05984de7a797`.
[Release draft](https://github.com/jonasthim/logilux/pull/119).
