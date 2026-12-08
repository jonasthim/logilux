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
    for path in sorted(paths):
        parts += [f"\n--- {path.name} ---\n", path.read_text(encoding="utf-8"), "\n"]
(root / "packaging/dependency-licenses.txt").write_text("".join(parts), encoding="utf-8")
print(f"Wrote notices for {len(packages)} resolved crates")
