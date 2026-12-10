#!/usr/bin/env python3
"""Run the same compiled native/app audio tests on a second private runtime stack."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess

SUITES = (
    'native_capture_helper', 'native_playback_helper', 'native_source_helper',
    'playback_route', 'playback_service', 'voice_route',
)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--artifacts', type=Path, required=True)
    parser.add_argument('--receipt', type=Path, required=True)
    parser.add_argument('--build-root', type=Path, default=Path('/build'))
    args = parser.parse_args()
    assert os.environ.get('LOGILUX_PRIVATE_AUDIO') == '1', 'Use tests/private_audio.py'
    assert os.environ.get('XDG_RUNTIME_DIR', '').startswith('/tmp/logilux-audio-qa-')
    binaries = {}
    for line in args.artifacts.read_text().splitlines():
        row = json.loads(line)
        target = row.get('target', {})
        name = target.get('name')
        if row.get('reason') != 'compiler-artifact' or target.get('kind') != ['test'] or name not in SUITES:
            continue
        assert name not in binaries, ('Duplicate compiled test', name)
        path = Path(row['executable'])
        assert path.is_absolute() and path.resolve().is_relative_to(args.build_root.resolve() / 'debug/deps')
        assert path.is_file() and not path.is_symlink() and os.access(path, os.X_OK)
        binaries[name] = path
    assert set(binaries) == set(SUITES), ('Missing compiled tests', set(SUITES) - set(binaries))
    inputs = {name: {'path': str(path), 'sha256': hashlib.sha256(path.read_bytes()).hexdigest()}
              for name, path in binaries.items()}
    for name in ('logilux', 'logilux-audio'):
        path = args.build_root / 'debug' / name
        assert path.is_file() and not path.is_symlink()
        inputs[name] = {'path': str(path), 'sha256': hashlib.sha256(path.read_bytes()).hexdigest()}
    results = []
    args.receipt.parent.mkdir(parents=True, exist_ok=True)
    for name in SUITES:
        result = subprocess.run([str(binaries[name]), '--ignored', '--test-threads=1',
                                 '--nocapture', '--skip', 'embedded_audio_service_entry'])
        results.append({'suite': name, 'exit_code': result.returncode})
        args.receipt.write_text(json.dumps({'inputs': inputs, 'results': results}, indent=2) + '\n')
        print(json.dumps(results[-1]), flush=True)
    assert all(row['exit_code'] == 0 for row in results), 'Compiled audio suite failed'


if __name__ == '__main__':
    main()
