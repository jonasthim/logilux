# Playback EQ draft editor acceptance

This records the earlier draft-editor increment on feature/headphone-eq. The
subsequent [Headphones integration](2026-12-09-headphones-ui-acceptance.md) now
connects inline presets and saved-revision processing controls, and supersedes
this standalone layout and scenario. The published0.8.4 release is unchanged.

## Interaction

Handles stay at their fixed frequencies and move vertically within±12dB in0.1dB
steps. Up/Down changes a focused handle; numeric gain fields remain available.
Focusing a precise numeric gain or dragging horizontally alone does not round it.
Disabled input and secondary-button dragging leave gains unchanged. The graph
continues to show band gain guides rather than a measured frequency response.
All ten numeric controls fit at940×640, using two rows.

Four new egui input tests pass after RED, alongside the existing microphone
response test. They exercise1280/940 widths, one-band editing, both gain limits,
focus, keyboard/disabled input and a final motion batched with release.

## Native boundary and corrections

The23-command [scenario](../../tests/playback_graph_ui.jsonl) runs against an
owned fake IPC service in private X11 and Weston Wayland sessions. It drags500Hz
to+6dB at1280px, drags31.25Hz to−6dB at940px and types2.5dB into the last numeric
field in separate text events. Three explicit saves persist exactly those gains.
The fixture checks the complete saved headset settings and untouched camera
settings; only the default high-pass omission required by VoiceConfig's serializer
is normalized. No ApplyDevice, Start/Update/StopPlaybackEq or microphone mutation
is sent by these edits. Both final receipts have completed=true, errors=[],
physical_writes=false and state_removed=true, with10 total requests each.

Native testing caught three defects that simpler single-frame tests missed:

- The first dirty edit showed the Save footer and changed automatic widget IDs,
  ending the graph drag early. Handles now use a persistent ID.
- Movement and release could arrive together, losing the final movement. A
  deterministic RED input test reproduced this; the handler now applies the
  release position relative to the stored press origin. The older clamp fixture
  was corrected to release at its actual last position rather than teleporting
  back to its initial position.
- Numeric typing lost focus when that footer appeared. Diagnostic logs showed
  the ID changing after the first digit. Numeric fields now have a stable scope;
  paced native typing verifies the complete2.5 value on both backends.

An initial full-screen OCR assertion misread16000 as16008 despite a visible label.
The final scenario instead edits that last numeric field and checks its exact
saved value, which establishes that it is visible and usable without fuzzy OCR.
Temporary diagnostic prints were removed. Final logs/receipts are under
target/playback-graph-{x11,wayland}-complete; screenshots in docs/images/v0.9.0
were visually inspected. Full433 tests, strict Clippy and formatting pass.

These checks do not start real processing or touch physical devices. Worker and
service audio evidence is recorded separately in the headphone/service acceptance
notes. No complete vendor EQ or physical/acoustic equivalence is claimed.
