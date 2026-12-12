"""Verify the shipped daemon's evdev output inside the private guest."""

import itertools
import json
import os
from pathlib import Path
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


def request(op, body=None):
    bootstrap = op in ('ServiceInfo', 'Shutdown')
    version = 1 if bootstrap else PROTOCOL
    request_id = next(REQUEST_IDS)
    payload = {'op': op}
    if body is not None:
        payload['data'] = body
    msg = dict(client_version=BUILD, version=version, id=request_id, request=payload)
    with socket.socket(socket.AF_UNIX) as stream:
        stream.settimeout(4)
        os.seteuid(USER)
        try:
            stream.connect(str(STATE/'service.sock'))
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


UID_DIR.mkdir(parents=True, mode=0o700)
STATE.mkdir(mode=0o700)
for path in [UID_DIR, STATE, Path('/dev/uinput')]:
    os.chown(path, USER, USER)
Path('/dev/uinput').chmod(0o600)
assert event_node() is None
with subprocess.Popen([APP, 'daemon', '--state-dir', str(STATE)], **AS_USER) as daemon:
    try:
        until(lambda: (STATE/'service.sock').exists(), 'service socket')
        info = request('ServiceInfo')['Ok']['ServiceInfo']
        assert (info['build_version'], info['protocol_version']) == (BUILD, PROTOCOL), info
        proc_status = Path(f'/proc/{daemon.pid}/status').read_text().splitlines()
        uid = next(line.split()[2] for line in proc_status if line.startswith('Uid:'))
        assert int(uid) == USER
        repeated = save(1, {'Count': 2}, [{'KeyDown': KEY_A}, {'Delay': 30}, {'KeyUp': KEY_A}])
        held = save(2, 'Toggle', [{'KeyDown': KEY_LEFTCTRL}, {'Delay': 15000}, {'KeyUp': KEY_LEFTCTRL}])
        text = save(3, 'Once', [{'Text': 'sample'}])
        rejected = request('RunMacro', {'id': text})
        assert 'keyboard-layout adapter' in rejected['Err']['message'] and event_node() is None, rejected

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
        assert 'Message' in request('Shutdown')['Ok']
        assert daemon.wait(timeout=4) == 0
        until(lambda: not node_path.exists(), 'virtual input device removal')
        print(json.dumps(dict(build=BUILD, protocol=PROTOCOL, kernel=os.uname().release, daemon_uid=USER,
                              repeated=repeat_status, stopped=stop_status, stop_ms=stop_ms,
                              matched_key_events=10, synchronization_packets=10, device_reused=True,
                              recovered_uinput_permission=True, shutdown_removed_device=True)))
    finally:
        if daemon.poll() is None:
            daemon.terminate()
            try:
                daemon.wait(timeout=2)
            except subprocess.TimeoutExpired:
                daemon.kill()
