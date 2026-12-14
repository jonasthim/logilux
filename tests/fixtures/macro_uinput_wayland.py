"""Verify native Wayland input delivery inside the disposable uinput guest."""

import json
import os
from pathlib import Path
import select
import subprocess
from contextlib import ExitStack

from macro_uinput_guest import (
    APP, AS_USER, BUILD, KEY_A, KEY_LEFTCTRL, PROTOCOL, STATE, USER,
    cli, completed, event_node, prepare_uinput, request, save, until,
)



def start(stack, name, args, **options):
    log = stack.enter_context(Path(f'/{name}.log').open('wb'))
    child = subprocess.Popen(args, stdout=log, stderr=log, **options)

    def stop():
        if child.poll() is None:
            child.terminate()
            try:
                child.wait(timeout=2)
            except subprocess.TimeoutExpired:
                child.kill()
                child.wait(timeout=2)

    stack.callback(stop)
    return child


def appeared(child, path):
    assert child.poll() is None, (child.args, child.returncode)
    return Path(path).exists()


def main():
    prepare_uinput()
    runtime = Path('/run/logilux-wayland')
    runtime.mkdir(mode=0o700)
    os.chown(runtime, USER, USER)
    assert event_node() is None
    try:
        with ExitStack() as stack:
            udev = start(stack, 'udev', ['/usr/lib/systemd/systemd-udevd', '--resolve-names=never'])
            until(lambda: appeared(udev, '/run/udev/control'), 'udev control socket')
            for subsystem in ('drm', 'input'):
                subprocess.run(['udevadm', 'trigger', '--action=add', f'--subsystem-match={subsystem}'], check=True, timeout=4)
            subprocess.run(['udevadm', 'settle', '--timeout=3'], check=True, timeout=4)
            seatd = start(stack, 'seatd', ['/usr/bin/seatd', '-g', 'qa', '-l', 'debug'], env={**os.environ, 'SEATD_VTBOUND': '0'})
            until(lambda: appeared(seatd, '/run/seatd.sock'), 'seatd socket')
            assert Path('/dev/dri/card0').exists(), list(Path('/dev/dri').glob('*'))
            env = {**AS_USER['env'], 'XDG_RUNTIME_DIR': str(runtime), 'WAYLAND_DISPLAY': 'logilux-qa',
                   'XKB_CONFIG_ROOT': '/usr/share/X11/xkb'}
            as_wayland_user = {**AS_USER, 'env': env}
            weston_paths = json.loads(Path('/weston-environment.json').read_text())
            weston = start(stack, 'weston', ['/usr/bin/weston', '--backend=drm', '--renderer=pixman',
                          '--shell=kiosk', '--socket=logilux-qa', '--continue-without-input', '--no-config', '--idle-time=0'],
                           **{**as_wayland_user, 'env': {**env, **weston_paths}})
            until(lambda: appeared(weston, runtime / 'logilux-qa'), 'Wayland socket')
            assert event_node() is None
            daemon = start(stack, 'daemon', [APP, 'daemon', '--state-dir', str(STATE)], **AS_USER)
            until(lambda: appeared(daemon, STATE / 'service.sock'), 'Logilux service socket')
            info = request('ServiceInfo')['Ok']['ServiceInfo']
            assert (info['build_version'], info['protocol_version']) == (BUILD, PROTOCOL)
            repeated = save(1, {'Count': 2}, [{'KeyDown': KEY_A}, {'Delay': 30}, {'KeyUp': KEY_A}])
            held = save(2, 'Toggle', [{'KeyDown': KEY_LEFTCTRL}, {'Delay': 15000}, {'KeyUp': KEY_LEFTCTRL}])
            with Path('/wayland-client.log').open('wb') as stderr, subprocess.Popen(
                ['/usr/bin/logilux-wayland-capture'], **as_wayland_user, stdout=subprocess.PIPE, stderr=stderr, bufsize=0,
            ) as client:
                def read_line():
                    assert select.select([client.stdout], [], [], 4)[0], 'No focused Wayland event'
                    return client.stdout.readline().decode().strip()

                try:
                    assert read_line() == 'WINDOW'
                    assert event_node() is None
                    cli('macros', 'run', repeated)
                    node = until(event_node, 'new virtual keyboard from Logilux')
                    letters = [read_line() for _ in range(4)]
                    assert letters == ['press 30', 'release 30'] * 2, letters
                    completed('2 cycles · 4 events')
                    cli('macros', 'run', held)
                    assert read_line() == 'press 29'
                    assert 'key cleanup completed' in cli('macros', 'stop')
                    assert read_line() == 'release 29'
                    assert client.wait(timeout=3) == 0
                finally:
                    if client.poll() is None:
                        client.kill()
            assert 'Message' in request('Shutdown')['Ok']
            assert daemon.wait(timeout=4) == 0
            until(lambda: not node.exists(), 'virtual keyboard removal')
            weston_log = Path('/weston.log')
            until(lambda: 'Logilux macro output: device removed' in weston_log.read_text(),
                  'Weston removing the virtual keyboard')
            assert 'Logilux macro output: device is a keyboard' in weston_log.read_text()
            print(json.dumps({'build': BUILD, 'protocol': PROTOCOL, 'kernel': os.uname().release,
                              'wayland_events': 6, 'discovered_keyboard': True, 'cleanup': True}))
    except Exception:
        for name in ('udev', 'seatd', 'weston', 'daemon', 'wayland-client'):
            log = Path(f'/{name}.log')
            if log.exists():
                print(name, log.read_text()[-7000:], flush=True)
        raise


if __name__ == '__main__':
    main()
