# Third-party notices

Logilux is GPL-3.0-or-later; LICENSE contains the full GPLv3 text.

Protocol reconstruction and the EQ serialization implementation were informed by:

- **HeadsetControl**, Sapd and contributors, GPL-3.0. Pinned commit4303f5744de9cbeaee87c5ba85e8f37968865b5a. https://github.com/Sapd/HeadsetControl
- **Solaar**, Solaar contributors, GPL-2.0-or-later (applicable source files). Pinned commite7304c4c451cc9bb4f206a914844525e67856a28. https://github.com/pwr-Solaar/Solaar
- **libratbag**, libratbag contributors, MIT-style license. Research reference only, commitf77322f9c8fa3d6ef27685628a5bed8080954ac9. https://github.com/libratbag/libratbag
- **Logitech cpg-docs**, public protocol reference. Commitf9107a4e3190d798f9be8c5d596f255f5e5741d2. https://github.com/Logitech/cpg-docs

The bundled packaging/dependency-licenses.txt preserves cached crate license and notice texts, authors and versions. Pinned Cargo.lock records Rust dependencies, each under its own published license. Direct dependencies include egui/eframe (MIT OR Apache-2.0), serde/serde_json (MIT OR Apache-2.0), thiserror (MIT OR Apache-2.0), uuid (MIT OR Apache-2.0), rusqlite (MIT), udev (MIT), libc (MIT OR Apache-2.0), and the bundled SQLite engine (public domain). Preserve this source tree/Cargo.lock and the original dependency notices when redistributing builds.

Logitech, G HUB, LIGHTSPEED, LIGHTSYNC, Blue VO!CE and other product names identify compatibility targets and remain their owners' marks. No vendor executable, artwork or UI bundle is included.

Fira Sans regular and medium fonts are bundled under the SIL Open Font License1.1. Digitized data copyright2012–2018 The Mozilla Foundation, Telefonica S.A., Carrois Corporate GbR and bBox Type GmbH.; see assets/fonts/OFL.txt for the original full notice.

- **Inter** and **JetBrains Mono**, their respective project authors, SIL Open Font License1.1. Google Fonts source commits and static instantiation details in assets/fonts/design-fonts.json; full notices bundled.
- Device drawings and icon SVGs under assets/design were supplied by the project owner in the Logilux design handoff; shipped as project artwork.

## Camera preview decoding

The preview backend uses turbojpeg-sys 1.2.0 (Unlicense OR MIT), with its
vendored libjpeg-turbo 3.1.0 linked statically. This software is based in part
on the work of the Independent JPEG Group. The complete libjpeg-turbo BSD
license and IJG README are retained in packaging/dependency-licenses.txt.
The Rust binding license texts are preserved from upstream commit
05da705c6b6147baec1834a4c1f0de5e1df2614b in
packaging/turbojpeg-sys-LICENSE.txt and packaging/turbojpeg-sys-UNLICENSE.txt.

Generated test images use image 0.25.10 (MIT OR Apache-2.0), zune-jpeg 0.5.15
and zune-core 0.5.4 (MIT OR Apache-2.0 OR Zlib). Their original notices are
preserved in the same bundle. Cargo.lock pins the exact registry archives.

## Character pitch processing

**pitch_shift 2.1.0**, Nathan ROYER (author in the published crate manifest),
MIT, https://github.com/NathanRoyer/pitch_shift. Cargo.lock pins the registry
archive checksum. Its manifest declares MIT; the registry archive does not
include a separate license text. The standard terms of that declared license
are reproduced here, alongside the retained manifest author/source notice:

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.

Desktop hotplug monitoring links the host libudev shared library (LGPL-2.1-or-later); native package metadata declares its platform provider. Headless builds omit the Rust udev dependency.

## Native PipeWire playback helper

The Rust helper uses pipewire-sys and libspa-sys0.9.2, under MIT; their published
license notices are included in packaging/dependency-licenses.txt. The helper
uses the host PipeWire client library/modules and compiles SPA header helpers.
PipeWire/SPA headers are MIT-licensed. The API baseline was inspected at
PipeWire0.3.48; upstream LICENSE identifies the distinct ALSA/JACK plugin
exceptions, which this source does not incorporate. Source:
https://github.com/PipeWire/pipewire/tree/0.3.48.

The upstream PipeWire COPYING notice follows:

Copyright © 2018 Wim Taymans

Permission is hereby granted, free of charge, to any person obtaining a
copy of this software and associated documentation files (the "Software"),
to deal in the Software without restriction, including without limitation
the rights to use, copy, modify, merge, publish, distribute, sublicense,
and/or sell copies of the Software, and to permit persons to whom the
Software is furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice (including the next
paragraph) shall be included in all copies or substantial portions of the
Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT.  IN NO EVENT SHALL
THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING
FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
DEALINGS IN THE SOFTWARE.

---

The above is the version of the MIT "Expat" License used by X.org:

    http://cgit.freedesktop.org/xorg/xserver/tree/COPYING


## Rebuilt AppImage runtime (development)

The development AppImage build uses the original MIT AppImage/type2-runtime
source at `fedfad51acc2860b2916a1eef32ba4a500ff31ef` with a separate Logilux patch.
Its original notice, source hashes and build recipe are preserved under
`packaging/appimage-runtime`. Packages stage that tree under
`/usr/share/doc/logilux/appimage-runtime`; portable archives retain the source.

The runtime statically links musl, libfuse, squashfuse, Zstandard, zlib and mimalloc.
Their original notices and license texts are preserved in
`packaging/appimage-runtime-dependency-licenses.txt`, with original source URLs,
archive/blob identities and notice hashes in
`packaging/appimage-runtime-license-sources.json`. Packages install both alongside
this file. The build record identifies actual compiler/package versions and the
emitted runtime digest; it does not claim the official runtime binary asset ID.
The complete pinned libfuse 3.15.0 source archive is retained in
`packaging/appimage-runtime-library-sources` and installed under the same name
in the package documentation. It keeps its original LGPL/GPL terms and full
license files. Together with the runtime source, mount patch and build recipe,
it provides the source needed to rebuild and relink that static library.
The original libfuse/squashfuse source archive URLs and hashes, library-only build
configuration and mount patch are retained in the source/build recipe.

This integration remains unreleased. Its separately reviewed runtime passes
package lifecycle and runtime acceptance checks. Final hosted checks for the
paired UI correction and publication/download verification remain delivery gates;
published assets are unchanged.
