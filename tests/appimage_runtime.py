#!/usr/bin/env python3
"""Actual AppImage fallback ownership checks; help/idle protocol only, no devices."""
import argparse
from concurrent.futures import ThreadPoolExecutor
import hashlib
import json
import os
from pathlib import Path
import resource
import signal
import shutil
import subprocess
import struct
import tempfile
import time
import uuid


def child_environment(root, cache):
    environment = dict(os.environ)
    for key in ('APPIMAGE', 'APPDIR', 'TARGET_APPIMAGE', 'APPIMAGE_EXTRACT_AND_RUN',
                'NO_CLEANUP', 'ARGV0'):
        environment.pop(key, None)
    runtime = root / 'runtime'
    runtime.mkdir(mode=0o700)
    environment.update(HOME=str(root), XDG_STATE_HOME=str(root / 'state'),
                       XDG_RUNTIME_DIR=str(runtime), XDG_CONFIG_HOME=str(root / 'config'),
                       XDG_CACHE_HOME=str(root / 'cache-home'), TMPDIR=str(cache))
    return environment


def writable_app(pid, cache):
    """Observe an owned runtime's real extraction descriptor, never infer a race."""
    try:
        descriptors = list(Path(f'/proc/{pid}/fd').iterdir())
    except FileNotFoundError:
        return None
    for descriptor in descriptors:
        try:
            path = Path(os.readlink(descriptor))
            if not path.is_relative_to(cache) or path.parts[-3:] != ('usr', 'bin', 'logilux'):
                continue
            info = Path(f'/proc/{pid}/fdinfo/{descriptor.name}').read_text()
            flags = int(next(line.split()[1] for line in info.splitlines()
                             if line.startswith('flags:')), 8)
            if flags & os.O_ACCMODE:
                return {'fd': descriptor.name, 'path': str(path), 'flags': oct(flags),
                        'bytes_at_stop': path.stat().st_size}
        except (FileNotFoundError, ProcessLookupError):
            continue
    return None


def retire(process):
    if process.poll() is None:
        # A failed observation can leave our runtime stopped before fork.
        os.killpg(process.pid, signal.SIGCONT)
        os.killpg(process.pid, signal.SIGKILL)
    process.communicate(timeout=3)


def held_writer(image, output):
    """A shared executable writer must not prevent a peer's actual help launch."""
    rows = []
    observed = 0
    for attempt in range(8):
        with tempfile.TemporaryDirectory(prefix='logilux-runtime-writer-') as name:
            root = Path(name)
            cache = root / 'cache'
            cache.mkdir(mode=0o700)
            sentinel = cache / 'unrelated'
            sentinel.write_bytes(b'keep outside extraction')
            environment = child_environment(root, cache)
            first = subprocess.Popen([str(image), '--appimage-extract-and-run', '--help'],
                                     env=environment, stdout=subprocess.PIPE,
                                     stderr=subprocess.PIPE, start_new_session=True)
            paused = False
            row = {'attempt': attempt, 'writer': None}
            try:
                deadline = time.monotonic() + 3
                while time.monotonic() < deadline and first.poll() is None:
                    writer = writable_app(first.pid, cache)
                    if writer is not None:
                        first.send_signal(signal.SIGSTOP)
                        paused = True
                        stop_deadline = time.monotonic() + .5
                        while time.monotonic() < stop_deadline:
                            status = Path(f'/proc/{first.pid}/status').read_text()
                            if any(line.startswith('State:') and '\tT' in line
                                   for line in status.splitlines()):
                                break
                            time.sleep(.001)
                        else:
                            raise AssertionError('owned runtime did not stop at writer barrier')
                        writer = writable_app(first.pid, cache)
                        if writer is not None:
                            row['writer'] = writer
                            break
                        first.send_signal(signal.SIGCONT)
                        paused = False
                    time.sleep(.0005)
                if row['writer'] is None:
                    stdout, stderr = first.communicate(timeout=3)
                    row.update(observed=False, first_status=first.returncode)
                    continue
                observed += 1
                extraction = Path(row['writer']['path']).parents[2]
                peer = subprocess.run([str(image), '--appimage-extract-and-run', '--help'],
                                      env=environment, capture_output=True, timeout=5)
                row.update(observed=True, peer_status=peer.returncode,
                           peer_help=b'Usage:' in peer.stdout,
                           peer_stderr=peer.stderr.decode(errors='replace'),
                           first_executable_retained=Path(row['writer']['path']).is_file(),
                           root_mode=oct(extraction.stat().st_mode & 0o777))
                first.send_signal(signal.SIGCONT)
                paused = False
                stdout, stderr = first.communicate(timeout=5)
                row.update(first_status=first.returncode, first_help=b'Usage:' in stdout,
                           first_stderr=stderr.decode(errors='replace'),
                           extraction_removed=not extraction.exists(),
                           sentinel_retained=sentinel.read_bytes() == b'keep outside extraction',
                           state_created=(root / 'state').exists())
                assert peer.returncode == 0 and row['peer_help'], (
                    'peer failed while an observed extraction writer was held', row)
                assert row['root_mode'] == '0o700', ('extraction root is not private', row)
                assert row['first_executable_retained'], ('peer removed the held executable', row)
                assert row['first_status'] == 0 and row['first_help'], row
                assert row['extraction_removed'] and row['sentinel_retained'], row
                assert not row['state_created'], row
            finally:
                if paused and first.poll() is None:
                    first.send_signal(signal.SIGCONT)
                retire(first)
                rows.append(row)
                (output / 'held-writer.json').write_text(json.dumps(rows, indent=2) + '\n')
        if observed == 3:
            break
    assert observed == 3, ('did not establish three real writer barriers', rows)
    print(json.dumps({'case': 'held-writer', 'observed_interleavings': observed,
                      'peer_launches_succeeded': True}), flush=True)


def parallel_help(image, output):
    rows = []
    for warm in (False, True):
        with tempfile.TemporaryDirectory(prefix='logilux-runtime-parallel-') as name:
            root = Path(name)
            cache = root / 'cache'
            cache.mkdir(mode=0o700)
            sentinel = cache / 'unrelated'
            sentinel.write_bytes(b'keep')
            environment = child_environment(root, cache)

            def run_help(_):
                result = subprocess.run([str(image), '--appimage-extract-and-run', '--help'],
                                        env=environment, capture_output=True, timeout=5)
                return {'status': result.returncode, 'help': b'Usage:' in result.stdout,
                        'stderr': result.stderr.decode(errors='replace')}

            if warm:
                initial = run_help(0)
                assert initial == {'status': 0, 'help': True, 'stderr': ''}, initial
            with ThreadPoolExecutor(max_workers=4) as pool:
                results = list(pool.map(run_help, range(4)))
            row = {'warm': warm, 'launches': results,
                   'remaining': sorted(p.name for p in cache.iterdir()),
                   'state_created': (root / 'state').exists()}
            rows.append(row)
            (output / 'parallel-help.json').write_text(json.dumps(rows, indent=2) + '\n')
            assert all(r == {'status': 0, 'help': True, 'stderr': ''} for r in results), row
            assert row['remaining'] == ['unrelated'] and sentinel.read_bytes() == b'keep', row
            assert not row['state_created'], row
    print(json.dumps({'case': 'parallel-help', 'cold': 4, 'warm': 4}), flush=True)


def wait_helper_root(process, cache, previous):
    deadline = time.monotonic() + 3
    while time.monotonic() < deadline:
        assert process.poll() is None, 'idle helper exited before its owner checked it'
        roots = {p for p in cache.glob('appimage_extracted_*') if p.is_dir()} - previous
        children = Path(f'/proc/{process.pid}/task/{process.pid}/children').read_text().split()
        if len(roots) == 1 and children:
            extraction = roots.pop()
            if (extraction / 'usr/bin/logilux-audio').is_file():
                return extraction
        time.sleep(.002)
    raise AssertionError(('helper did not obtain its own extraction and retained runtime parent',
                          {'previous': sorted(str(p) for p in previous),
                           'visible': sorted(str(p) for p in cache.glob('appimage_extracted_*')),
                           'children': children}))


def held_helpers(image, output):
    """Stop-before-Hello never calls a camera factory or initializes user state."""
    with tempfile.TemporaryDirectory(prefix='logilux-runtime-helpers-') as name:
        root = Path(name)
        cache = root / 'cache'
        cache.mkdir(mode=0o700)
        outside = root / 'outside'
        outside.mkdir(mode=0o700)
        (outside / 'value').write_bytes(b'preserve symlink target')
        environment = child_environment(root, cache)
        processes = []
        sessions = [uuid.uuid4(), uuid.uuid4()]
        row = {}
        packet = lambda session, kind: struct.pack('<4sHH16sQIII', b'LPVX', 1, kind,
                                                   session.bytes, 0, 0, 0, 0)
        try:
            roots = []
            for session in sessions:
                process = subprocess.Popen([str(image), '--appimage-extract-and-run',
                                            'camera-preview-helper', 'fixture-never-open-camera',
                                            str(session)], env=environment, stdin=subprocess.PIPE,
                                           stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                                           start_new_session=True)
                processes.append(process)
                row['helpers_started'] = len(processes)
                roots.append(wait_helper_root(process, cache, set(roots)))
                row['roots_observed'] = [str(p) for p in roots]
            row['unique_roots'] = len(set(roots)) == 2
            row['private_roots'] = all(p.stat().st_mode & 0o777 == 0o700 for p in roots)
            peer = subprocess.run([str(image), '--appimage-extract-and-run', '--help'],
                                  env=environment, capture_output=True, timeout=3)
            row['peer_status'] = peer.returncode
            assert peer.returncode == 0 and b'Usage:' in peer.stdout, row
            stdout, stderr = processes[1].communicate(packet(sessions[1], 3), timeout=2)
            row['second_stop_ack'] = processes[1].returncode == 0 and stdout == packet(sessions[1], 4)
            row['second_removed'] = not roots[1].exists()
            row['first_retained_after_peer_exit'] = (roots[0] / 'usr/bin/logilux').is_file()
            helper = subprocess.run([str(roots[0] / 'usr/bin/logilux-audio'), '--version'],
                                    env=environment, capture_output=True, timeout=2)
            row['sibling_usable_after_peer_exit'] = (helper.returncode == 0
                                                   and helper.stdout.startswith(b'logilux-audio '))
            (roots[0] / 'qa-outside-link').symlink_to(outside, target_is_directory=True)
            stdout, stderr = processes[0].communicate(packet(sessions[0], 3), timeout=2)
            row['first_stop_ack'] = processes[0].returncode == 0 and stdout == packet(sessions[0], 4)
            row['first_removed'] = not roots[0].exists()
            row['outside_preserved'] = (outside / 'value').read_bytes() == b'preserve symlink target'
            row['cache_empty'] = not any(cache.iterdir())
            row['state_created'] = (root / 'state').exists()
            required = ('unique_roots', 'private_roots', 'second_stop_ack', 'second_removed',
                        'first_retained_after_peer_exit', 'sibling_usable_after_peer_exit',
                        'first_stop_ack', 'first_removed', 'outside_preserved', 'cache_empty')
            assert all(row.get(key) is True for key in required), row
            assert not row['state_created'], row
        finally:
            for process in processes:
                retire(process)
            (output / 'held-helpers.json').write_text(json.dumps(row, indent=2) + '\n')
    print(json.dumps({'case': 'held-helpers', 'roots': 2, 'camera_hello_sent': False}), flush=True)


def fixture_cases(fixture, output):
    metadata = json.loads((fixture.parent / 'fixtures.json').read_text())
    images = {}
    for name, entry in metadata['images'].items():
        path = fixture.parent / entry['file']
        assert hashlib.sha256(path.read_bytes()).hexdigest() == entry['sha256'], name
        images[name] = path
    assert images['good'].resolve() == fixture.resolve()
    rows = []
    with tempfile.TemporaryDirectory(prefix='logilux runtime fixture ') as name:
        root = Path(name)
        cache = root / 'cache'
        cache.mkdir(mode=0o700)
        environment = child_environment(root, cache)
        image = root / 'image with spaces.AppImage'
        shutil.copyfile(fixture, image)
        image.chmod(0o755)

        def run(arguments, selected=image, extra=None, cwd=None, preexec=None):
            return subprocess.run([str(selected), '--appimage-extract-and-run', *arguments],
                                  env={**environment, **(extra or {})}, capture_output=True,
                                  timeout=5, cwd=cwd, preexec_fn=preexec)

        try:
            arguments = ['report', 'argument with spaces', '--literal', 'Ω']
            for portable in (False, True):
                if portable:
                    Path(str(image) + '.home').mkdir(mode=0o700)
                    Path(str(image) + '.config').mkdir(mode=0o700)
                result = run(arguments)
                assert result.returncode == 0, result.stderr
                report = json.loads(result.stdout)
                extraction = Path(report['APPDIR'])
                row = {'case': 'portable' if portable else 'arguments', 'status': result.returncode,
                       'report': report, 'removed': not extraction.exists()}
                rows.append(row)
                assert report['argv'] == ['report', 'argument with spaces', '--literal', 'Ω'], row
                assert report['APPIMAGE'] == str(image) and report['ARGV0'] == str(image), row
                assert extraction.is_relative_to(cache) and report['root_mode'] == '0o700', row
                assert row['removed'], row
                assert report['HOME'] == (str(image) + '.home' if portable else str(root)), row
                assert report['XDG_CONFIG_HOME'] == (str(image) + '.config' if portable
                                                     else str(root / 'config')), row
            result = run(['report'], selected='./image with spaces.AppImage', cwd=root)
            assert result.returncode == 0, result.stderr
            report = json.loads(result.stdout)
            row = {'case': 'relative-argv0', 'report': report,
                   'removed': not Path(report['APPDIR']).exists()}
            rows.append(row)
            assert report['ARGV0'] == './image with spaces.AppImage', row
            assert report['APPIMAGE'] == str(image) and row['removed'], row
            for label, arguments, expected in [('nonzero-exit', ['exit', '7'], 7),
                                               ('child-signal', ['signal'], 127)]:
                result = run(arguments)
                row = {'case': label, 'status': result.returncode,
                       'cache_empty': not any(cache.iterdir())}
                rows.append(row)
                assert result.returncode == expected and row['cache_empty'], row
            result = run(['report'], extra={'NO_CLEANUP': '1'})
            assert result.returncode == 0, result.stderr
            retained = Path(json.loads(result.stdout)['APPDIR'])
            row = {'case': 'no-cleanup', 'retained': retained.is_dir(),
                   'private': retained.stat().st_mode & 0o777 == 0o700}
            rows.append(row)
            assert row['retained'] and row['private'] and retained.is_relative_to(cache), row
            shutil.rmtree(retained)
            for label in ('bad_start', 'bad_extract'):
                result = run([], selected=images[label])
                row = {'case': label, 'status': result.returncode,
                       'stderr': result.stderr.decode(errors='replace'),
                       'cache_empty': not any(cache.iterdir())}
                rows.append(row)
                assert result.returncode == 127 and row['cache_empty'], row
            missing = root / 'does-not-exist'
            result = run(['report'], extra={'TMPDIR': str(missing)})
            row = {'case': 'missing-tmpdir', 'status': result.returncode,
                   'missing_untouched': not missing.exists(), 'cache_empty': not any(cache.iterdir())}
            rows.append(row)
            assert result.returncode == 127 and row['missing_untouched'] and row['cache_empty'], row

            def limit_extracted_file_size():
                signal.signal(signal.SIGXFSZ, signal.SIG_IGN)
                resource.setrlimit(resource.RLIMIT_FSIZE, (8192, 8192))

            result = run(['report'], preexec=limit_extracted_file_size)
            row = {'case': 'short-extraction-write', 'status': result.returncode,
                   'stderr': result.stderr.decode(errors='replace'),
                   'app_ran': bool(result.stdout), 'cache_empty': not any(cache.iterdir())}
            rows.append(row)
            assert (result.returncode == 127 and b'Failed to write extracted file' in result.stderr
                    and not row['app_ran'] and row['cache_empty']), row

            def no_forks():
                resource.setrlimit(resource.RLIMIT_NPROC, (0, 0))
            result = run(['report'], preexec=no_forks)
            row = {'case': 'fork-failure', 'status': result.returncode,
                   'stderr': result.stderr.decode(errors='replace'),
                   'cache_empty': not any(cache.iterdir())}
            rows.append(row)
            assert result.returncode == 127 and b'fork()' in result.stderr and row['cache_empty'], row
            result = run(['deny-cleanup'])
            remnants = list(cache.glob('appimage_extracted_*'))
            row = {'case': 'cleanup-failure', 'status': result.returncode,
                   'stderr': result.stderr.decode(errors='replace'), 'remnants': len(remnants)}
            rows.append(row)
            # Repair only our deliberately unwritable fixture roots after observing failure.
            for path in remnants:
                path.chmod(0o700)
                shutil.rmtree(path)
            assert ((not remnants and result.returncode == 0)
                    or (remnants and result.returncode == 127)), (
                        'runtime status disagrees with observed cleanup result', row)
            assert not (root / 'state').exists(), 'launcher fixture created user state'
        finally:
            (output / 'fixture-cases.json').write_text(json.dumps(rows, indent=2) + '\n')
    print(json.dumps({'case': 'fixture-cases', 'checks': len(rows)}), flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('image', type=Path)
    parser.add_argument('--out', type=Path, required=True)
    parser.add_argument('--fixture-image', type=Path)
    parser.add_argument('--case', choices=('all', 'held-writer', 'parallel-help', 'held-helpers', 'fixtures'),
                        default='all')
    args = parser.parse_args()
    assert os.geteuid() != 0, 'Run acceptance as an ordinary user, including in package containers'
    image = args.image.resolve()
    assert image.is_file() and os.access(image, os.X_OK), image
    output = args.out.resolve()
    output.mkdir(parents=True, exist_ok=False)
    (output / 'input.json').write_text(json.dumps({'image': str(image),
        'sha256': hashlib.sha256(image.read_bytes()).hexdigest()}, indent=2) + '\n')
    for name, run in [('held-writer', held_writer), ('parallel-help', parallel_help),
                      ('held-helpers', held_helpers)]:
        if args.case in ('all', name):
            run(image, output)
    if args.case == 'fixtures' or (args.case == 'all' and args.fixture_image):
        assert args.fixture_image, '--fixture-image is required for fixture cases'
        fixture_cases(args.fixture_image.resolve(), output)


if __name__ == '__main__':
    main()
