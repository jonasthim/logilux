"""Verify the shipped daemon's evdev output inside the private guest."""

import itertools
import json
import os
from pathlib import Path
import re
import select
import socket
import struct
import subprocess
import time

assert 'logilux_uinput_qa=1' in Path('/proc/cmdline').read_text().split(), 'This test requires the isolated guest'
BUILD, PROTOCOL = json.loads(Path('/fixture.json').read_text())
USER = 1000
STATE = Path('/state')
UID_DIR = Path('/home/qa')
APP = '/usr/bin/logilux'
AS_USER = dict(user=USER, group=USER, extra_groups=[], env={'HOME': str(UID_DIR), 'PATH': '/usr/bin:/bin'})
EVENT = struct.Struct('@llHHi')
KEY_A = 30
KEY_LEFTCTRL = 29
REQUEST_IDS = itertools.count(1)


def until(check, description, timeout=4):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        result = check()
        if result:
            return result
        time.sleep(0.01)
    raise AssertionError(f'Timed out waiting for {description}')


def request(op, body=None, *, timeout=4, state=STATE, uid=USER):
    bootstrap = op in ('ServiceInfo', 'Shutdown')
    version = 1 if bootstrap else PROTOCOL
    request_id = next(REQUEST_IDS)
    payload = {'op': op}
    if body is not None:
        payload['data'] = body
    if PROTOCOL >= 26 and op in ('SetHostControl', 'ApplyDevice'):
        timeout = max(timeout, 26)
    msg = dict(client_version=BUILD, version=version, id=request_id, request=payload)
    if PROTOCOL >= 26 and not bootstrap:
        msg['deadline_monotonic_ns'] = time.monotonic_ns() + int(timeout * 1_000_000_000)
    with socket.socket(socket.AF_UNIX) as stream:
        stream.settimeout(timeout)
        os.seteuid(uid)
        try:
            stream.connect(str(state/'service.sock'))
        finally:
            os.seteuid(0)
        stream.sendall(json.dumps(msg).encode() + b'\n')
        with stream.makefile('rb') as reply_stream:
            reply = json.loads(reply_stream.readline())
    assert reply['id'] == request_id and reply['version'] == version, reply
    assert reply['service_version'] == BUILD, reply
    return reply['result']


def save(num, mode, steps):
    macro_id = f'00000000-0000-4000-8000-{num:012d}'
    response = request('SaveMacro', {'definition': dict(id=macro_id, revision=0, name=f'Fixture {num}', mode=mode, steps=steps)})
    assert 'Snapshot' in response['Ok'], response
    return macro_id


def cli(*args):
    result = subprocess.run([APP, *args, '--state-dir', str(STATE)], **AS_USER, text=True, capture_output=True, timeout=5)
    assert not result.returncode, result.stderr
    return result.stdout


def event_node():
    matches = []
    for node in Path('/sys/class/input').glob('event*'):
        if (node/'device/name').read_text().strip() == 'Logilux macro output':
            assert '/devices/virtual/input/' in str(node.resolve()), node
            matches.append(Path('/dev/input')/node.name)
    assert len(matches) <= 1, matches
    return matches[0] if matches and matches[0].exists() else None


def read_events(fd, count, timeout=3):
    deadline = time.monotonic() + timeout
    result = []
    while len(result) < count:
        remaining = max(0, deadline - time.monotonic())
        readable, _, _ = select.select([fd], [], [], remaining)
        assert readable, ('Timed out waiting for input events', result)
        data = os.read(fd, EVENT.size * 16)
        result.extend((typ, code, value) for _, _, typ, code, value in EVENT.iter_unpack(data))
    return result


def pair(code, pressed):
    return [(1, code, int(pressed)), (0, 0, 0)]


def completed(expected):
    def observe():
        status = request('Snapshot')['Ok']['Snapshot']['macro_status']
        return status if status and expected in status else None
    return until(observe, expected)


def verify_xorg(node_path, repeated, held, text, unsupported):
    node = Path('/sys/class/input') / node_path.name
    classification = subprocess.run(['/usr/bin/udevadm', 'test-builtin', 'input_id', str(node)],
                                    text=True, capture_output=True, timeout=4, check=True).stdout.splitlines()
    assert 'ID_INPUT_KEYBOARD=1' in classification, classification
    Path('/dev/logilux-macro-fixture').symlink_to(node_path)
    Path('/tmp').chmod(0o1777)
    server_log = Path('/xorg.log')
    client_log = Path('/xorg-client.log')
    with server_log.open('wb') as server_out, subprocess.Popen(
        ['/usr/lib/Xorg', ':0', '-config', '/etc/X11/xorg.conf', '-nolisten', 'tcp',
         '-modulepath', '/usr/lib/xorg/modules', '-noreset', '-ac', '-novtswitch',
         '-sharevts', '-noautoBindGPU', '-extension', 'GLX', '-logfile', '/xorg-full.log', 'vt1'],
        stdout=server_out, stderr=server_out,
    ) as server:
        try:
            def serving():
                assert server.poll() is None, server_log.read_text()
                return Path('/tmp/.X11-unix/X0').is_socket()

            until(serving, 'Xorg display socket')
            subprocess.run(['/usr/bin/setxkbmap', '-display', ':0', '-layout', 'de'],
                           **AS_USER, check=True, timeout=4)
            with client_log.open('wb') as client_err, subprocess.Popen(
                ['/usr/bin/logilux-xorg-capture'], **AS_USER, stdout=subprocess.PIPE,
                stderr=client_err, bufsize=0,
            ) as client:
                def read_line():
                    assert select.select([client.stdout], [], [], 4)[0], 'No focused X11 key event'
                    return client.stdout.readline().decode().strip()

                try:
                    assert read_line() == 'READY'
                    cli('macros', 'run', repeated)
                    letters = [read_line() for _ in range(4)]
                    assert letters == ['press 38 61', 'release 38 61'] * 2, letters
                    completed('2 cycles · 4 events')
                    cli('macros', 'run', held)
                    assert read_line() == 'press 37 ffe3'
                    assert 'key cleanup completed' in cli('macros', 'stop')
                    assert read_line() == 'release 37 ffe3'
                    cli('macros', 'run', unsupported)
                    completed('Macro failed')
                    diagnostics = request('Snapshot')['Ok']['Snapshot']['diagnostics']
                    assert any('U+1F980' in message for message in diagnostics), diagnostics
                    assert not select.select([client.stdout], [], [], 0.1)[0], 'Partial text reached Xorg'
                    xorg_log = Path('/xorg-full.log').read_text()
                    output_id = re.search(r'Adding extended input device "MacroKeyboard".*id (\d+)', xorg_log)
                    assert output_id is not None, xorg_log
                    device = output_id.group(1)

                    def keyboard(device_id, layout):
                        subprocess.run(['/usr/bin/setxkbmap', '-display', ':0', '-device', device_id, '-layout', layout],
                                       **AS_USER, check=True, timeout=4)

                    def names(device_id):
                        return subprocess.check_output(['/usr/bin/xkbcomp', '-xkb', '-i', device_id, ':0', '-'],
                                                       **AS_USER, text=True, timeout=4)

                    keyboard('5', 'de')
                    subprocess.run(['/usr/bin/logilux-xorg-capture', 'activate-xtest'],
                                   **AS_USER, check=True, timeout=4)
                    keyboard(device, 'us')
                    master_names = [row for row in names('3').splitlines() if 'name[group' in row]
                    output_names = [row for row in names(device).splitlines() if 'name[group' in row]
                    assert any('German' in row for row in master_names) and any('English' in row for row in output_names), (device, master_names, output_names)
                    cli('macros', 'run', text)
                    completed('Macro failed')
                    diagnostics = request('Snapshot')['Ok']['Snapshot']['diagnostics']
                    assert any('Logilux output keyboard' in message and 'U+0059' in message for message in diagnostics), diagnostics
                    assert not select.select([client.stdout], [], [], 0.1)[0], 'Mismatched layout emitted a partial macro'
                    assert event_node() == node_path, 'Validation removed the virtual keyboard'
                    keyboard(device, 'de')
                    cli('macros', 'run', text)
                    typed = []
                    for _ in range(10):
                        try:
                            typed.append(read_line())
                        except AssertionError as error:
                            snapshot = request('Snapshot')['Ok']['Snapshot']
                            raise AssertionError((typed, snapshot['macro_status'],
                                                  snapshot['diagnostics'])) from error
                    assert typed == [
                        'press 50 ffe1', 'press 52 59', 'release 52 59', 'release 50 ffe1',
                        'press 108 fe03', 'press 26 20ac', 'release 26 20ac', 'release 108 fe03',
                        'press 36 ff0d', 'release 36 ff0d',
                    ], typed
                    completed('1 cycles · 10 events')
                    assert client.wait(timeout=4) == 0
                finally:
                    if client.poll() is None:
                        client.kill()
        except Exception:
            for log in (server_log, client_log, Path('/xorg-full.log')):
                if log.exists():
                    print(log.read_text()[-11000:], flush=True)
            raise
        finally:
            server.terminate()
            try:
                server.wait(timeout=2)
            except subprocess.TimeoutExpired:
                server.kill()
    return {'events': 16, 'input_properties': classification, 'text_layout': 'de',
            'different_output_map_refused_before_input': True}


def prepare_user():
    UID_DIR.mkdir(parents=True, mode=0o700)
    STATE.mkdir(mode=0o700)
    for path in [UID_DIR, STATE]:
        os.chown(path, USER, USER)


def prepare_uinput():
    prepare_user()
    uinput = Path('/dev/uinput')
    os.chown(uinput, USER, USER)
    uinput.chmod(0o600)


def main():
    prepare_uinput()
    assert event_node() is None
    has_xorg = Path('/usr/bin/logilux-xorg-capture').is_file()
    daemon_user = dict(AS_USER, env={**AS_USER['env'], 'DISPLAY': ':0'}) if has_xorg else AS_USER
    with subprocess.Popen([APP, 'daemon', '--state-dir', str(STATE)], **daemon_user) as daemon:
        try:
            until(lambda: (STATE/'service.sock').exists(), 'service socket')
            info = request('ServiceInfo')['Ok']['ServiceInfo']
            assert (info['build_version'], info['protocol_version']) == (BUILD, PROTOCOL), info
            proc_status = Path(f'/proc/{daemon.pid}/status').read_text().splitlines()
            uid = next(line.split()[2] for line in proc_status if line.startswith('Uid:'))
            assert int(uid) == USER
            repeated = save(1, {'Count': 2}, [{'KeyDown': KEY_A}, {'Delay': 30}, {'KeyUp': KEY_A}])
            held = save(2, 'Toggle', [{'KeyDown': KEY_LEFTCTRL}, {'Delay': 15000}, {'KeyUp': KEY_LEFTCTRL}])
            text = save(3, 'Once', [{'Text': 'Y€\r\n'}])
            unsupported = save(4, 'Once', [{'Text': 'Y🦀'}])
            if not has_xorg:
                rejected = request('RunMacro', {'id': text})
                assert 'active desktop keyboard layout' in rejected['Err']['message'] and event_node() is None, rejected

            # A session without permission must fail before creating an input device.
            Path('/dev/uinput').chmod(0o400)
            cli('macros', 'run', repeated)
            completed('Macro failed')
            diagnostics = request('Snapshot')['Ok']['Snapshot']['diagnostics']
            assert any('Cannot open /dev/uinput' in message and 'Permission denied' in message
                       for message in diagnostics), diagnostics
            assert event_node() is None
            Path('/dev/uinput').chmod(0o600)

            cli('macros', 'run', repeated)
            node_path = until(event_node, 'new uinput node')
            fd = os.open(node_path, os.O_RDONLY | os.O_NONBLOCK)
            try:
                expected_repeat = (pair(KEY_A, True) + pair(KEY_A, False)) * 2
                assert read_events(fd, 8) == expected_repeat
                repeat_status = completed('2 cycles · 4 events')
                cli('macros', 'run', held)
                assert read_events(fd, 2) == pair(KEY_LEFTCTRL, True)
                duplicate = request('RunMacro', {'id': repeated})
                assert 'A macro is running' in duplicate['Err']['message'], duplicate
                start_stop = time.monotonic()
                assert 'key cleanup completed' in cli('macros', 'stop')
                assert read_events(fd, 2) == pair(KEY_LEFTCTRL, False)
                stop_ms = round((time.monotonic() - start_stop) * 1000)
                stop_status = completed('Macro stopped')
                assert '0 cycles · 2 events' in stop_status, stop_status
                cli('macros', 'run', repeated)
                assert event_node() == node_path
                assert read_events(fd, 8) == expected_repeat
                assert not select.select([fd], [], [], 0.1)[0], 'Unexpected input reports following completion'
            finally:
                os.close(fd)
            xorg = verify_xorg(node_path, repeated, held, text, unsupported) if has_xorg else None
            assert 'Message' in request('Shutdown')['Ok']
            assert daemon.wait(timeout=4) == 0
            until(lambda: not node_path.exists(), 'virtual input device removal')
            print(json.dumps(dict(build=BUILD, protocol=PROTOCOL, kernel=os.uname().release, daemon_uid=USER,
                                  repeated=repeat_status, stopped=stop_status, stop_ms=stop_ms,
                                  matched_key_events=10, synchronization_packets=10, device_reused=True,
                                  recovered_uinput_permission=True, shutdown_removed_device=True, xorg=xorg)))
        finally:
            if daemon.poll() is None:
                daemon.terminate()
                try:
                    daemon.wait(timeout=2)
                except subprocess.TimeoutExpired:
                    daemon.kill()


if __name__ == '__main__':
    main()
