#!/usr/bin/env python3
"""Build small private launcher fixtures with the actual chosen AppImage runtime."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

p = argparse.ArgumentParser(description=__doc__)
p.add_argument('--tool', type=Path, required=True)
p.add_argument('--runtime', type=Path, required=True)
p.add_argument('--out', type=Path, required=True)
a = p.parse_args()
tool, runtime, output = a.tool.resolve(), a.runtime.resolve(), a.out.resolve()
output.mkdir(parents=True, exist_ok=False)
output.chmod(0o755)
with tempfile.TemporaryDirectory(prefix='logilux-launcher-fixture-') as name:
    root = Path(name)
    appdir = root / 'AppDir'
    appdir.mkdir(mode=0o755)
    appdir.chmod(0o755)
    apprun = appdir / 'AppRun'
    original = Path('tests/fixtures/appimage-runtime/AppRun').read_bytes()
    apprun.write_bytes(original)
    apprun.chmod(0o755)
    (appdir / 'extraction-payload').write_bytes(b'logilux runtime fixture\n' * 4096)
    (appdir / 'runtime-fixture.desktop').write_text(
        '[Desktop Entry]\nType=Application\nName=Runtime fixture\nExec=AppRun\n'
        'Icon=runtime-fixture\nCategories=Utility;\n')
    shutil.copyfile('packaging/logilux.svg', appdir / 'runtime-fixture.svg')
    for path in appdir.iterdir():
        if path.name != 'AppRun':
            path.chmod(0o644)
    environment = {**os.environ, 'ARCH': 'x86_64', 'APPIMAGE_EXTRACT_AND_RUN': '1',
                   'TMPDIR': str(root), 'HOME': str(root), 'XDG_CONFIG_HOME': str(root / 'config')}
    environment.pop('NO_CLEANUP', None)
    environment.pop('TARGET_APPIMAGE', None)
    for filename, contents in [('fixture.AppImage', original),
                               ('bad-start.AppImage', b'#!/nonexistent/logilux-qa-interpreter\n')]:
        apprun.write_bytes(contents)
        with (output / (filename + '.log')).open('wb') as log:
            subprocess.run([str(tool), '--runtime-file', str(runtime), str(appdir),
                            str(output / filename)], env=environment,
                           stdout=log, stderr=subprocess.STDOUT, check=True, timeout=30)
    good = output / 'fixture.AppImage'
    offset = int(subprocess.check_output([str(good), '--appimage-offset'], timeout=3))
    broken = output / 'bad-extract.AppImage'
    broken.write_bytes(good.read_bytes()[:offset + 32])
    broken.chmod(0o755)
records = {name: {'file': filename, 'sha256': hashlib.sha256((output / filename).read_bytes()).hexdigest()}
           for name, filename in [('good', 'fixture.AppImage'), ('bad_start', 'bad-start.AppImage'),
                                  ('bad_extract', 'bad-extract.AppImage')]}
(output / 'fixtures.json').write_text(json.dumps({'runtime_sha256': hashlib.sha256(runtime.read_bytes()).hexdigest(),
                                                'images': records}, indent=2) + '\n')
print(json.dumps({'fixture_images': len(records), 'output': str(output)}))
