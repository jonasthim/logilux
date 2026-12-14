"""Exercise the published assignment reads on the guest's emulated HID bus."""

from contextlib import ExitStack
import fcntl
import json
import os
from pathlib import Path
import select
import signal
import socket
import subprocess
import time
import uuid

from macro_uinput_guest import (
    APP, AS_USER, BUILD, PROTOCOL, STATE, UID_DIR, USER, KEY_A, KEY_LEFTCTRL, cli, completed, event_node,
    pair, prepare_uinput, prepare_user, read_events, request, save, until,
)


def start_claim_listener(cleanup):
    if PROTOCOL < 26:
        return
    owner = USER + 2
    state = Path('/run/logilux-hidpp-claims')
    state.mkdir(mode=0o700, parents=True)
    os.chown(state, owner, owner)
    path = Path('/run/logilux-hidpp.sock')
    listener = cleanup.enter_context(socket.socket(socket.AF_UNIX, socket.SOCK_SEQPACKET))
    listener.bind(str(path))
    cleanup.callback(path.unlink)
    path.chmod(0o666)
    listener.listen()
    launcher = """import os, sys
fd = int(sys.argv[1])
if fd != 3:
    os.dup2(fd, 3)
    os.close(fd)
os.set_inheritable(3, True)
os.environ.update(LISTEN_PID=str(os.getpid()), LISTEN_FDS='1')
os.execv(sys.argv[2], [sys.argv[2], 'device-access', 'claim-listener'])
"""
    def launch():
        return start(cleanup, ['/usr/bin/python3', '-c', launcher, str(listener.fileno()), APP],
                     user=owner, group=owner, extra_groups=[], pass_fds=[listener.fileno()])

    return launch


def start(cleanup, argv, **kwargs):
    process = subprocess.Popen(argv, **kwargs)

    def stop():
        if process.poll() is None:
            process.terminate()
            try:
                process.wait(timeout=2)
            except subprocess.TimeoutExpired:
                process.kill()
                process.wait(timeout=2)

    cleanup.callback(stop)
    return process


def hidraw(serial='logilux-hidraw-fixture'):
    for node in Path('/sys/class/hidraw').glob('hidraw*'):
        if f'HID_UNIQ={serial}' in (node / 'device/uevent').read_text().splitlines():
            path = Path('/dev') / node.name
            if path.exists():
                return path
    return None


def receive(fd):
    assert select.select([fd], [], [], 2)[0], 'HID++ input was not readable'
    return os.read(fd, 64)


def wait_line(process, expected):
    assert select.select([process.stdout], [], [], 3)[0], f'Rust observer did not report {expected}'
    assert process.stdout.readline().strip() == expected


def start_emulator(cleanup, *args, serial='logilux-hidraw-fixture', pass_fds=()):
    if serial != 'logilux-hidraw-fixture':
        args = (*args, serial)
    emulator = start(cleanup, ['/usr/bin/hidpp-assignment-fixture', *args], pass_fds=pass_fds)
    path = until(lambda: hidraw(serial), 'emulated hidraw device')
    os.chown(path, USER, USER)
    os.chmod(path, 0o600)
    return emulator, path


def test_replacement(binary):
    with ExitStack() as cleanup:
        emulator, path = start_emulator(cleanup)
        process = start(cleanup, [binary, path, '--replacement'],
                        stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, **AS_USER)
        wait_line(process, 'original diverted')
        emulator.terminate()
        emulator.wait(timeout=3)
        until(lambda: not path.exists(), 'hidraw node removal')

        _, replacement_path = start_emulator(cleanup)
        assert replacement_path == path, 'expected reuse of the original hidraw device name'
        process.stdin.write('replacement ready\n')
        process.stdin.flush()
        wait_line(process, 'replacement untouched')
        assert process.wait(timeout=3) == 0


def test_macro_service():
    with ExitStack() as cleanup:
        emulator, path = start_emulator(cleanup, '--macro-service')
        control = os.open(path, os.O_RDWR | os.O_NONBLOCK)
        cleanup.callback(os.close, control)

        def start_daemon():
            process = start(cleanup, [APP, 'daemon', '--state-dir', str(STATE)], **AS_USER)
            until(lambda: (STATE / 'service.sock').exists() and process.poll() is None,
                  'button macro service')
            return process

        def fixture_action(value):
            frame = bytes((0x11, 0xff, 0x7e, 0x0c, value)).ljust(20, b'\0')
            assert os.write(control, frame) == len(frame)

        def press(down):
            fixture_action(int(down))

        daemon = start_daemon()
        devices = request('Snapshot')['Ok']['Snapshot']['devices']
        device = next(device for device in devices if device['usb_id'] == '046d:c099')
        device_id = device['id']
        macro_id = save(71, 'WhileHeld', [{'KeyDown': KEY_LEFTCTRL}, {'Delay': 10000}])

        def flags():
            reply = request('AssignmentReporting', {'device_id': device_id, 'control_id': 0x56,
                                                    'connection_epoch': 1, 'change': None})
            reporting = reply['Ok']['AssignmentReporting']['mapping']['reporting']
            assert reporting['mapped_to'] == 0x53, reporting
            return reporting['flags']

        def approval():
            reply = request('AssignmentReporting', {'device_id': device_id, 'control_id': 0x56,
                                                    'connection_epoch': 1, 'change': None})
            return reply['Ok']['AssignmentReporting']['mapping']['observation']

        assert flags() == 0x100
        command = {'id': macro_id, 'device_id': device_id, 'control_id': 0x56}
        assert 'Err' in request('ArmButtonMacro', {**command,
            'proof': {'observation': approval(), 'macro_revision': 2}})
        assert 'Err' in request('ArmButtonMacro', {**command,
            'proof': {'observation': '00000000-0000-4000-8000-000000000001', 'macro_revision': 1}})
        assert flags() == 0x100
        assert 'Message' in request('ArmButtonMacro', {**command,
            'proof': {'observation': approval(), 'macro_revision': 1}})['Ok']
        snapshot = request('Snapshot')['Ok']['Snapshot']
        assert snapshot['button_macros'] == [{
            'device_id': device_id, 'control_id': 0x56, 'macro_id': macro_id,
        }], snapshot['button_macros']
        assert request('ServiceInfo')['Ok']['ServiceInfo']['macro_active']
        assert flags() == 0x101
        press(True)
        node = until(event_node, 'triggered virtual keyboard')
        fd = os.open(node, os.O_RDONLY | os.O_NONBLOCK)
        cleanup.callback(os.close, fd)
        assert read_events(fd, 2) == pair(KEY_LEFTCTRL, True)
        press(False)
        assert read_events(fd, 2) == pair(KEY_LEFTCTRL, False)
        completed('key cleanup completed')
        assert flags() == 0x101
        assert 'key cleanup completed' in cli('macros', 'stop')
        assert flags() == 0x100
        assert not request('ServiceInfo')['Ok']['ServiceInfo']['macro_active']

        assert 'armed' in cli('macros', 'arm', macro_id, device_id, '56')
        fixture_action(2)
        assert 'Err' in request('CancelMacro')
        snapshot = request('Snapshot')['Ok']['Snapshot']
        assert not snapshot.get('button_macros') and snapshot['button_restore_pending']
        assert flags() == 0x100
        assert 'key cleanup completed' in cli('macros', 'stop')
        assert not request('Snapshot')['Ok']['Snapshot']['button_restore_pending']

        removable = save(79, 'Toggle', [{'KeyDown': KEY_LEFTCTRL}, {'Delay': 10000}])
        assert 'armed' in cli('macros', 'arm', removable, device_id, '56')
        press(True)
        assert read_events(fd, 2) == pair(KEY_LEFTCTRL, True)
        fixture_action(5)
        for _ in range(2):
            assert 'Err' in request('DeleteMacro', {'id': removable})
            assert flags() == 0x101
            snapshot = request('Snapshot')['Ok']['Snapshot']
            assert snapshot['button_restore_pending']
            assert any(macro['id'] == removable for macro in snapshot['macros'])
        assert read_events(fd, 2) == pair(KEY_LEFTCTRL, False)
        assert 'Macro queued' in cli('macros', 'run', removable)
        assert read_events(fd, 2) == pair(KEY_LEFTCTRL, True)
        fixture_action(7)
        assert 'Err' in request('DeleteMacro', {'id': removable})
        assert read_events(fd, 2, timeout=1) == pair(KEY_LEFTCTRL, False)
        snapshot = request('Snapshot')['Ok']['Snapshot']
        assert snapshot['button_restore_pending']
        assert any(macro['id'] == removable for macro in snapshot['macros'])
        assert flags() == 0x101
        assert 'Ok' in request('DeleteMacro', {'id': removable})
        assert flags() == 0x100
        snapshot = request('Snapshot')['Ok']['Snapshot']
        assert not snapshot.get('button_macros') and not snapshot['button_restore_pending']
        assert all(macro['id'] != removable for macro in snapshot['macros'])
        press(False)

        for mode, repeats in [('Once', 1), ({'Count': 2}, 2)]:
            counted = save(71 + repeats + 1, mode, [{'KeyDown': KEY_A}, {'KeyUp': KEY_A}])
            assert 'armed' in cli('macros', 'arm', counted, device_id, '56')
            press(True)
            press(False)
            assert read_events(fd, 4 * repeats) == (pair(KEY_A, True) + pair(KEY_A, False)) * repeats
            completed(f'{repeats} cycles')
            assert 'key cleanup completed' in cli('macros', 'stop')
            assert flags() == 0x100

        toggle = save(75, 'Toggle', [{'KeyDown': KEY_LEFTCTRL}, {'Delay': 10000}])
        assert 'armed' in cli('macros', 'arm', toggle, device_id, '56')
        press(True)
        assert read_events(fd, 2) == pair(KEY_LEFTCTRL, True)
        press(False)
        assert not select.select([fd], [], [], 0.1)[0], 'Toggle released before the second press'
        press(True)
        assert read_events(fd, 2) == pair(KEY_LEFTCTRL, False)
        press(False)
        assert flags() == 0x101
        press(True)
        assert read_events(fd, 2) == pair(KEY_LEFTCTRL, True)
        press(False)
        assert 'key cleanup completed' in cli('macros', 'stop')
        assert read_events(fd, 2) == pair(KEY_LEFTCTRL, False)
        assert flags() == 0x100

        assert 'armed' in cli('macros', 'arm', macro_id, device_id, '56')
        press(True)
        assert read_events(fd, 2) == pair(KEY_LEFTCTRL, True)
        daemon.kill()
        daemon.wait(timeout=4)
        until(lambda: not node.exists(), 'uinput device removal after service death')
        # SIGKILL leaves its socket behind. Wait for the new service to answer
        # rather than treating that old filesystem entry as readiness.
        daemon = start_daemon()
        def recovered():
            try:
                return flags() == 0x100
            except (ConnectionRefusedError, FileNotFoundError):
                return False
        until(recovered, 'button restoration on restart')
        assert not request('ServiceInfo')['Ok']['ServiceInfo']['macro_active']

        assert 'armed' in cli('macros', 'arm', macro_id, device_id, '56')
        press(True)
        new_node = until(event_node, 'new virtual keyboard after restart')
        new_fd = os.open(new_node, os.O_RDONLY | os.O_NONBLOCK)
        cleanup.callback(os.close, new_fd)
        assert read_events(new_fd, 2) == pair(KEY_LEFTCTRL, True)
        emulator.terminate()
        emulator.wait(timeout=3)
        assert read_events(new_fd, 2) == pair(KEY_LEFTCTRL, False)
        completed('Button macro stopped')
        assert not request('ServiceInfo')['Ok']['ServiceInfo']['macro_active']
        assert 'key cleanup completed' in cli('macros', 'stop')
        assert 'Message' in request('Shutdown')['Ok']
        assert daemon.wait(timeout=4) == 0


def test_receiver_macro_service():
    with ExitStack() as cleanup:
        emulator, path = start_emulator(cleanup, '--macro-receiver')
        control = os.open(path, os.O_RDWR | os.O_NONBLOCK)
        cleanup.callback(os.close, control)
        daemon = start(cleanup, [APP, 'daemon', '--state-dir', str(STATE)], **AS_USER)
        until(lambda: (STATE / 'service.sock').exists() and daemon.poll() is None,
              'receiver macro daemon')

        def snapshot():
            return request('Snapshot')['Ok']['Snapshot']

        parent = next(device for device in snapshot()['devices'] if device['usb_id'] == '046d:c099')

        def slots():
            reply = request('ProbeDevice', {'device_id': parent['id']})
            rows = reply['Ok']['HidppStates']
            return {row['device']['hidpp']['index']: row['device'] for row in rows}

        fcntl.flock(control, fcntl.LOCK_EX | fcntl.LOCK_NB)
        try:
            probe = request('ProbeDevice', {'device_id': parent['id']}, timeout=7)
            assert probe['Err']['message'] == 'Operation timed out', probe
        finally:
            fcntl.flock(control, fcntl.LOCK_UN)

        original = slots()
        assert set(original) == {1, 2}
        left, right = original[1], original[2]
        assert left['id'] != right['id'] and left['hid_path'] == right['hid_path']
        assert all(device['hidpp']['parent_id'] == parent['id'] for device in (left, right))

        def flags(device):
            reply = request('AssignmentReporting', {'device_id': device['id'], 'control_id': 0x56,
                                                    'connection_epoch': 1, 'change': None})
            return reply['Ok']['AssignmentReporting']['mapping']['reporting']['flags']

        def send(action, slot=1):
            frame = bytes((0x11, 0xff, 0x7e, 0x0c, action, slot)).ljust(20, b'\0')
            assert os.write(control, frame) == len(frame)

        macro_id = save(80, 'WhileHeld', [{'KeyDown': KEY_LEFTCTRL}, {'Delay': 10000}])
        assert flags(left) == 0x100 and flags(right) == 0x101
        assert 'armed' in cli('macros', 'arm', macro_id, left['id'], '56')
        assert flags(left) == 0x101 and flags(right) == 0x101

        send(1, 2)
        # A sibling shares the hidraw descriptor and the feature index.
        time.sleep(0.25)
        assert event_node() is None, 'a sibling slot started the macro'
        send(0, 2)

        send(1)
        node = until(event_node, 'receiver macro keyboard')
        output = os.open(node, os.O_RDONLY | os.O_NONBLOCK)
        cleanup.callback(os.close, output)
        assert read_events(output, 2) == pair(KEY_LEFTCTRL, True)

        def lock_receiver():
            try:
                fcntl.flock(control, fcntl.LOCK_EX | fcntl.LOCK_NB)
                return True
            except BlockingIOError:
                return False

        until(lock_receiver, 'receiver command reservation')
        try:
            send(0)
            assert read_events(output, 2, timeout=0.5) == pair(KEY_LEFTCTRL, False)
            send(1)
            time.sleep(0.15)
            send(0)
            assert not select.select([output], [], [], 1.3)[0], 'unverified press played'
            assert request('ServiceInfo')['Ok']['ServiceInfo']['macro_active'], 'busy receiver disarmed'
        finally:
            fcntl.flock(control, fcntl.LOCK_UN)
        assert not select.select([output], [], [], 0.25)[0], 'released press played after unlock'

        until(lock_receiver, 'receiver command reservation for a held press')
        try:
            send(1)
            assert not select.select([output], [], [], 0.3)[0], 'unverified held press played'
        finally:
            fcntl.flock(control, fcntl.LOCK_UN)
        assert read_events(output, 2) == pair(KEY_LEFTCTRL, True)

        # The receiver and slot number stay the same. Change only the stable
        # identity and keep the replacement's flags equal to the diverted state.
        send(3)
        assert read_events(output, 2) == pair(KEY_LEFTCTRL, False)
        until(lambda: snapshot()['button_restore_pending'], 'pending receiver restoration')
        assert 'Err' in request('CancelMacro')
        replacement = slots()[1]
        assert replacement['hidpp']['identity'] != left['hidpp']['identity']
        assert replacement['hid_path'] == left['hid_path']
        assert flags(replacement) == 0x101 and flags(right) == 0x101

        # A stale unit in slot 1 must not block a verified button in slot 2.
        send(6)
        assert flags(right) == 0x100
        sibling_macro = save(81, 'WhileHeld', [{'KeyDown': KEY_A}, {'Delay': 10000}])
        assert 'armed' in cli('macros', 'arm', sibling_macro, right['id'], '56')
        assert snapshot()['button_macros'][0]['device_id'] == right['id']
        assert snapshot()['button_restore_pending']
        assert flags(right) == 0x101 and flags(replacement) == 0x101
        send(1, 2)
        assert read_events(output, 2) == pair(KEY_A, True)
        # Deleting the first macro must not stop another macro or mutate
        # the replacement's flags while restoration of the first is blocked.
        assert 'Err' in request('DeleteMacro', {'id': macro_id})
        assert snapshot()['button_macros'][0]['macro_id'] == sibling_macro
        assert not select.select([output], [], [], 0.1)[0]
        send(0, 2)
        assert read_events(output, 2) == pair(KEY_A, False)
        assert 'key cleanup completed' in cli('macros', 'stop')
        assert flags(right) == 0x100 and snapshot()['button_restore_pending']
        assert 'armed' in cli('macros', 'arm', sibling_macro, right['id'], '56')

        send(5)
        assert 'Err' in request('CancelMacro')
        assert not snapshot().get('button_macros') and snapshot()['button_restore_pending']
        assert flags(right) == 0x101

        # Restart tries both records in the same boot. Slot 1 is still a
        # replacement, while the first retry of slot 2 is refused by the fixture.
        daemon.kill()
        daemon.wait(timeout=4)
        until(lambda: not node.exists(), 'receiver macro keyboard removal')
        daemon = start(cleanup, [APP, 'daemon', '--state-dir', str(STATE)], **AS_USER)

        def ready_after_restart(*, pending=True):
            try:
                value = snapshot()
                return not pending or value['button_restore_pending']
            except (ConnectionRefusedError, FileNotFoundError):
                return False

        until(ready_after_restart, 'both recovery records after service restart')
        current = slots()
        assert flags(current[1]) == 0x101 and flags(current[2]) == 0x101
        # The second retry of slot 2 succeeds even though slot 1 still errors.
        assert 'Err' in request('CancelMacro')
        assert flags(current[2]) == 0x100 and flags(current[1]) == 0x101
        assert snapshot()['button_restore_pending']

        send(4)
        assert slots()[1]['id'] == left['id']
        assert 'key cleanup completed' in cli('macros', 'stop')
        assert flags(left) == 0x100 and flags(right) == 0x100
        assert not snapshot()['button_restore_pending']
        assert emulator.poll() is None, 'fixture rejected a write to the wrong unit'

        # A saved slot identity must work on a fresh daemon before any
        # consumer probes or populates its receiver endpoint registry.
        profile = new_button_profile('Receiver bindings', {
            left['id']: {'86': macro_id}, right['id']: {'86': sibling_macro},
        })
        save_button_profile(profile)
        assert 'Ok' in request('SelectProfile', {'id': profile['id']})
        expected = {left['id'], right['id']}

        def armed_slots():
            return {binding['device_id'] for binding in snapshot().get('button_macros', [])}

        until(lambda: armed_slots() == expected, 'both saved receiver bindings')
        daemon.kill()
        daemon.wait(timeout=4)
        if PROTOCOL >= 26:
            send(10)  # Slow each background discovery command by 40 ms.
        daemon = start(cleanup, [APP, 'daemon', '--state-dir', str(STATE)], **AS_USER)
        until(lambda: ready_after_restart(pending=False), 'receiver service after restart')
        until(lambda: armed_slots() == expected, 'rearm both saved slot identities without a probe')
        if PROTOCOL >= 26:
            send(11)
        send(3)
        until(lambda: armed_slots() == {right['id']}, 'sibling remains armed after a slot replacement')
        assert flags(slots()[1]) == 0x101, 'replacement was changed'
        send(4)
        until(lambda: armed_slots() == expected, 'rearm the original slot after it returns')
        assert 'Ok' in request('CancelMacro')
        assert flags(left) == flags(right) == 0x100
        assert 'Ok' in request('DeleteProfile', {'id': profile['id']})
        assert 'Message' in request('Shutdown')['Ok']
        assert daemon.wait(timeout=4) == 0


def test_busy_button_recovery():
    with ExitStack() as cleanup:
        _, busy_path = start_emulator(cleanup, '--macro-service', serial='recovery-first')
        _, ready_path = start_emulator(cleanup, '--macro-service', serial='recovery-second')
        paths = (busy_path, ready_path)
        handles = []
        for path in paths:
            handle = os.open(path, os.O_RDWR | os.O_NONBLOCK)
            cleanup.callback(os.close, handle)
            handles.append(handle)
        daemon = start(cleanup, [APP, 'daemon', '--state-dir', str(STATE)], **AS_USER)
        until(lambda: (STATE / 'service.sock').exists() and daemon.poll() is None,
              'busy button recovery daemon')

        def snapshot():
            return request('Snapshot')['Ok']['Snapshot']

        devices = {device['hid_path']: device['id'] for device in snapshot()['devices']}
        first, second = [devices[str(path)] for path in paths]
        assert first < second, 'the busy record must be attempted first'
        macro = save(82, 'Once', [{'KeyDown': KEY_A}, {'KeyUp': KEY_A}])

        def flags(device_id):
            report = request('AssignmentReporting', {'device_id': device_id, 'control_id': 0x56,
                                                      'connection_epoch': 1, 'change': None})
            return report['Ok']['AssignmentReporting']['mapping']['reporting']['flags']

        def leave_pending(device_id, handle, action):
            assert 'armed' in cli('macros', 'arm', macro, device_id, '56')
            frame = bytes((0x11, 0xff, 0x7e, 0x0c, action)).ljust(20, b'\0')
            assert os.write(handle, frame) == len(frame)
            assert 'Err' in request('CancelMacro')
            assert not snapshot().get('button_macros') and snapshot()['button_restore_pending']

        leave_pending(first, handles[0], 5)
        assert flags(first) == 0x101
        leave_pending(second, handles[1], 7)
        assert flags(second) == 0x101

        fcntl.flock(handles[0], fcntl.LOCK_EX | fcntl.LOCK_NB)
        try:
            assert 'Err' in request('CancelMacro', timeout=7)
            assert snapshot()['button_restore_pending']
        finally:
            fcntl.flock(handles[0], fcntl.LOCK_UN)

        # The ready record must already be cleared. Arming and stopping it
        # independently must still leave the first record pending.
        assert flags(first) == 0x101 and flags(second) == 0x100
        assert 'armed' in cli('macros', 'arm', macro, second, '56')
        assert 'key cleanup completed' in cli('macros', 'stop')
        assert flags(first) == 0x101 and flags(second) == 0x100
        assert 'Err' in request('CancelMacro')
        assert 'key cleanup completed' in cli('macros', 'stop')
        assert flags(first) == 0x100
        assert not snapshot()['button_restore_pending']
        assert 'Message' in request('Shutdown')['Ok']
        assert daemon.wait(timeout=4) == 0


def new_button_profile(name, bindings=None):
    return dict(id=str(uuid.uuid4()), schema_version=9, name=name, application=None,
                persistent=False, revision=0, devices={}, bindings={},
                follow_button_macros=bool(bindings), button_macros=bindings or {})


def save_button_profile(profile):
    result = request('SaveProfile', {'profile': profile, 'expected_revision': profile['revision']})
    saved = next(row for row in result['Ok']['Snapshot']['profiles'] if row['id'] == profile['id'])
    profile.update(saved)


def test_profile_button_macros():
    with ExitStack() as cleanup:
        first_emulator, first_path = start_emulator(cleanup, '--macro-service', serial='profile-first')
        _, second_path = start_emulator(cleanup, '--macro-service', serial='profile-second')
        handles = []
        for path in (first_path, second_path):
            handle = os.open(path, os.O_RDWR | os.O_NONBLOCK)
            cleanup.callback(os.close, handle)
            handles.append(handle)
        daemon = start(cleanup, [APP, 'daemon', '--state-dir', str(STATE)], **AS_USER)
        until(lambda: (STATE / 'service.sock').exists() and daemon.poll() is None,
              'profile button macro daemon')

        def snapshot():
            return request('Snapshot')['Ok']['Snapshot']

        def armed():
            return {(entry['device_id'], entry['control_id'], entry['macro_id'])
                    for entry in snapshot().get('button_macros', [])}

        def send(index, action):
            frame = bytes((0x11, 0xff, 0x7e, 0x0c, action)).ljust(20, b'\0')
            assert os.write(handles[index], frame) == len(frame)

        def press(index, down, control=0x56):
            send(index, int(down) if control == 0x56 else 8 + int(down))

        def flags(device_id, control=0x56):
            reply = request('AssignmentReporting', {'device_id': device_id, 'control_id': control,
                                                    'connection_epoch': 1, 'change': None})
            return reply['Ok']['AssignmentReporting']['mapping']['reporting']['flags']

        devices = {device['hid_path']: device['id'] for device in snapshot()['devices']}
        first, second = [devices[str(path)] for path in (first_path, second_path)]
        held = save(91, 'WhileHeld', [{'KeyDown': KEY_LEFTCTRL}, {'Delay': 10000}])
        toggle = save(92, 'Toggle', [{'KeyDown': KEY_A}, {'Delay': 10000}])
        active = new_button_profile('Saved button macros', {first: {'83': toggle, '86': held}, second: {'86': toggle}})
        inactive = new_button_profile('No button macros')
        save_button_profile(active)
        save_button_profile(inactive)
        assert not armed(), 'saving a background profile armed its buttons'
        assert 'Ok' in request('SelectProfile', {'id': active['id']})
        expected = {(first, 0x53, toggle), (first, 0x56, held), (second, 0x56, toggle)}
        until(lambda: (first, 0x53, toggle) in armed(), 'first saved button')
        press(0, True, 0x53)
        node = until(event_node, 'profile macro keyboard')
        output = os.open(node, os.O_RDONLY | os.O_NONBLOCK)
        cleanup.callback(os.close, output)
        assert read_events(output, 2) == pair(KEY_A, True)
        until(lambda: armed() == expected, 'remaining buttons arm while the first toggle runs')
        press(0, False, 0x53)
        press(0, True, 0x53)
        assert read_events(output, 2) == pair(KEY_A, False)
        press(0, False, 0x53)

        press(1, True)
        assert read_events(output, 2) == pair(KEY_A, True)
        press(1, False)
        press(0, True, 0x53)
        press(0, False, 0x53)
        assert not select.select([output], [], [], 0.3)[0], 'the same macro on another trigger stopped the toggle'
        press(1, True)
        assert read_events(output, 2) == pair(KEY_A, False)
        press(1, False)
        press(0, True, 0x53)
        assert read_events(output, 2) == pair(KEY_A, True)
        press(0, False, 0x53)
        press(0, True, 0x53)
        assert read_events(output, 2) == pair(KEY_A, False)
        press(0, False, 0x53)
        press(0, True)
        assert read_events(output, 2) == pair(KEY_LEFTCTRL, True)

        send(0, 7)  # Reject exactly one restoration on the outgoing device.
        assert 'Ok' in request('SetPersistentProfile', {'id': inactive['id']})
        assert read_events(output, 2) == pair(KEY_LEFTCTRL, False)
        until(lambda: snapshot()['button_restore_pending'], 'outgoing restoration is pending')
        until(lambda: not armed() and flags(first) == flags(second) == 0x100 and flags(first, 0x53) == 0,
              'automatically retry the old profile even while another profile is active')
        press(0, False)
        assert 'Ok' in request('SelectProfile', {'id': active['id']})
        until(lambda: armed() == expected, 'return to the saved bindings')
        active['name'] = 'Renamed saved button macros'
        save_button_profile(active)
        assert 'Ok' in request('CancelMacro')
        assert not armed() and flags(first) == flags(second) == 0x100 and flags(first, 0x53) == 0
        time.sleep(0.65)
        assert not armed(), 'explicit Stop rearmed the same profile revision'
        active['follow_button_macros'] = False
        save_button_profile(active)
        time.sleep(0.35)
        assert not armed(), 'an opted-out profile armed its bindings'
        active['follow_button_macros'] = True
        save_button_profile(active)
        until(lambda: armed() == expected, 'saved opt-in rearms the buttons')
        first_emulator.terminate()
        first_emulator.wait(timeout=3)
        until(lambda: armed() == {(second, 0x56, toggle)}, 'other device stays armed after disconnect')
        press(1, True)
        assert read_events(output, 2) == pair(KEY_A, True)
        assert 'Message' in request('Shutdown')['Ok']
        assert read_events(output, 2) == pair(KEY_A, False)
        assert daemon.wait(timeout=4) == 0


def start_x11_focus(cleanup):
    server = start(cleanup, ['/usr/bin/Xvfb', ':77', '-screen', '0', '640x480x24',
                             '-ac', '-nolisten', 'tcp', '-fp', '/usr/share/fonts/misc'])

    def listening():
        assert server.poll() is None, server.returncode
        return Path('/tmp/.X11-unix/X77').is_socket()

    until(listening, 'private Xvfb socket')
    return dict(AS_USER, env=dict(AS_USER['env'], DISPLAY=':77')), b'READY\n'


def start_kwin_focus(cleanup):
    runtime = Path('/run/hidpp-kwin')
    runtime.mkdir(mode=0o700)
    os.chown(runtime, USER, USER)
    Path('/dev/shm').mkdir(mode=0o1777, exist_ok=True)
    Path('/dev/shm').chmod(0o1777)
    env = dict(AS_USER['env'], XDG_RUNTIME_DIR=str(runtime), XDG_SESSION_TYPE='wayland',
               WAYLAND_DISPLAY='hidpp-kwin', QT_QPA_PLATFORM='wayland', LIBGL_ALWAYS_SOFTWARE='1',
               QT_FORCE_STDERR_LOGGING='1', XDG_DATA_DIRS='/usr/share',
               XKB_CONFIG_ROOT='/usr/share/X11/xkb')
    session = dict(AS_USER, env=env)
    bus = start(cleanup, ['/usr/bin/dbus-daemon', '--session', '--nofork', '--print-address=1',
                          f'--address=unix:path={runtime / "bus"}'],
                stdout=subprocess.PIPE, **session)
    assert select.select([bus.stdout], [], [], 4)[0]
    address = bus.stdout.readline().decode().strip()
    assert address.startswith('unix:'), address
    env['DBUS_SESSION_BUS_ADDRESS'] = address
    config = Path('/home/qa/.config')
    config.mkdir()
    os.chown(config, USER, USER)
    (config / 'kwinrc').write_text('[Windows]\nFocusStealingPreventionLevel=0\n')
    server = start(cleanup, ['/usr/bin/kwin_wayland', '--virtual', '--no-lockscreen',
                             '--no-global-shortcuts', '--no-kactivities', '--socket', env['WAYLAND_DISPLAY']],
                   **session)

    def listening():
        assert server.poll() is None, server.returncode
        return ((runtime / env['WAYLAND_DISPLAY']).is_socket()
                and subprocess.run(['/usr/bin/qdbus6', 'org.kde.KWin', '/Scripting'],
                                   **session, capture_output=True).returncode == 0)

    until(listening, 'private KWin socket and focus scripting API')
    return session, b'WINDOW\n'


def test_application_focus_with_hidpp():
    with ExitStack() as cleanup:
        _, path = start_emulator(cleanup, '--macro-service', serial='foreground-linked')
        handle = os.open(path, os.O_RDWR | os.O_NONBLOCK)
        cleanup.callback(os.close, handle)
        Path('/tmp').chmod(0o1777)
        kwin = Path('/hidpp-kwin-profile').exists()
        session, ready = start_kwin_focus(cleanup) if kwin else start_x11_focus(cleanup)

        def show(name):
            app = start(cleanup, [f'/usr/bin/hidpp-focus-{name}'], **session,
                        stdin=subprocess.PIPE, stdout=subprocess.PIPE)
            assert select.select([app.stdout], [], [], 4)[0]
            assert app.stdout.readline() == ready, app.poll()
            return app

        show('other')
        daemon = start(cleanup, [APP, 'daemon', '--state-dir', str(STATE)], **session)
        until(lambda: (STATE / 'service.sock').exists() and daemon.poll() is None, 'foreground macro daemon')

        def snapshot():
            return request('Snapshot')['Ok']['Snapshot']

        def armed(expected_id):
            bindings = snapshot().get('button_macros', [])
            return len(bindings) == 1 and bindings[0]['macro_id'] == expected_id

        def mapping_is(target):
            reply = request('AssignmentReporting', {
                'device_id': device['id'], 'connection_epoch': 1, 'control_id': 0x53,
                'change': None,
            })
            reporting = reply['Ok']['AssignmentReporting']['mapping']['reporting']
            return reporting == {'control_id': 0x53, 'flags': 0, 'mapped_to': target}

        def press(down):
            frame = bytes((0x11, 0xff, 0x7e, 0x0c, int(down))).ljust(20, b'\0')
            assert os.write(handle, frame) == len(frame)

        device = next(row for row in snapshot()['devices'] if row['hid_path'] == str(path))
        held = save(93, 'WhileHeld', [{'KeyDown': KEY_LEFTCTRL}, {'Delay': 10000}])
        tap = save(94, 'Once', [{'KeyDown': KEY_A}, {'KeyUp': KEY_A}])
        desktop = new_button_profile('Foreground test desktop', {device['id']: {'86': held}})
        game = new_button_profile('Foreground test application', {device['id']: {'86': tap}})
        game['application'] = '/usr/bin/hidpp-focus-game'
        if PROTOCOL >= 24:
            game['schema_version'] = 11
            game['follow_button_mappings'] = True
            game['button_mappings'] = {device['id']: {'83': 0x56}}
        save_button_profile(desktop)
        save_button_profile(game)
        assert 'Ok' in request('SelectProfile', {'id': desktop['id']})
        until(lambda: snapshot()['application_detection'] == 'ready', 'local foreground detection')
        until(lambda: armed(held), 'desktop binding before app focus')
        if PROTOCOL >= 24:
            assert mapping_is(None)
        press(True)
        node = until(event_node, 'foreground macro output')
        output = os.open(node, os.O_RDONLY | os.O_NONBLOCK)
        cleanup.callback(os.close, output)
        assert read_events(output, 2) == pair(KEY_LEFTCTRL, True)
        show('game')
        until(lambda: snapshot().get('foreground_profile') == game['id'], 'saved app matched by the desktop session')
        assert read_events(output, 2) == pair(KEY_LEFTCTRL, False)
        until(lambda: armed(tap), 'foreground binding on the same HID button')
        if PROTOCOL >= 24:
            until(lambda: mapping_is(0x56), 'foreground native action on the other button')
        press(False)
        press(True)
        assert read_events(output, 4) == pair(KEY_A, True) + pair(KEY_A, False)
        press(False)
        if PROTOCOL >= 24:
            assert 'Ok' in request('SetPersistentProfile', {'id': desktop['id']})
            until(lambda: mapping_is(None), 'persistent override restores the native action')
            until(lambda: armed(held), 'persistent override restores the desktop macro')
            assert 'Ok' in request('SetPersistentProfile', {'id': None})
            until(lambda: mapping_is(0x56), 'foreground mapping returns after clearing the override')
            until(lambda: armed(tap), 'foreground macro returns after clearing the override')
        show('other')
        until(lambda: armed(held), 'desktop binding returns on unrelated foreground')
        if PROTOCOL >= 24:
            until(lambda: mapping_is(None), 'native action restores on unrelated foreground')
        assert 'Ok' in request('CancelMacro')
        assert 'Message' in request('Shutdown')['Ok']
        assert daemon.wait(timeout=4) == 0


def test_saved_native_mapping(args):
    control = 0x53
    map_to = 0x56
    profile = new_button_profile('Saved native mapping')
    profile['schema_version'] = 10
    profile['button_mappings'] = {args['device_id']: {str(control): map_to}}
    save_button_profile(profile)

    def reporting():
        reply = request('AssignmentReporting', {**args, 'control_id': control, 'change': None})
        return reply['Ok']['AssignmentReporting']['mapping']['reporting']

    command = {'device_id': args['device_id'], 'profile_id': profile['id'],
               'expected_revision': profile['revision']}
    default = {'control_id': control, 'flags': 0, 'mapped_to': None}
    assert reporting() == default, 'Saving the profile must leave the device alone'
    stale = request('ApplyButtonMappings', {**command, 'expected_revision': 0})
    assert stale['Err']['message'] == 'Item was changed elsewhere; reload before saving', stale
    assert reporting() == default

    def apply():
        result = request('ApplyButtonMappings', {**command, 'expected_revision': profile['revision']})
        applied = result['Ok']['Applied']
        assert applied['profile_id'] == profile['id'] and applied['revision'] == profile['revision']
        assert applied['report'] == {'device_id': args['device_id'],
                                     'applied': ['Button 0x0053 (readback verified)'],
                                     'unavailable': [], 'errors': []}, result

    apply()
    assert reporting() == {**default, 'mapped_to': map_to}
    profile['button_mappings'][args['device_id']][str(control)] = control
    save_button_profile(profile)
    assert reporting() == {**default, 'mapped_to': map_to}
    apply()
    assert reporting() == default


def test_follow_native_mapping(args, cleanup, daemon, fixture):
    control, native_target = 0x53, 0x56
    device = args['device_id']
    default = {'control_id': control, 'flags': 0, 'mapped_to': None}
    remapped = {**default, 'mapped_to': native_target}
    desk = new_button_profile('Native mapping fallback')
    game = new_button_profile('Native mapping active')
    desk['schema_version'] = game['schema_version'] = 11
    desk['button_mappings'] = {device: {str(control): control}}
    game['button_mappings'] = {device: {str(control): native_target}}
    game['follow_button_mappings'] = True
    save_button_profile(desk)
    save_button_profile(game)

    def select_profile(profile):
        assert 'Ok' in request('SelectProfile', {'id': profile['id']})

    def reporting():
        return request('AssignmentReporting', {**args, 'control_id': control,
                       'change': None})['Ok']['AssignmentReporting']['mapping']['reporting']

    def active():
        return request('ServiceInfo')['Ok']['ServiceInfo']['button_mapping_active']

    def manual_apply():
        return request('ApplyButtonMappings', {'profile_id': desk['id'], 'device_id': device,
                       'expected_revision': desk['revision']})

    def change_analytics(enabled):
        frame = bytes((0x11, 0xff, 0x7d, 0x0c, int(enabled))).ljust(20, b'\0')
        assert os.write(fixture, frame) == len(frame)

    assert reporting() == default
    select_profile(game)
    until(lambda: reporting() == remapped and active(), 'automatic native mapping')
    assert 'An active profile owns this button mapping' in manual_apply()['Err']['message']
    assert 'Err' in request('ShutdownIfIdle')

    select_profile(desk)
    until(lambda: reporting() == default and not active(), 'automatic default restoration')
    select_profile(game)
    until(lambda: reporting() == remapped and active(), 'automatic reapply')
    change_analytics(True)
    until(lambda: reporting() == {**remapped, 'flags': 0x100}, 'outside analytics change')
    select_profile(desk)
    until(lambda: not active(), 'drop reservation after outside change')
    assert reporting() == {**remapped, 'flags': 0x100}
    assert 'current mapping was kept' in str(request('Snapshot')['Ok']['Snapshot']['diagnostics'])
    change_analytics(False)
    until(lambda: reporting() == remapped, 'restore fixture flags')
    assert 'Applied' in manual_apply()['Ok']
    assert reporting() == default

    select_profile(game)
    until(lambda: reporting() == remapped and active(), 'saved recovery before daemon exit')
    def restart(daemon):
        daemon.kill()
        assert daemon.wait(timeout=4) < 0
        replacement = start(cleanup, [APP, 'daemon', '--state-dir', str(STATE)], **AS_USER)

        def replacement_ready():
            try:
                return replacement.poll() is None and 'Ok' in request('ServiceInfo')
            except OSError:
                return False

        until(replacement_ready, 'restarted mapping daemon')
        return replacement

    daemon = restart(daemon)
    select_profile(desk)
    until(lambda: reporting() == default and not active(), 'restore mapping from the previous daemon')

    select_profile(game)
    until(lambda: reporting() == remapped and active(), 'mapping active before competing write')
    # A separate client restores just the original target before the daemon dies.
    frame = bytes((0x11, 0xff, 7, 0x3c, 0, control, 0, 0, control)).ljust(20, b'\0')
    assert os.write(fixture, frame) == len(frame)
    until(lambda: reporting() == default, 'competing target-only reset')

    for _ in range(2):
        daemon = restart(daemon)
        until(lambda: not active(), 'release interrupted ownership')
        time.sleep(0.9)
        assert reporting() == default and not active(), 'Daemon restart replaced an outside mapping'
        assert 'Automatic updates are paused' in str(request('Snapshot')['Ok']['Snapshot']['diagnostics'])

    select_profile(desk)
    until(lambda: 'Automatic updates are paused' not in str(request('Snapshot')['Ok']['Snapshot']['diagnostics']),
          'leaving the profile releases the suppressed mapping')
    select_profile(game)
    until(lambda: reporting() == remapped and active(), 'activation after leaving the suppressed profile')
    select_profile(desk)
    until(lambda: reporting() == default and not active(), 'new activation restores its baseline')
    return daemon


def test_receiver_native_mappings():
    with ExitStack() as cleanup:
        emulator, path = start_emulator(cleanup, '--macro-receiver')
        handle = os.open(path, os.O_RDWR | os.O_NONBLOCK)
        cleanup.callback(os.close, handle)

        def start_daemon():
            daemon = start(cleanup, [APP, 'daemon', '--state-dir', str(STATE)], **AS_USER)

            def ready():
                try:
                    return daemon.poll() is None and 'Ok' in request('ServiceInfo')
                except OSError:
                    return False

            until(ready, 'native receiver mapping daemon')
            return daemon

        def switch(profile):
            assert 'Ok' in request('SelectProfile', {'id': profile['id']})

        def replace_slot(replaced):
            frame = bytes((0x11, 0xff, 0x7e, 0x0c, 3 if replaced else 4, 1)).ljust(20, b'\0')
            assert os.write(handle, frame) == len(frame)

        def slots():
            reply = request('ProbeDevice', {'device_id': parent['id']})
            return {row['device']['hidpp']['index']: row['device'] for row in reply['Ok']['HidppStates']}

        def target_is(device, target):
            result = request('AssignmentReporting', {
                'device_id': device['id'], 'control_id': 0x53, 'connection_epoch': 1, 'change': None,
            })
            if 'Err' in result:
                return False
            return result['Ok']['AssignmentReporting']['mapping']['reporting'] == {
                'control_id': 0x53, 'flags': 0, 'mapped_to': target,
            }

        def holds_mapping():
            return request('ServiceInfo')['Ok']['ServiceInfo']['button_mapping_active']

        daemon = start_daemon()
        devices = request('Snapshot')['Ok']['Snapshot']['devices']
        parent = next(device for device in devices if device['hid_path'] == str(path))
        observed = slots()
        first, sibling = observed[1], observed[2]
        assert first['id'] != sibling['id'] and first['hid_path'] == sibling['hid_path']
        assert target_is(first, None) and target_is(sibling, None)
        desk = new_button_profile('Receiver fallback')
        active = new_button_profile('Receiver automatic mapping')
        active['schema_version'] = 11
        active['follow_button_mappings'] = True
        active['button_mappings'] = {device['id']: {'83': 0x56} for device in (first, sibling)}
        save_button_profile(desk)
        save_button_profile(active)
        switch(active)

        # Start with the saved profile and an empty endpoint registry.
        assert 'Message' in request('Shutdown')['Ok']
        assert daemon.wait(timeout=4) == 0
        if PROTOCOL >= 26:
            assert os.write(handle, bytes((0x11, 0xff, 0x7e, 0x0c, 10)).ljust(20, b'\0')) == 20
            fcntl.flock(handle, fcntl.LOCK_EX | fcntl.LOCK_NB)
            try:
                daemon = start_daemon()
                until(lambda: any(
                    'Another HID++ command is using this interface' in diagnostic
                    for diagnostic in request('Snapshot')['Ok']['Snapshot']['diagnostics']
                ), 'cold profile discovery reports the occupied receiver')
                assert not holds_mapping()
            finally:
                fcntl.flock(handle, fcntl.LOCK_UN)
        else:
            daemon = start_daemon()
        until(lambda: all(target_is(device, 0x56) for device in (first, sibling)),
              'saved native targets on both receiver slots', timeout=6)
        assert holds_mapping()
        if PROTOCOL >= 26:
            assert os.write(handle, bytes((0x11, 0xff, 0x7e, 0x0c, 11)).ljust(20, b'\0')) == 20

        replace_slot(True)
        replacement = slots()[1]
        assert replacement['id'] != first['id'] and replacement['hid_path'] == first['hid_path']
        switch(desk)
        until(lambda: target_is(sibling, None), 'independent sibling restoration')
        assert target_is(replacement, 0x56) and holds_mapping()
        assert 'Err' in request('ShutdownIfIdle')

        daemon.kill()
        assert daemon.wait(timeout=4) < 0
        daemon = start_daemon()
        assert holds_mapping()
        current = slots()
        assert target_is(current[1], 0x56) and target_is(current[2], None)
        assert current[1]['id'] == replacement['id']

        replace_slot(False)
        until(lambda: not holds_mapping(), 'original unit restores without a new device probe', timeout=5)
        assert slots()[1]['id'] == first['id']
        assert target_is(first, None) and target_is(sibling, None)
        assert emulator.poll() is None
        assert 'Message' in request('Shutdown')['Ok']
        assert daemon.wait(timeout=4) == 0


def send_lighting_takeover(stream, state, device_id):
    os.seteuid(USER)
    try:
        stream.connect(str(state / 'service.sock'))
    finally:
        os.seteuid(0)
    msg = dict(client_version=BUILD, version=PROTOCOL, id=32767,
               deadline_monotonic_ns=time.monotonic_ns() + 26_000_000_000,
               request={'op': 'SetHostControl', 'data': {'device_id': device_id, 'enabled': True}})
    stream.sendall(json.dumps(msg).encode() + b'\n')


def check_lighting_reservation_after_service_loss(cleanup, emulator, daemon, endpoint, device_id):
    boot_id = Path('/proc/sys/kernel/random/boot_id').read_text().strip()
    record = UID_DIR / '.local/state/logilux/hidpp-lighting' / boot_id / f'{endpoint.name}-255.json'
    assert not record.exists(), 'A verified lighting change retained its software IDs'
    emulator.send_signal(signal.SIGSTOP)
    try:
        with socket.socket(socket.AF_UNIX) as stream:
            send_lighting_takeover(stream, STATE, device_id)
            until(record.is_file, 'lighting software IDs reserved before the command')
            daemon.kill()
            daemon.wait(timeout=3)
            assert record.is_file(), 'The interrupted service lost its lighting reservation'
    finally:
        emulator.send_signal(signal.SIGCONT)

    def ready(state):
        try:
            return request('ServiceInfo', timeout=0.5, state=state)['Ok']['ServiceInfo']
        except (FileNotFoundError, ConnectionRefusedError):
            return None

    alternate_state = STATE / 'other-service'
    other_environment = AS_USER | {'env': {**AS_USER['env'],
                                           'HOME': str(STATE / 'other-home'),
                                           'XDG_STATE_HOME': str(STATE / 'other-xdg-state')}}
    alternate = start(cleanup, [APP, 'daemon', '--state-dir', str(alternate_state)], **other_environment)
    until(lambda: ready(alternate_state), 'service with a different state directory')
    daemon = start(cleanup, [APP, 'daemon', '--state-dir', str(STATE)], **AS_USER)
    until(lambda: ready(STATE), 'replacement service socket')
    for state in (STATE, alternate_state):
        result = request('SetHostControl', {'device_id': device_id, 'enabled': True}, state=state)
        assert 'Reconnect the USB receiver' in result['Err']['message'], result
    assert 'Message' in request('Shutdown', state=alternate_state)['Ok']
    assert alternate.wait(timeout=4) == 0
    return daemon


def check_lighting_recovery_during_shutdown():
    with ExitStack() as cleanup:
        state = STATE / 'lighting-shutdown'

        def start_daemon():
            process = start(cleanup, [APP, 'daemon', '--state-dir', str(state)], **AS_USER)
            until(lambda: (state / 'service.sock').exists(), 'lighting shutdown service socket')
            assert 'ServiceInfo' in request('ServiceInfo', state=state)['Ok']
            return process

        daemon = start_daemon()
        pidfd = os.pidfd_open(daemon.pid)
        try:
            _, endpoint = start_emulator(
                cleanup, '--shutdown-on-mode-write', str(pidfd), pass_fds=(pidfd,),
            )
        finally:
            os.close(pidfd)
        observer = os.open(endpoint, os.O_RDONLY | os.O_NONBLOCK)
        cleanup.callback(os.close, observer)
        devices = request('Snapshot', state=state)['Ok']['Snapshot']['devices']
        device = next(device for device in devices if device['usb_id'] == '046d:c099')

        # The emulator sends SIGTERM before notifying this observer and before
        # returning from the still-unanswered mode write.
        with socket.socket(socket.AF_UNIX) as stream:
            stream.settimeout(8)
            send_lighting_takeover(stream, state, device['id'])

            def onboard_write_observed():
                data = receive(observer)
                return data[:5] == bytes((0x11, 0xff, 0x7c, 0, 2))

            until(onboard_write_observed, 'guest daemon signaled during an unanswered mode write')
            with stream.makefile('rb') as lines:
                reply = json.loads(lines.readline())
            assert reply['id'] == 32767, reply
            assert 'Previous control restored' in reply['result'].get('Err', {}).get('message', ''), reply

        assert daemon.wait(timeout=10) == 0
        assert not (state / 'service.sock').exists()
        daemon = start_daemon()
        reply = request('ProbeDevice', {'device_id': device['id']}, state=state)
        assert reply['Ok']['HidppStates'][0]['state']['onboard_mode'] == 1, reply
        assert 'Message' in request('Shutdown', state=state)['Ok']
        assert daemon.wait(timeout=4) == 0


def test_lighting_claim_after_account_change(restart_claim_listener):
    other = USER + 1
    other_home = Path('/home/second')
    other_state = Path('/second-state')
    for directory in (other_home, other_state):
        directory.mkdir(mode=0o700)
        os.chown(directory, other, other)
    with Path('/etc/passwd').open('a') as accounts:
        accounts.write(f'second:x:{other}:{other}:fixture:{other_home}:/bin/false\n')
    as_other = dict(user=other, group=other, extra_groups=[], env={
        'HOME': str(other_home), 'PATH': '/usr/bin:/bin',
    })

    def attached(path, state=STATE, uid=USER):
        entries = request('Snapshot', state=state, uid=uid)['Ok']['Snapshot']['devices']
        return next(device['id'] for device in entries if device['hid_path'] == str(path))

    def set_control(device, enabled, state=STATE, uid=USER):
        return request('SetHostControl', {'device_id': device, 'enabled': enabled},
                       state=state, uid=uid)

    def mode(device, state, uid):
        reply = request('ProbeDevice', {'device_id': device}, state=state, uid=uid)
        return reply['Ok']['HidppStates'][0]['state']['onboard_mode']

    result = subprocess.run(
        ['/usr/bin/python3', '-c', 'from pathlib import Path; Path("/run/logilux-hidpp-claims/foreign").touch()'],
        capture_output=True, **as_other,
    )
    assert result.returncode != 0 and b'PermissionError' in result.stderr, result.stderr

    with ExitStack() as cleanup:
        emulator, path = start_emulator(cleanup)
        second = start(cleanup, [APP, 'daemon', '--state-dir', str(other_state)], **as_other)
        until(lambda: (other_state / 'service.sock').exists(), 'second lighting owner')
        device = attached(path, other_state, other)
        inactive = set_control(device, True, other_state, other)
        assert 'Permission denied' in inactive['Err']['message'], inactive

        first = start(cleanup, [APP, 'daemon', '--state-dir', str(STATE)], **AS_USER)
        until(lambda: (STATE / 'service.sock').exists(), 'first lighting owner')
        device = attached(path)
        assert 'Ok' in set_control(device, True)
        assert 'Message' in request('Shutdown')['Ok']
        assert first.wait(timeout=4) == 0

        restart_claim_listener()
        os.chown(path, other, other)
        device = attached(path, other_state, other)
        original = mode(device, other_state, other)
        refused = set_control(device, False, other_state, other)
        assert 'Another Linux account owns' in refused['Err']['message'], refused
        assert mode(device, other_state, other) == original

        emulator.terminate()
        emulator.wait(timeout=3)
        until(lambda: not path.exists(), 'first lighting connection removed')
        _, replacement = start_emulator(cleanup)
        os.chown(replacement, other, other)
        device = attached(replacement, other_state, other)
        assert 'Ok' in set_control(device, True, other_state, other)
        assert 'Message' in request('Shutdown', state=other_state, uid=other)['Ok']
        assert second.wait(timeout=4) == 0


def main():
    with ExitStack() as claims:
        launch = start_claim_listener(claims)
        if launch is None:
            run_fixture(None)
            return
        worker = launch()

        def restart():
            nonlocal worker
            assert worker.poll() is None, 'HID++ claim listener stopped before restart'
            worker.terminate()
            worker.wait(timeout=3)
            worker = launch()

        run_fixture(restart)
        assert worker.poll() is None, 'HID++ claim listener stopped unexpectedly'


def run_fixture(restart_claim_listener):
    macro_service = Path('/hidpp-macro-service').exists()
    focus_guest = Path('/usr/bin/hidpp-focus-game').exists()
    kwin_guest = Path('/hidpp-kwin-profile').exists()
    if macro_service:
        prepare_uinput()
    else:
        prepare_user()
    assert hidraw() is None
    with ExitStack() as cleanup:
        emulator, path = start_emulator(cleanup)
        observer = os.open(path, os.O_RDONLY | os.O_NONBLOCK)
        cleanup.callback(os.close, observer)
        control = os.open(path, os.O_RDWR | os.O_NONBLOCK)
        cleanup.callback(os.close, control)
        # A long getCidReporting command asks about Back with software ID 0xC.
        command = bytes((0x11, 0xff, 7, 0x2c, 0, 0x53)).ljust(20, b'\0')
        assert os.write(control, command) == len(command)
        pressed = ((0x53,), (0x53, 0x56), (0x56,), ())
        expected = [bytes((0x11, 0xff, 7, 0, *[byte for key in keys for byte in (0, key)])).ljust(20, b'\0')
                    for keys in pressed]
        expected.append(bytes((0x11, 0xff, 7, 0x2c, 0, 0x53, 0, 0, 0x53)).ljust(20, b'\0'))
        for packet in expected:
            assert receive(control) == receive(observer) == packet

        daemon = start(cleanup, [APP, 'daemon', '--state-dir', str(STATE)], **AS_USER)
        until(lambda: (STATE / 'service.sock').exists(), 'Logilux service socket')
        info = request('ServiceInfo')['Ok']['ServiceInfo']
        assert (info['build_version'], info['protocol_version']) == (BUILD, PROTOCOL), info
        proc_status = Path(f'/proc/{daemon.pid}/status').read_text().splitlines()
        assert int(next(line.split()[2] for line in proc_status if line.startswith('Uid:'))) == USER
        devices = request('Snapshot')['Ok']['Snapshot']['devices']
        device = next(device for device in devices if device['usb_id'] == '046d:c099')
        args = {'device_id': device['id'], 'connection_epoch': 1}
        inventory = request('AssignmentControls', args)['Ok']['AssignmentControls']['inventory']
        assert [control['id'] for control in inventory['controls']] == [0x53, 0x56], inventory
        assert inventory['feature_version'] == 2, inventory
        reply = request('AssignmentReporting', {**args, 'control_id': 0x53, 'change': None})
        assert reply['Ok']['AssignmentReporting']['mapping']['reporting'] == {
            'control_id': 0x53, 'flags': 0, 'mapped_to': None,
        }, reply
        if PROTOCOL >= 23:
            test_saved_native_mapping(args)
        if PROTOCOL >= 24:
            daemon = test_follow_native_mapping(args, cleanup, daemon, control)
        for enabled, expected_mode in [(True, 2), (False, 1)]:
            reply = request('SetHostControl', {'device_id': device['id'], 'enabled': enabled})
            assert 'Ok' in reply, reply
            states = reply['Ok']['HidppStates']
            assert len(states) == 1 and states[0]['state']['onboard_mode'] == expected_mode, reply
        if PROTOCOL >= 26:
            daemon = check_lighting_reservation_after_service_loss(cleanup, emulator, daemon, path, device['id'])
        assert 'Message' in request('Shutdown')['Ok']
        assert daemon.wait(timeout=4) == 0

        rust = None
        rust_binary = Path('/usr/bin/hidpp-assignment-events')
        if rust_binary.is_file():
            result = subprocess.run([rust_binary, path, '--diversion'],
                                    capture_output=True, text=True, timeout=15, **AS_USER)
            assert result.returncode == 0, (result.stdout, result.stderr)
            assert result.stdout.splitlines() == ['diversion restore and conflict verified']
            rust = start(cleanup, [rust_binary, path], stdout=subprocess.PIPE, text=True, **AS_USER)
            wait_line(rust, 'ready')
            assert os.write(control, command) == len(command)
            wait_line(rust, 'edges verified')
            held_command = bytearray(command)
            held_command[5] = 0x56
            assert os.write(control, held_command) == len(held_command)
            wait_line(rust, 'held verified')

        # Open reports already consumed by the service stay unread on our own FDs.
        # Drain those copies before checking the kernel's disconnect notification.
        for handle in (control, observer):
            while select.select([handle], [], [], 0)[0]:
                assert os.read(handle, 64)
        emulator.terminate()
        emulator.wait(timeout=3)
        if rust is not None:
            wait_line(rust, 'disconnected')
            assert rust.wait(timeout=3) == 0
        for handle in (control, observer):
            poller = select.poll()
            poller.register(handle, select.POLLIN)
            ready = poller.poll(2000)
            assert ready and ready[0][1] & (select.POLLERR | select.POLLHUP), ready
        until(lambda: not path.exists(), 'hidraw node removal')
    if PROTOCOL >= 26:
        test_lighting_claim_after_account_change(restart_claim_listener)
        until(lambda: hidraw() is None, 'cross-account lighting fixture removal')
    if rust is not None:
        test_replacement(rust_binary)
        until(lambda: hidraw() is None, 'replacement hidraw node removal')
    if PROTOCOL >= 26:
        check_lighting_recovery_during_shutdown()
        until(lambda: hidraw() is None, 'lighting shutdown fixture removal')
    if macro_service:
        test_macro_service()
        until(lambda: hidraw() is None, 'direct macro fixture removal')
        test_receiver_macro_service()
        until(lambda: hidraw() is None, 'receiver fixture removal')
        if PROTOCOL >= 24:
            test_receiver_native_mappings()
            until(lambda: hidraw() is None, 'native receiver fixture removal')
        test_busy_button_recovery()
        test_profile_button_macros()
        if focus_guest:
            test_application_focus_with_hidpp()
    print(json.dumps({'build': BUILD, 'protocol': PROTOCOL, 'kernel': os.uname().release,
                      'daemon_uid': USER, 'readers': 2, 'identical_reports': len(expected),
                      'assignment_controls': 2,
                      'lighting_reservation_shared_after_restart': PROTOCOL >= 26,
                      'lighting_restored_during_shutdown': PROTOCOL >= 26,
                      'lighting_claim_isolated_after_account_change': PROTOCOL >= 26,
                      'lighting_claim_survived_listener_restart': PROTOCOL >= 26,
                      'saved_native_mapping': PROTOCOL >= 23,
                      'profile_native_mapping': PROTOCOL >= 24,
                      'profile_native_x11': PROTOCOL >= 24 and focus_guest and not kwin_guest,
                      'profile_native_kwin': PROTOCOL >= 24 and focus_guest and kwin_guest,
                      'interleaved_events': len(pressed), 'disconnect_cleanup': True,
                      'rust_button_events': len(pressed) + 1 if rust is not None else None,
                      'rust_held_cleanup': rust is not None,
                      'rust_diversion_restore': rust is not None,
                      'rust_replacement_refused': rust is not None,
                      'button_macro_service': macro_service,
                      'receiver_macro_service': macro_service,
                      'receiver_native_mappings': macro_service and PROTOCOL >= 24,
                      'busy_button_recovery': macro_service,
                      'profile_button_macros': macro_service,
                      'profile_button_x11': focus_guest and not kwin_guest,
                      'profile_button_kwin': focus_guest and kwin_guest}))


if __name__ == '__main__':
    main()
