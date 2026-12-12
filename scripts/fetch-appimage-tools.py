#!/usr/bin/env python3
"""Verify official appimagetool and build the pinned Logilux runtime privately."""
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import subprocess
import urllib.request

out = Path('target/appimage-tools')
out.mkdir(parents=True, exist_ok=True)
records = []
token = os.environ.pop('LOGILUX_APPIMAGE_GITHUB_TOKEN', '')
for repo, asset, name in (
    ('AppImage/appimagetool', 'appimagetool-x86_64.AppImage', 'appimagetool'),
):
    request = urllib.request.Request(f'https://api.github.com/repos/{repo}/releases/tags/continuous',
                                     headers={'User-Agent': 'Logilux-release-builder'})
    if token:
        request.add_unredirected_header('Authorization', f'Bearer {token}')
    with urllib.request.urlopen(request, timeout=60) as response:
        release = json.load(response)
    selected = next(a for a in release['assets'] if a['name'] == asset)
    digest = selected.get('digest', '')
    if not digest.startswith('sha256:') or len(digest) != 71:
        raise SystemExit(f'Official SHA256 missing for {repo}/{asset}')
    path = out / name
    with urllib.request.urlopen(selected['browser_download_url'], timeout=60) as response:
        path.write_bytes(response.read())
    if hashlib.sha256(path.read_bytes()).hexdigest() != digest[7:]:
        path.unlink()
        raise SystemExit(f'SHA256 mismatch for {asset}')
    path.chmod(0o755)
    records.append({'repository': repo, 'asset': asset, 'digest': digest,
                    'asset_id': selected['id'], 'updated_at': selected['updated_at'],
                    'url': selected['browser_download_url'], 'target': release['target_commitish']})

scripts = Path(__file__).resolve().parent
subprocess.run([str(scripts / 'build-appimage-runtime.sh'), str(out)], check=True)
spec = importlib.util.spec_from_file_location('runtime_provenance', scripts / 'appimage-runtime-provenance.py')
provenance = importlib.util.module_from_spec(spec)
spec.loader.exec_module(provenance)
metadata = json.loads((out / 'runtime-build.json').read_text())
records.append(provenance.build_record(out / 'runtime', metadata))
(out / 'tools.json').write_text(json.dumps(records, indent=2) + '\n')
