#!/usr/bin/env python3
"""Regenerate redistribution notices from the exact Cargo.lock resolution.

Requires the resolved crates in Cargo's source cache (cargo fetch --locked).
Includes target, build and dev dependencies; not all are linked into a release.
"""
import json
from pathlib import Path
import subprocess

root = Path(__file__).resolve().parents[1]
metadata = json.loads(subprocess.check_output(
    ["cargo", "metadata", "--locked", "--format-version", "1"], cwd=root
))
parts = ["Third-party Rust dependency notices\nGenerated from Cargo.lock and cached crate manifests/license files.\nIncludes resolved target/build/dev dependencies; some may not be linked in the release binary.\n"]
packages = sorted((p for p in metadata["packages"] if p["source"]), key=lambda p: (p["name"], p["version"]))
for package in packages:
    source = Path(package["manifest_path"]).parent
    parts += ["\n" + "=" * 72 + "\n", f"{package['name']} {package['version']}\n",
              f"License: {package['license'] or 'See bundled license file'}\n",
              f"Authors: {', '.join(package['authors'])}\n",
              f"Source: {package['repository'] or package['source']}\n"]
    paths = {p for p in source.iterdir() if p.is_file() and p.name.upper().startswith(("LICENSE", "LICENCE", "COPYING", "NOTICE"))}
    if package.get("license_file"):
        paths.add(source / package["license_file"])
    if package['name'] == 'turbojpeg-sys':
        # The crate archive omits its workspace's Rust license files; the pinned
        # upstream copies are retained locally. Preserve the vendored C notices too.
        paths.update([
            root / 'packaging/turbojpeg-sys-LICENSE.txt',
            root / 'packaging/turbojpeg-sys-UNLICENSE.txt',
            source / 'libjpeg-turbo/LICENSE.md',
            source / 'libjpeg-turbo/README.ijg',
        ])
    if package['name'] == 'lua-src':
        # The crate's own MIT license differs from the bundled Lua interpreter's
        # copyright. Preserve the Lua 5.4.9 notice from its public header.
        header = (source / 'lua-5.4.9/lua.h').read_text(encoding='utf-8')
        start = header.index('* Copyright (C) 1994-2026 Lua.org, PUC-Rio.')
        end = header.index('*/', start)
        parts += ['\n--- lua-5.4.9/lua.h license ---\n', header[start:end], '\n']
    for path in sorted(paths):
        label = path.relative_to(source) if path.is_relative_to(source) else path.relative_to(root)
        parts += [f"\n--- {label} ---\n", path.read_text(encoding="utf-8"), "\n"]
(root / "packaging/dependency-licenses.txt").write_text("".join(parts), encoding="utf-8")
print(f"Wrote notices for {len(packages)} resolved crates")
