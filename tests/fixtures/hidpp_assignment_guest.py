"""Exercise the published assignment reads on the guest's emulated HID bus."""

from contextlib import ExitStack
import json
import os
from pathlib import Path
import select
import subprocess

from macro_uinput_guest import APP, AS_USER, BUILD, PROTOCOL, STATE, USER, prepare_user, request, until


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


def hidraw():
    for node in Path('/sys/class/hidraw').glob('hidraw*'):
        if 'HID_UNIQ=logilux-hidraw-fixture' in (node / 'device/uevent').read_text().splitlines():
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


def start_emulator(cleanup):
    emulator = start(cleanup, ['/usr/bin/hidpp-assignment-fixture'])
    path = until(hidraw, 'emulated hidraw device')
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


def main():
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
    if rust is not None:
        test_replacement(rust_binary)
        until(lambda: hidraw() is None, 'replacement hidraw node removal')
    print(json.dumps({'build': BUILD, 'protocol': PROTOCOL, 'kernel': os.uname().release,
                      'daemon_uid': USER, 'readers': 2, 'identical_reports': len(expected),
                      'assignment_controls': 2,
                      'interleaved_events': len(pressed), 'disconnect_cleanup': True,
                      'rust_button_events': len(pressed) + 1 if rust is not None else None,
                      'rust_held_cleanup': rust is not None,
                      'rust_diversion_restore': rust is not None,
                      'rust_replacement_refused': rust is not None}))


if __name__ == '__main__':
    main()
