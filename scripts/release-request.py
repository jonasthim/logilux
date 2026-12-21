#!/usr/bin/env python3
"""Validate a committed release request against the source being built."""

import argparse
import json
from pathlib import Path
import re


VERSION = re.compile(r"(?:0|[1-9][0-9]*)\.(?:0|[1-9][0-9]*)\.(?:0|[1-9][0-9]*)")


def unique_object(pairs):
    result = dict(pairs)
    if len(result) != len(pairs):
        raise ValueError("Release request contains duplicate JSON keys")
    return result


def release_request(root):
    request = json.loads((root / "docs/releases/publish.json").read_text(),
                         object_pairs_hook=unique_object)
    if not isinstance(request, dict) or set(request) != {"version", "prerelease"}:
        raise ValueError("Release request must contain version and prerelease")
    version = request["version"]
    if not isinstance(version, str) or not VERSION.fullmatch(version):
        raise ValueError("Release request must use an X.Y.Z version")
    if type(request["prerelease"]) is not bool:
        raise ValueError("Release request prerelease must be a JSON boolean")

    manifest = (root / "Cargo.toml").read_text()
    package = re.search(r"^\[package\]\s*\n(.*?)(?=^\[|\Z)", manifest, re.M | re.S)
    package_version = re.search(r'^version = "([^"]+)"$', package[1], re.M) if package else None
    if not package_version or package_version[1] != version:
        raise ValueError("Release request version does not match Cargo.toml")
    if not (root / f"docs/releases/v{version}.md").is_file():
        raise ValueError("Release request is missing its authored release notes")
    return version, request["prerelease"]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", type=Path, default=Path(__file__).resolve().parents[1])
    args = parser.parse_args()
    try:
        version, prerelease = release_request(args.root)
    except (OSError, ValueError) as error:
        parser.exit(1, f"{error}\n")
    print(version, str(prerelease).lower())


if __name__ == "__main__":
    main()
