# Logilux design handoff

A redesign of the Logilux desktop app (github.com/jonasthim/logilux) for implementation in Rust with egui. 37 screens plus a spec board.

Design canvas: https://claude.ai/artifact/AfYfYJef9cHL1HkrtwfJPR

Reference renders are in `screens/`, device art in `assets/devices/`, icons in `assets/icons/`. Renders were made with a fallback monospace font, so mono labels differ slightly from JetBrains Mono.

## Rules

1. It is a window, not a page. Run eframe without native decorations and draw the 48 px title bar: brand, profile switcher in the centre, service state, search, window buttons. The window never scrolls as a whole; only lists and long panes scroll inside.
2. Three layers. Chrome (title bar, rail, side panes) on CHROME, cards on PANEL, controls on RAISED. Hairlines are 1 px LINE. Only the dock, toasts and dialogs cast a shadow.
3. Save and Apply are separate steps, always in that order, always in the floating dock. Nothing reaches hardware on Save.
4. Never show a control as working without its support badge. Use the vocabulary in the support table and no other wording.
5. Readings are snapshots. Show the time of the last read next to them and never animate or auto-refresh a value.
6. Sentences and controls are Inter. Section labels, indexes, units, IDs and every reading are JetBrains Mono.
7. States change fill, not effects: rest RAISED, hover HOVER, selected RAISED with an ACCENT icon, disabled transparent with FAINT text. Keyboard focus is a 2 px ACCENT ring, 2 px offset.
8. Device art is original line work, one drawing per device type. No vendor marks, lettering or product photos.
9. Use the names Lighting, Voice presets and Catalogue in the UI, not vendor feature names.

## Colour tokens

| Token | Hex | Use |
|---|---|---|
| `BASE` | #0A0A0B | Window ground, graph wells |
| `CHROME` | #0D0D0F | Title bar, rail, side panes, readout bar |
| `PANEL` | #111113 | Cards, callout chips |
| `RAISED` | #19191C | Controls, selected rows, icon tiles |
| `HOVER` | #222226 | Hovered control, active segment |
| `LINE` | #1E1E21 | 1 px hairlines, card strokes |
| `LINE_STRONG` | #2C2C31 | Control strokes, slider rail, dot grid |
| `TEXT` | #F4F4F5 | Primary text, slider thumb |
| `MUTED` | #A1A1AA | Secondary text |
| `FAINT` | #7C7C86 | Caps labels, units, placeholders |
| `ACCENT` | #D2F65A | Primary action, selection, live, hotspots, curves |
| `ACCENT_INK` | #11140A | Text and icons on ACCENT |
| `OK` | #5FD9A6 | Connected, verified |
| `CAUTION` | #FFB547 | Saved preferences only, meter peak |
| `DANGER` | #FF7B6E | Errors, destructive actions |
| `FLOAT` | #1C1C20 | Floating dock, toasts |
| `MODAL` | #151517 | Dialogs, search palette |

## Type

| Role | Font | Size | Tracking | Notes |
|---|---|---|---|---|
| Hero device name | Inter SemiBold | 40 | -3.5% | Overview pages only |
| Page title | Inter SemiBold | 24 | -2.5% | One per page |
| Gallery device name | Inter SemiBold | 24 | -3% | Home tiles |
| Readout value | Inter Medium | 22 | -2% | Readout bar cells |
| Section heading | Inter SemiBold | 14 | 0 | Card titles |
| Body, fields | Inter Regular | 13 | 0 | Line height 1.4 |
| Button label | Inter SemiBold | 12.5 | 0 |  |
| Hint, supporting | Inter Regular | 12 | 0 | MUTED |
| Badge | Inter SemiBold | 11 | 0 |  |
| Caps label, index | JetBrains Mono Medium | 10.5 | +8% | Uppercase, FAINT |
| Values, IDs, units | JetBrains Mono Medium | 11.5 | 0 | Tabular figures |

## Metrics

All sizes are logical pixels.

| Item | Value |
|---|---|
| Window default / minimum | 1280 × 800 / 940 × 640 |
| Title bar height | 48 |
| Rail width | 68 (item radius 10, icon 20, label 10.5) |
| Device side pane | 232, padding 14 |
| Inspector pane | 280, padding 8 × 18 |
| List pane (Profiles, Macros) | 300 |
| Catalogue facets / detail | 224 / 348 |
| Page padding | 24 × 28 (Overview 26 × 46, Home 24 × 32) |
| Card | radius 12, padding 16, 1 px LINE on PANEL |
| Button | 32 high, radius 9, padding 12; large 38 high, radius 10, padding 16 |
| Text field, dropdown | 32 high, radius 9, 1 px LINE_STRONG on RAISED |
| Number field | 28 high, radius 8, mono value right-aligned, unit in FAINT |
| Toggle | 32 × 18, knob 12; on = ACCENT with ACCENT_INK knob |
| Slider | rail 4, thumb 14 TEXT, filled part ACCENT |
| Segmented control | container padding 3, radius 10; item 26 high, radius 7; active = HOVER |
| Badge | 20 high, radius 6, padding 7 |
| List row | 30 high, radius 8; table row 44 with 1 px LINE on top |
| Icon tile | 32 × 32, radius 9, RAISED |
| Stage | 888 × 476, radius 14, dot grid 16 px pitch; art 440 × 374 at (224, 51) |
| Callout chip | 170 × 48, radius 10, PANEL with LINE_STRONG |
| Hotspot | 4.5 px ACCENT dot in a 10 px ring at 22%; 1 px leader line #6A6A74 |
| Readout bar | 84 high, radius 12, CHROME; cells split by 1 px LINE |
| Gallery tile | 392 wide; stage 368 × 316, radius 16; art 340 × 289 |
| Floating dock | radius 14, 16 from bottom, centred in content; shadow 0/14/36, 55% black |
| Dialog | radius 16, 1 px LINE_STRONG on MODAL; shadow 0/24/60, 60% black; scrim 74% #050506 |
| EQ graph, headset | 610 × 260, 9 px per dB, radius 10, CHROME |
| EQ graph, microphone | 680 × 170, 5.5 px per dB, log x 20 Hz to 20 kHz |

## Support badges

| Label | Style | Meaning |
|---|---|---|
| Hardware read verified | OK on #12261F | A physical device answered this read. |
| Implemented | TEXT on RAISED | Code path exists; hardware writes may be unverified. |
| Saved preferences only | CAUTION on #2A200F | Stored in the profile, never sent to the device. |
| Recognised | FAINT, 1 px dashed LINE_STRONG | Identified from the catalogue; no adapter. |
| In development / Not built | FAINT, dashed | Named so nobody assumes it works. |
| Connected / Edited / In use | ACCENT on #20260F | Live state of this item. |
| Action needed | DANGER on #2A1614 | A failed diagnostic. |

## Floating dock states

| State | Label | Buttons |
|---|---|---|
| Draft is dirty | N unsaved changes | Discard · 1 Save profile (primary) · 2 Apply to device (disabled) |
| Saved, not applied | Saved to Desktop · Not yet applied | 1 Save profile (disabled) · 2 Apply to device (primary) |
| Saved, device has no adapter | Saved to Desktop | Both disabled; step 2 reads Apply needs an adapter |
| Microphone, dirty | N unsaved changes | Discard · Save profile. No Apply: effects are not device writes |
| Microphone, saved while live | Saved to Desktop · The live microphone still uses the previous settings | Restart microphone (primary) |
| Nothing to do | Dock hidden | Exception: Profiles shows it disabled so Make active stays visible |

## Device page template

The side pane and its sections come from the device type, so all 150 catalogue models get a page.

| Type | Models | Sections |
|---|---|---|
| Headset, speaker, microphone | 33 | Overview · Headphones · Microphone · Device |
| Mouse | 43 | Overview · Sensitivity · Assignments · Lighting · Device |
| Keyboard | 34 | Overview · Assignments · Lighting · Device |
| Camera | 13 | Overview · Image · Device |
| Wheels, pedals, shifters, lights, other | 27 | Overview (recognised state) · Device |

## Screens

### Home

| Screen | Render | Work | Source | Notes |
|---|---|---|---|---|
| Home · Tile view | `screens/Main.png` | Restyle | `src/desktop/devices.rs (gallery)` | One tile per connected device: stage with art, type, name, status line, support badge, Configure. Dashed tile invites another device. Bottom bar: active profile, and the first failing diagnostic if any. |
| Home · List view | `screens/HomeList.png` | New | `src/desktop/devices.rs` | Same devices as rows. Remember the Tile/List choice locally. |
| Home · No devices, first run | `screens/HomeEmpty.png` | Restyle | `src/desktop/devices.rs` | Existing empty state. When no profile exists the bottom bar becomes Create Desktop profile. |
| Search (Ctrl K) | `screens/Palette.png` | New | `src/desktop/mod.rs` | Searches devices, device sections, presets and actions. Arrow keys move, Enter opens, Esc closes. Results show the path in MUTED and the target in TEXT. |
| Notices | `screens/Toasts.png` | Restyle | `src/desktop/mod.rs (self.notice)` | Notices become toasts at the top right of the content area. Errors get a red stroke and stay until dismissed; confirmations time out. |

### Headset

| Screen | Render | Work | Source | Notes |
|---|---|---|---|---|
| Headset · Overview | `screens/Device.png` | New | `src/desktop/devices.rs` | Hotspots point at Sidetone, Microphone, Auto-sleep and Equalizer; each callout opens that section. Readout bar: battery, link, profile, support, last read. |
| Headset · Headphones | `screens/Headset.png` | Restyle | `src/desktop/headphones.rs` | Five-band onboard EQ with dB axis and band guides. Sidetone, auto-sleep and the live reading sit in the inspector. Gains are limited to ±12 dB. |
| Headset · Headphones before first read | `screens/HeadsetUnread.png` | Restyle | `src/desktop/headphones.rs` | Shown until the headset has reported its EQ bands. The inspector sliders still edit the draft. |
| Headset · Software equalizer | `screens/SoftEq.png` | Restyle | `src/desktop/headphones.rs` | Ten bands, opened from row 02 of Headphones. Saved preference only; presets from the Presets page apply here. |
| Headset · Microphone · Equalizer | `screens/MicEq.png` | Restyle | `src/desktop/voice.rs, voice_effects.rs` | Transport bar: processing toggle, input, level meter, state, Start/Stop. Start is disabled while the draft is dirty. High-pass plus three parametric bands on a log axis. |
| Headset · Microphone · Signal cleanup | `screens/MicCleanup.png` | Restyle | `src/desktop/voice_effects.rs` | Six stages in signal order. More opens one detail strip below the grid. Shown live: meter lit, Stop primary, Mic live in the title bar. |
| Headset · Device | `screens/HeadsetDevice.png` | Restyle | `src/desktop/devices.rs (Overview tab)` | Identity, live settings, firmware note, per-feature support and capability definitions. |
| Device disconnected | `screens/Disconnected.png` | Restyle | `src/desktop/devices.rs` | Replaces the page when the open device goes away. The side pane keeps the device and shows Disconnected. |

### Camera

| Screen | Render | Work | Source | Notes |
|---|---|---|---|---|
| Camera · Overview | `screens/CameraOverview.png` | New | `src/desktop/devices.rs` | Hotspots for Exposure, Focus and White balance. Readout shows the number of controls read. |
| Camera · Image | `screens/Camera.png` | Restyle | `src/desktop/camera.rs` | Controls grouped in four cards; ranges come from V4L2. A control held by an automatic mode is disabled and labelled Automatic. |
| Camera · Image before first read | `screens/CameraUnread.png` | Restyle | `src/desktop/camera.rs` | Shown until controls have been read. |
| Camera · Device | `screens/CameraDevice.png` | Restyle | `src/desktop/devices.rs` | Same template as the headset Device page. |

### Mouse

| Screen | Render | Work | Source | Notes |
|---|---|---|---|---|
| Mouse · Overview | `screens/MouseOverview.png` | New | `src/desktop/devices.rs` | Hotspots for Sensitivity, Assignments and Lighting. No battery cell: nothing can be read without an adapter. |
| Mouse · Sensitivity | `screens/Mouse.png` | Restyle | `src/desktop/devices.rs` | One to five DPI stages, 50 to 44,000, on a log scale strip. Caution banner explains that nothing is sent. |
| Mouse · Assignments | `screens/MouseAssignments.png` | Extend | `src/desktop/devices.rs` | Table of bindings by Linux key code. The add row must offer every Assignment variant: Key, Chord, Macro, Text, Launch, Disabled. |
| Mouse · Lighting | `screens/MouseLighting.png` | Restyle | `src/desktop/devices.rs` | Effect, colour, brightness 0 to 100, period 100 to 10,000 ms. The preview art takes the chosen colour. |
| Mouse · Device | `screens/MouseDevice.png` | Restyle | `src/desktop/devices.rs` | Read live settings is disabled with the reason beside it. |

### Keyboard and recognised-only

| Screen | Render | Work | Source | Notes |
|---|---|---|---|---|
| Keyboard · Overview | `screens/KeyboardOverview.png` | New | `src/desktop/devices.rs` | Hotspots for Assignments and Lighting. |
| Keyboard · Assignments | `screens/KeyboardAssignments.png` | Extend | `src/desktop/devices.rs` | Same component as the mouse page. |
| Keyboard · Lighting | `screens/KeyboardLighting.png` | Restyle | `src/desktop/devices.rs` | Same component as the mouse page. |
| Keyboard · Device | `screens/KeyboardDevice.png` | Restyle | `src/desktop/devices.rs` | Same template. |
| Recognised device without an adapter | `screens/Recognised.png` | New | `src/desktop/devices.rs` | For every type with no tabs yet. No hotspots; a banner offers Open catalogue and Report this device. |

### Profiles

| Screen | Render | Work | Source | Notes |
|---|---|---|---|---|
| Profiles | `screens/Profiles.png` | Restyle | `src/desktop/mod.rs` | List pane with revision and Active badge; editor with name and optional executable; devices saved in the profile link to their pages. |
| Profiles · First profile | `screens/ProfilesEmpty.png` | Restyle | `src/desktop/mod.rs` | Name field prefilled with Desktop. |
| Profiles · Import JSON | `screens/ProfilesImport.png` | Restyle | `src/desktop/mod.rs` | Modal over the page. Existing copy kept. |
| Profiles · Export JSON | `screens/ProfilesExport.png` | Restyle | `src/desktop/mod.rs` | Read-only JSON with Copy JSON. |
| Profiles · Delete confirmation | `screens/ProfilesDelete.png` | Restyle | `src/desktop/mod.rs` | Keep profile is the default button; Delete profile is DANGER. |

### Macros, presets, catalogue, settings

| Screen | Render | Work | Source | Notes |
|---|---|---|---|---|
| Macros | `screens/Macros.png` | Restyle | `src/desktop/macros.rs` | Steps as rows with move up and remove. Record stays disabled with a Not connected badge. |
| Macros · None yet | `screens/MacrosEmpty.png` | Restyle | `src/desktop/macros.rs` |  |
| Presets | `screens/Presets.png` | Restyle | `src/desktop/settings.rs` | The three existing curves with a mini graph each and a target device selector. |
| Catalogue | `screens/Catalogue.png` | New | `new view; data/device-catalog.json` | Type facets with counts, searchable model list, detail pane with per-feature support. Replaces the Community page. |
| Settings and diagnostics | `screens/Settings.png` | Restyle | `src/desktop/settings.rs` | Audio output, background service, diagnostics as rows with a state dot, About. |

## New data the views need

- Home view preference (Tile or List), stored locally.
- A catalogue list for the UI: name, type, USB IDs, model ID, capabilities and a support level per model, from data/device-catalog.json.
- A support level per device and per feature (verified, implemented, saved only, recognised, not built) so badges are data, not strings in views.
- Timestamp of the last successful device read, for the readout bar and inspectors.
- Search index over devices, their sections, presets and actions for the palette.
- Assignments editor for every Assignment variant, replacing the single Add Space assignment button.
- Count of unsaved changes in the draft, for the dock label.
- A URL opener for Report this device, pointing at the repository's device-support issue template.

## Build order

1. Tokens and fonts: replace src/desktop/theme.rs, bundle Inter and JetBrains Mono.
2. Window shell: custom title bar, rail, toasts, floating dock.
3. Shared widgets in widgets.rs: button variants, badge, toggle, slider with value, number field, segmented control, icon tile, card, stage, callout chip, readout bar.
4. Device art in artwork.rs from the supplied SVGs.
5. Home: tile view, empty state, then list view.
6. Device shell: side pane built from the device type, then Overview and Device pages.
7. Headset pages: Headphones, Software equalizer, Microphone.
8. Camera, then mouse and keyboard pages.
9. Profiles and its dialogs, Macros, Presets, Settings.
10. Catalogue, then search.

## Acceptance checklist

- [ ] Every screen matches its reference render at 1280 × 800 for layout, spacing and colour.
- [ ] At 940 × 640 nothing is clipped; panes scroll inside the window.
- [ ] Every colour and size comes from theme.rs; no literals in views.
- [ ] No control appears without the correct support badge.
- [ ] Save never writes to hardware; Apply is disabled while the draft is dirty.
- [ ] All existing tests pass, and the existing service and DSP contracts are unchanged.
- [ ] Every icon-only button has an accessible name and a hover label.
- [ ] Text contrast is at least 4.5:1 on its background.

## Open points

- Readings in the renders (battery 82 %, EQ gains and band frequencies, camera values, bindings) are sample data.
- Per-feature support for the PRO X 2 is read from docs/parity.md and should be checked before it ships as a claim.
- Signal cleanup shows one advanced strip at a time; today each stage's Advanced opens independently and a test asserts that.
- egui::Shadow, custom window decorations and SVG loading through egui_extras have not been verified against the project's egui version.
- Community has no screen; local import and export live under Profiles.
- Not drawn: list-view empty state, microphone error states, Device page for the wheel.
