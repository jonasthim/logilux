# Third-party notices

Logilux is GPL-3.0-or-later; LICENSE contains the full GPLv3 text.

Protocol reconstruction and the EQ serialization implementation were informed by:

- **HeadsetControl**, Sapd and contributors, GPL-3.0. Pinned commit4303f5744de9cbeaee87c5ba85e8f37968865b5a. https://github.com/Sapd/HeadsetControl
- **Solaar**, Solaar contributors, GPL-2.0-or-later (applicable source files). Pinned commite7304c4c451cc9bb4f206a914844525e67856a28. https://github.com/pwr-Solaar/Solaar
- **libratbag**, libratbag contributors, MIT-style license. Research reference only, commitf77322f9c8fa3d6ef27685628a5bed8080954ac9. https://github.com/libratbag/libratbag
- **Logitech cpg-docs**, public protocol reference. Commitf9107a4e3190d798f9be8c5d596f255f5e5741d2. https://github.com/Logitech/cpg-docs

The bundled packaging/dependency-licenses.txt preserves cached crate license and notice texts, authors and versions. Pinned Cargo.lock records Rust dependencies, each under its own published license. Direct dependencies include egui/eframe (MIT OR Apache-2.0), serde/serde_json (MIT OR Apache-2.0), thiserror (MIT OR Apache-2.0), uuid (MIT OR Apache-2.0), rusqlite (MIT), libc (MIT OR Apache-2.0), and the bundled SQLite engine (public domain). Preserve this source tree/Cargo.lock and the original dependency notices when redistributing builds.

Logitech, G HUB, LIGHTSPEED, LIGHTSYNC, Blue VO!CE and other product names identify compatibility targets and remain their owners' marks. No vendor executable, artwork or UI bundle is included.

Fira Sans regular and medium fonts are bundled under the SIL Open Font License1.1. Digitized data copyright2012–2018 The Mozilla Foundation, Telefonica S.A., Carrois Corporate GbR and bBox Type GmbH.; see assets/fonts/OFL.txt for the original full notice.

- **Inter** and **JetBrains Mono**, their respective project authors, SIL Open Font License1.1. Google Fonts source commits and static instantiation details in assets/fonts/design-fonts.json; full notices bundled.
- Device drawings and icon SVGs under assets/design were supplied by the project owner in the Logilux design handoff; shipped as project artwork.
