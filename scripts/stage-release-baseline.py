#!/usr/bin/env python3
"""Stage the executable pair from the preceding public stable release."""

import argparse
import hashlib
import json
from pathlib import Path
import re
import shutil
import subprocess
import tarfile
import tempfile


VERSION = re.compile(r"(?:0|[1-9][0-9]*)\.(?:0|[1-9][0-9]*)\.(?:0|[1-9][0-9]*)")
EXECUTABLES = ("logilux", "logilux-audio")


def version_parts(version):
    if not VERSION.fullmatch(version):
        raise ValueError("Expected an X.Y.Z release version")
    return tuple(map(int, version.split(".")))


def previous_stable(releases, candidate):
    earlier = []
    for release in releases:
        tag = release["tag_name"]
        if release["draft"] or release["prerelease"] or not tag.startswith("v"):
            continue
        version = tag[1:]
        if VERSION.fullmatch(version) and (parts := version_parts(version)) < candidate:
            earlier.append((parts, release))
    return max(earlier, key=lambda entry: entry[0])[1] if earlier else None


def portable_digest(release, name):
    assets = [asset for asset in release["assets"] if asset["name"] == name]
    if len(assets) != 1 or assets[0]["state"] != "uploaded":
        raise ValueError(f"Expected one uploaded release asset named {name}")
    digest = assets[0].get("digest") or ""
    if not re.fullmatch(r"sha256:[0-9a-f]{64}", digest):
        raise ValueError(f"Missing SHA-256 digest for {name}")
    return digest.removeprefix("sha256:")


def sha256(path):
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for block in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(block)
    return digest.hexdigest()


def stage_executables(path, prefix, output):
    with tarfile.open(path, "r:gz") as archive:
        members = archive.getmembers()
        for name in EXECUTABLES:
            matches = [member for member in members if member.name == f"{prefix}/bin/{name}"]
            if len(matches) != 1 or not matches[0].isfile() or not 0 < matches[0].size <= 512 * 1024 ** 2:
                raise ValueError(f"Expected one regular executable named {name} in the release archive")
            target = output / name
            with archive.extractfile(matches[0]) as source, target.open("xb") as destination:
                shutil.copyfileobj(source, destination)
            target.chmod(0o755)


def stage(repository, candidate, output):
    candidate_parts = version_parts(candidate)
    if output.exists():
        raise ValueError(f"Upgrade baseline path already exists: {output}")
    listing = subprocess.check_output([
        "gh", "api", "--paginate", "--slurp", f"repos/{repository}/releases?per_page=100",
    ], timeout=60)
    release = previous_stable((release for page in json.loads(listing) for release in page), candidate_parts)
    if release is None:
        message = f"No earlier public stable release precedes v{candidate}"
        output.mkdir(parents=True, exist_ok=False)
        (output / "unavailable").write_text(f"{message}\n")
        print(message)
        return
    tag = release["tag_name"]
    version = tag[1:]
    prefix = f"logilux-{version}-linux-x86_64"
    name = f"{prefix}.tar.gz"
    expected = portable_digest(release, name)
    output.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=output.parent) as work:
        subprocess.run([
            "gh", "release", "download", tag, "--repo", repository, "--pattern", name, "--dir", work,
        ], check=True, timeout=180)
        downloaded = Path(work) / name
        if sha256(downloaded) != expected:
            raise ValueError("Downloaded portable package does not match the published digest")
        verified = Path(work) / "verified"
        verified.mkdir(mode=0o755)
        stage_executables(downloaded, prefix, verified)
        (verified / "version").write_text(f"{version}\n")
        verified.rename(output)
    print(f"Verified upgrade baseline {tag} ({expected})")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("repository")
    parser.add_argument("candidate")
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    try:
        stage(args.repository, args.candidate, args.output)
    except (ValueError, KeyError, OSError, subprocess.SubprocessError, tarfile.TarError) as error:
        parser.exit(1, f"Could not stage release upgrade baseline: {error}\n")


if __name__ == "__main__":
    main()
