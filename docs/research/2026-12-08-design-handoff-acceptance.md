# Logilux 0.6 design-handoff acceptance

The supplied 37-screen handoff is implemented in the native Rust/egui frontend. The service, IPC version 5, profile schema 4 and DSP implementations are unchanged from 0.5. This is a desktop redesign and interface completion increment; it does not establish additional physical device or acoustic parity.

## Implementation

- Bundled Inter/JetBrains Mono fonts, original SVG artwork/icons and a unified dark/lime theme; native 1280×800 default and 940×640 minimum.
- Custom window header, fixed navigation/device panes, persistent Tile/List gallery, hotspot overviews and frozen readouts with actual read times.
- Headphone onboard and software EQ pages, grouped V4L2 controls, DPI/rate/lighting pages, and editors for Key, Chord, Macro, Text, Launch and Disabled assignments.
- Microphone transport, all 12 recovered parameter presets, calculated EQ/high-pass graph, six cleanup stages and one responsive advanced strip. A saved live edit requires explicit Restart microphone.
- Profile/macro list/detail panes, import/export/delete modals, preset library, audio/service settings, searchable catalogue and keyboard command palette.
- Support badges reflect runtime/read evidence. Existing HID++ adapters are retained instead of copying the prototype's older preferences-only claims.

## Verification

- 204 normal tests passed, with the three opt-in audio integration tests excluded from that count.
- All three synthetic PipeWire integration tests passed separately: processed output/Stop cleanup, daemon-crash cleanup and deleting a processing profile. These tests use uniquely named synthetic null sinks and verify default-input preservation; they do not capture the user's microphone.
- 18 optimized high-pass/default-limiter fixture tests passed. The headless configuration passed 183 tests.
- `cargo fmt --all --check`, strict all-target/all-feature Clippy and the locked release build passed.
- Native Xvfb QA covered 40 populated states at both window sizes, three empty page families at both sizes, and an empty-audio state. The final microphone/macro styling was checked again at both sizes. All values in published screenshots are synthetic fixture data.
- The private IPC ledger recorded explicit reads, one profile save, export and two microphone starts/stops, including Stop-before-Start restart ordering. No hardware Apply request was issued by the fixture sequence. OCR assertions verify successful modal dismissal and the intended error/disconnected states.

A fresh whole-branch review of `9a1212f..942f350` found no critical issue and identified three important corrections. The fix pass adds regressions for dirty macro reselection, idle/pending/partial-apply dock transitions and Escape dismissal of both delete modals. Exported JSON uses a read-only text buffer, and safe Keep actions receive initial focus. Native captures after deletion were repeated because the first acceptance sequence had remained behind the modal.

## Reproduce native QA

Build the release binary first. On Debian/Ubuntu the optional harness needs `xvfb`, `imagemagick`, `python3-xlib`, `libxtst6`, `tesseract-ocr` and `tesseract-ocr-eng`.

```sh
cargo build --release --locked --all-features
python3 tests/native_matrix.py
python3 tests/native_ui.py < target/native-ui/matrix-commands.jsonl
```

The harness launches its own Xvfb display, a private fake Unix service and a fresh private state directory. It never connects to the real device service or invokes actual audio/device operations. Screenshots and the complete request ledger are written under `target/native-ui/`. The command sequence checks keyboard search, live-save/restart ordering, minimum-width global Stop, long profile names, modal dismissal and disconnected/error states. `QA_MODE=empty` starts without devices/profiles/macros; `LOGILUX_UI_OUT` selects a separate output directory. English OCR data must be installed, or supplied through `TESSDATA_PREFIX`.

## Boundaries and deliberate adaptations

The newer hardware adapters remain authoritative. Camera controls use their actual reported kinds/ranges/automatic flags, so a real camera can expose more rows than the reference image; those panes scroll. Headphone guides are labelled as guides, while the voice graph is a calculated filter response. The legibility-adjusted faint text token follows the handoff HTML value. Legacy custom microphone settings remain accessible.

No new physical setter verification, firmware/pairing implementation, physical assignment triggers, surround processing or complete Blue VO!CE equivalence is claimed. Native title-bar viewport commands compile and render under Xvfb; compositor-specific dragging/maximization still needs an interactive X11/Wayland check. Existing user profiles, service sessions and running desktop instances are not replaced by this acceptance run.

Font source/instantiation provenance is in `assets/fonts/design-fonts.json`; complete OFL texts are installed alongside the application. `scripts/generate-notices.py` regenerates notices for the 389 resolved Rust dependencies. Release packaging records its exact source commit and binary SHA-256 and verifies installation/uninstallation in a temporary prefix containing spaces.
