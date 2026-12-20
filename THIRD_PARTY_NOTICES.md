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

The desktop Steam library picker uses [steamlocate 2.1.1](https://crates.io/crates/steamlocate/2.1.1).
Its MIT license and William Venner's copyright notice are included in
`packaging/dependency-licenses.txt`.

## Firmware downloads

Firmware updates use ureq 3.4.2 (MIT OR Apache-2.0) with Rustls and the Linux
certificate store for HTTPS. RustCrypto sha2 0.10.9 (MIT OR Apache-2.0) checks
the downloaded cabinet against fwupd’s SHA-256 metadata. The host fwupd service
checks cabinet trust and authorizes installation. Exact dependency versions
and notices are bundled in `packaging/dependency-licenses.txt`.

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


## SADIE II binaural impulse responses

The playback renderer includes an adapted subset of the SADIE II Database
by Cal Armstrong, Lewis Thresh, and Gavin Kearney, University of York.
The input is `D2_48K_24bit_256tap_FIR_SOFA.sofa` from the D2 HRIR archive.
Logilux selected nine horizontal measurements and converted the coefficients
to little-endian binary32. The source measurements are Copyright 2018, University of York, and licensed
Apache-2.0.
[Dataset and source license](https://zenodo.org/records/12092466)

The upstream license text follows.
```text
Apache License
                           Version 2.0, January 2004
                        http://www.apache.org/licenses/

   TERMS AND CONDITIONS FOR USE, REPRODUCTION, AND DISTRIBUTION

   1. Definitions.

      "License" shall mean the terms and conditions for use, reproduction,
      and distribution as defined by Sections 1 through 9 of this document.

      "Licensor" shall mean the copyright owner or entity authorized by
      the copyright owner that is granting the License.

      "Legal Entity" shall mean the union of the acting entity and all
      other entities that control, are controlled by, or are under common
      control with that entity. For the purposes of this definition,
      "control" means (i) the power, direct or indirect, to cause the
      direction or management of such entity, whether by contract or
      otherwise, or (ii) ownership of fifty percent (50%) or more of the
      outstanding shares, or (iii) beneficial ownership of such entity.

      "You" (or "Your") shall mean an individual or Legal Entity
      exercising permissions granted by this License.

      "Source" form shall mean the preferred form for making modifications,
      including but not limited to software source code, documentation
      source, and configuration files.

      "Object" form shall mean any form resulting from mechanical
      transformation or translation of a Source form, including but
      not limited to compiled object code, generated documentation,
      and conversions to other media types.

      "Work" shall mean the work of authorship, whether in Source or
      Object form, made available under the License, as indicated by a
      copyright notice that is included in or attached to the work
      (an example is provided in the Appendix below).

      "Derivative Works" shall mean any work, whether in Source or Object
      form, that is based on (or derived from) the Work and for which the
      editorial revisions, annotations, elaborations, or other modifications
      represent, as a whole, an original work of authorship. For the purposes
      of this License, Derivative Works shall not include works that remain
      separable from, or merely link (or bind by name) to the interfaces of,
      the Work and Derivative Works thereof.

      "Contribution" shall mean any work of authorship, including
      the original version of the Work and any modifications or additions
      to that Work or Derivative Works thereof, that is intentionally
      submitted to Licensor for inclusion in the Work by the copyright owner
      or by an individual or Legal Entity authorized to submit on behalf of
      the copyright owner. For the purposes of this definition, "submitted"
      means any form of electronic, verbal, or written communication sent
      to the Licensor or its representatives, including but not limited to
      communication on electronic mailing lists, source code control systems,
      and issue tracking systems that are managed by, or on behalf of, the
      Licensor for the purpose of discussing and improving the Work, but
      excluding communication that is conspicuously marked or otherwise
      designated in writing by the copyright owner as "Not a Contribution."

      "Contributor" shall mean Licensor and any individual or Legal Entity
      on behalf of whom a Contribution has been received by Licensor and
      subsequently incorporated within the Work.

   2. Grant of Copyright License. Subject to the terms and conditions of
      this License, each Contributor hereby grants to You a perpetual,
      worldwide, non-exclusive, no-charge, royalty-free, irrevocable
      copyright license to reproduce, prepare Derivative Works of,
      publicly display, publicly perform, sublicense, and distribute the
      Work and such Derivative Works in Source or Object form.

   3. Grant of Patent License. Subject to the terms and conditions of
      this License, each Contributor hereby grants to You a perpetual,
      worldwide, non-exclusive, no-charge, royalty-free, irrevocable
      (except as stated in this section) patent license to make, have made,
      use, offer to sell, sell, import, and otherwise transfer the Work,
      where such license applies only to those patent claims licensable
      by such Contributor that are necessarily infringed by their
      Contribution(s) alone or by combination of their Contribution(s)
      with the Work to which such Contribution(s) was submitted. If You
      institute patent litigation against any entity (including a
      cross-claim or counterclaim in a lawsuit) alleging that the Work
      or a Contribution incorporated within the Work constitutes direct
      or contributory patent infringement, then any patent licenses
      granted to You under this License for that Work shall terminate
      as of the date such litigation is filed.

   4. Redistribution. You may reproduce and distribute copies of the
      Work or Derivative Works thereof in any medium, with or without
      modifications, and in Source or Object form, provided that You
      meet the following conditions:

      (a) You must give any other recipients of the Work or
          Derivative Works a copy of this License; and

      (b) You must cause any modified files to carry prominent notices
          stating that You changed the files; and

      (c) You must retain, in the Source form of any Derivative Works
          that You distribute, all copyright, patent, trademark, and
          attribution notices from the Source form of the Work,
          excluding those notices that do not pertain to any part of
          the Derivative Works; and

      (d) If the Work includes a "NOTICE" text file as part of its
          distribution, then any Derivative Works that You distribute must
          include a readable copy of the attribution notices contained
          within such NOTICE file, excluding those notices that do not
          pertain to any part of the Derivative Works, in at least one
          of the following places: within a NOTICE text file distributed
          as part of the Derivative Works; within the Source form or
          documentation, if provided along with the Derivative Works; or,
          within a display generated by the Derivative Works, if and
          wherever such third-party notices normally appear. The contents
          of the NOTICE file are for informational purposes only and
          do not modify the License. You may add Your own attribution
          notices within Derivative Works that You distribute, alongside
          or as an addendum to the NOTICE text from the Work, provided
          that such additional attribution notices cannot be construed
          as modifying the License.

      You may add Your own copyright statement to Your modifications and
      may provide additional or different license terms and conditions
      for use, reproduction, or distribution of Your modifications, or
      for any such Derivative Works as a whole, provided Your use,
      reproduction, and distribution of the Work otherwise complies with
      the conditions stated in this License.

   5. Submission of Contributions. Unless You explicitly state otherwise,
      any Contribution intentionally submitted for inclusion in the Work
      by You to the Licensor shall be under the terms and conditions of
      this License, without any additional terms or conditions.
      Notwithstanding the above, nothing herein shall supersede or modify
      the terms of any separate license agreement you may have executed
      with Licensor regarding such Contributions.

   6. Trademarks. This License does not grant permission to use the trade
      names, trademarks, service marks, or product names of the Licensor,
      except as required for reasonable and customary use in describing the
      origin of the Work and reproducing the content of the NOTICE file.

   7. Disclaimer of Warranty. Unless required by applicable law or
      agreed to in writing, Licensor provides the Work (and each
      Contributor provides its Contributions) on an "AS IS" BASIS,
      WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or
      implied, including, without limitation, any warranties or conditions
      of TITLE, NON-INFRINGEMENT, MERCHANTABILITY, or FITNESS FOR A
      PARTICULAR PURPOSE. You are solely responsible for determining the
      appropriateness of using or redistributing the Work and assume any
      risks associated with Your exercise of permissions under this License.

   8. Limitation of Liability. In no event and under no legal theory,
      whether in tort (including negligence), contract, or otherwise,
      unless required by applicable law (such as deliberate and grossly
      negligent acts) or agreed to in writing, shall any Contributor be
      liable to You for damages, including any direct, indirect, special,
      incidental, or consequential damages of any character arising as a
      result of this License or out of the use or inability to use the
      Work (including but not limited to damages for loss of goodwill,
      work stoppage, computer failure or malfunction, or any and all
      other commercial damages or losses), even if such Contributor
      has been advised of the possibility of such damages.

   9. Accepting Warranty or Additional Liability. While redistributing
      the Work or Derivative Works thereof, You may choose to offer,
      and charge a fee for, acceptance of support, warranty, indemnity,
      or other liability obligations and/or rights consistent with this
      License. However, in accepting such obligations, You may act only
      on Your own behalf and on Your sole responsibility, not on behalf
      of any other Contributor, and only if You agree to indemnify,
      defend, and hold each Contributor harmless for any liability
      incurred by, or claims asserted against, such Contributor by reason
      of your accepting any such warranty or additional liability.

   END OF TERMS AND CONDITIONS

   APPENDIX: How to apply the Apache License to your work.

      To apply the Apache License to your work, attach the following
      boilerplate notice, with the fields enclosed by brackets "[]"
      replaced with your own identifying information. (Don't include
      the brackets!)  The text should be enclosed in the appropriate
      comment syntax for the file format. We also recommend that a
      file or class name and description of purpose be included on the
      same "printed page" as the copyright notice for easier
      identification within third-party archives.

   Copyright [yyyy] [name of copyright owner]

   Licensed under the Apache License, Version 2.0 (the "License");
   you may not use this file except in compliance with the License.
   You may obtain a copy of the License at

       http://www.apache.org/licenses/LICENSE-2.0

   Unless required by applicable law or agreed to in writing, software
   distributed under the License is distributed on an "AS IS" BASIS,
   WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
   See the License for the specific language governing permissions and
   limitations under the License.
```

## Profile scripting

The profile script helper embeds [mlua 0.12.3](https://crates.io/crates/mlua/0.12.3)
and the Lua 5.4.9 implementation bundled by `lua-src 551.1.1`. Both use MIT
licenses. The Lua.org and PUC-Rio license notice from `lua.h` is included
alongside the Rust binding and build crate notices in
`packaging/dependency-licenses.txt`.
