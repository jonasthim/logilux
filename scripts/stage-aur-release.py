#!/usr/bin/env python3
"""Stage the Arch recipe from a published, stable GitHub release."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import tarfile
import tempfile


RECIPE_FILES = {"PKGBUILD", ".SRCINFO", "logilux.install"}


def uploaded_digest(release, name):
    assets = [asset for asset in release["assets"] if asset["name"] == name]
    if len(assets) != 1 or assets[0]["state"] != "uploaded":
        raise ValueError(f"Expected one uploaded release asset named {name}")
    digest = assets[0].get("digest") or ""
    if not re.fullmatch(r"sha256:[0-9a-f]{64}", digest):
        raise ValueError(f"Missing SHA-256 digest for {name}")
    return digest.removeprefix("sha256:")


def read_recipe(path):
    with tarfile.open(path, "r:gz") as archive:
        members = archive.getmembers()
        if len(members) != len(RECIPE_FILES) or {member.name for member in members} != RECIPE_FILES:
            raise ValueError("Unexpected files in the release AUR recipe")
        if any(not member.isfile() or not 0 < member.size <= 1024 * 1024 for member in members):
            raise ValueError("AUR recipe members must be small regular files")
        return {member.name: archive.extractfile(member).read() for member in members}


def verify_recipe(recipe, version, source_url, portable_digest):
    expected = {
        "pkgbase": "logilux-bin",
        "pkgname": "logilux-bin",
        "pkgver": version,
        "source": source_url,
        "sha256sums": portable_digest,
    }
    fields = [line.strip().split(" = ", 1) for line in recipe[".SRCINFO"].decode().splitlines()]
    for key, value in expected.items():
        if [field[1] for field in fields if len(field) == 2 and field[0] == key] != [value]:
            raise ValueError(f"AUR metadata does not match the GitHub release for {key}")
    expected_pkgbuild = {
        "pkgname": "logilux-bin",
        "pkgver": version,
        "source": f'("{source_url}")',
        "sha256sums": f"('{portable_digest}')",
    }
    contents = recipe["PKGBUILD"].decode().splitlines()
    for key, value in expected_pkgbuild.items():
        assignments = [line for line in contents if line.startswith(f"{key}=")]
        if assignments != [f"{key}={value}"]:
            raise ValueError(f"PKGBUILD does not match the GitHub release for {key}")


def stage(repo, tag, output):
    if not re.fullmatch(r"v[0-9]+\.[0-9]+\.[0-9]+", tag):
        raise ValueError("Expected a release tag in vX.Y.Z form")
    version = tag[1:]
    release = json.loads(subprocess.check_output(["gh", "api", f"repos/{repo}/releases/tags/{tag}"]))
    if release["tag_name"] != tag or release["draft"] is not False or release["prerelease"] is not False:
        raise ValueError(f"GitHub release {tag} must be public and stable")
    recipe_name = f"logilux-bin-{version}-aur.tar.gz"
    portable_name = f"logilux-{version}-linux-x86_64.tar.gz"
    recipe_digest = uploaded_digest(release, recipe_name)
    portable_digest = uploaded_digest(release, portable_name)
    source_url = f"https://github.com/{repo}/releases/download/{tag}/{portable_name}"
    with tempfile.TemporaryDirectory() as work:
        subprocess.run(
            ["gh", "release", "download", tag, "--repo", repo, "--pattern", recipe_name, "--dir", work],
            check=True,
        )
        recipe_path = Path(work) / recipe_name
        if hashlib.sha256(recipe_path.read_bytes()).hexdigest() != recipe_digest:
            raise ValueError("Downloaded AUR recipe does not match the published digest")
        recipe = read_recipe(recipe_path)
        verify_recipe(recipe, version, source_url, portable_digest)
    output.mkdir(parents=True, exist_ok=False)
    for name, contents in recipe.items():
        (output / name).write_bytes(contents)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("tag")
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    try:
        stage(os.environ["GH_REPO"], args.tag, args.output)
    except (ValueError, KeyError, OSError, subprocess.CalledProcessError, tarfile.TarError) as error:
        parser.exit(1, f"Could not stage AUR recipe: {error}\n")


if __name__ == "__main__":
    main()
