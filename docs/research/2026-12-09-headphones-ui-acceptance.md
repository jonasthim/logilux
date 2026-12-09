# Headphones controls acceptance

Source candidate:0.9.0 / IPC9, existing profile schema5. This connects the
[playback worker](2026-12-08-headphone-eq-acceptance.md) and
[saved-revision service](2026-12-09-playback-service-acceptance.md) to Headphones.
It does not establish physical output acceptance, repair the reported PRO X2
onboard mismatch or claim complete vendor EQ/spatial equivalence.

## Behavior

Headphones opens Playback EQ beside Onboard EQ; the old Software equalizer
destination aliases Playback EQ. Inline and global presets share the original
Flat, Bass lift and Voice clarity curves. Playback presets target headsets and
speakers, excluding microphone-only owners; forced legacy navigation on a
microphone returns to its microphone controls. Speakers have no headset inspector.

The graph retains fixed frequencies,±12dB limits,0.1dB vertical dragging,
keyboard adjustments and numeric entry. At1280px all ten numeric fields share a
row; at940px two rows remain accessible by scrolling the body. The sticky footer
keeps Save and Start/Update available. A chosen output is required; no output is
selected automatically and Logilux playback exports are excluded.

Start/Update freeze the saved profile/device/revision and gains. Draft edits and
Save alone do not change running audio. Another running owner requires Stop.
Unconfirmed replies preserve the prior status and draft, report an error and
request a read-only refresh. Failed operations need explicit retry. A successful
retry replaces the old failure notice. Stop bypasses draft/general pending guards;
duplicate Stop is suppressed, and a late Start reply cannot retire a pending
Stop. Cleanup failure remains retryable.

The header keeps Stop EQ across navigation and pending startup, alongside the
microphone Stop control. At minimum width the profile picker narrows; pending
feedback moved beside the logo to avoid crowding those controls. Hardware read
badges retain their read meaning. Last hardware attempt retains Apply feedback
for that profile/device, explicitly as history rather than current-revision proof.
The old write-only live_headset/live_camera duplicates were removed; canonical
readings retain observations. EQ edits never trigger hardware Apply.

## Verification

Eight new App/layout tests pass after RED. They cover saved revision and exact
acknowledgement ownership, malformed/stale Update replies, explicit retry, Stop
during Start, cleanup retry, dirty drafts, feedback/missing targets, microphone
guards, shared presets, closed queues, historical Apply details and constrained
profile-picker geometry. Initial tests reproduced stale error feedback after a
successful retry and forced legacy microphone routing; both were corrected.
The older hardware-footer test now explicitly selects Onboard mode, preserving
its original hardware-pending invariant while Playback has its always-available
processing footer.

The85-command [lifecycle scenario](../../tests/playback_graph_ui.jsonl) passes on
private X11 and Weston Wayland. It verifies all three preset values, native
500Hz/31.25Hz drags, paced16kHz numeric typing, seven saves through revision8,
saved/running separation, explicit output choice and disabled Start before a
choice. Four Start attempts, seven Update attempts and four Stop attempts include
one injected failure of each operation, recovery, Stop during a held Start and
global Stop from Gear while microphone processing stays active. Exact request
revisions are Start[2,8,8,8] and Update[3,3,4,5,6,7,8].

The separate10-command [mode scenario](../../tests/playback_modes_ui.jsonl) also
passes on both backends. It opens Onboard EQ at940px, verifies read labels and
returns to Playback without mutations. No ApplyDevice, SetHostControl or
microphone operation is sent by either scenario. The lifecycle receipts report
39/40 total requests on X11/Wayland respectively; mode receipts report five each.
All have completed=true, errors=[], physical_writes=false and state_removed=true.
These are synthetic service interactions, not actual audio routing or hardware
writes. The worker's six private-server cases and service's three native cases
provide the separate audio/lifecycle evidence.

Initial exact full-screen OCR could not read the enabled Start button and one
pending Stop label. The final scenario uses coordinates from inspected native
renderings and verifies resulting typed requests; no fuzzy matching or production
text changes were introduced to satisfy OCR. Final screenshots were visually
inspected. Logs/receipts are under target/headphones-flow-{x11,wayland}-final and
target/headphones-modes-{x11,wayland}-complete. Current full441 tests, strict Clippy and
formatting pass. Integrated fresh review, package CI, release publication and
downloaded-artifact acceptance remain the next gate.

## Virtual-device guidance

The current upstream KDE volume applet explicitly filters virtual input and
output devices and offers Show virtual devices. The setting defaults false in
its [configuration](https://github.com/KDE/plasma-pa/blob/12b04d70bb7e2c3b156356bc7b4b3174f29adb08/applet/main.xml#L41),
and the [applet action](https://github.com/KDE/plasma-pa/blob/12b04d70bb7e2c3b156356bc7b4b3174f29adb08/applet/main.qml#L779)
toggles it. Read at commit12b04d70bb7e2c3b156356bc7b4b3174f29adb08; file blobs
e8c0996c82a38c43c02ad267fad29b1f17154196(main.qml) and
54bf8518ac3be1e79c45a8214a765ad4cb613585(main.xml). README guidance now covers
both Logilux Microphone and Logilux Headphones, including application backend
enumeration. This source check does not claim physical KWin/GNOME/GPU acceptance.
