"""Exercise the unprivileged script helper against isolated kernel evdev."""

import json
import os
from pathlib import Path
import subprocess

from macro_uinput_guest import (APP, AS_USER, BUILD, PROTOCOL, STATE, prepare_uinput,
                                 request, until, read_events, pair)


def device(name):
    matches = []
    for node in Path('/sys/class/input').glob('event*'):
        if (node / 'device/name').read_text().strip() == name:
            assert '/devices/virtual/input/' in str(node.resolve()), node
            path = Path('/dev/input') / node.name
            if path.exists():
                matches.append(path)
    assert len(matches) <= 1, matches
    return matches[0] if matches else None


def profile(num, name, script=None):
    value = dict(schema_version=13, id=f'00000000-0000-4000-8000-{num:012d}',
                 name=name, application=None, persistent=False, revision=0,
                 devices={}, bindings={})
    if script is not None:
        value['script'] = dict(source=script, enabled=False)
    return value


def save(value):
    result = request('SaveProfile', dict(profile=value, expected_revision=value['revision']))
    return next(row for row in result['Ok']['Snapshot']['profiles'] if row['id'] == value['id'])


def phase(expected):
    status = request('Snapshot')['Ok']['Snapshot'].get('script_status')
    return status if status and status['phase'] == expected else None


def main():
    prepare_uinput()
    keyboard_name = 'Logilux script keyboard'
    mouse_name = 'Logilux script mouse'
    assert device(keyboard_name) is None and device(mouse_name) is None
    source = '''
function OnEvent(event)
    if event == 'PROFILE_ACTIVATED' then
        PressKey('lctrl')
        PressAndReleaseKey(0x11d, 'a')
        PressMouseButton(1)
        PressAndReleaseMouseButton(3)
        MoveMouseRelative(-12, 8)
        MoveMouseWheel(-3)
    else
        ReleaseKey('lctrl')
        ReleaseMouseButton(1)
        OutputLogMessage('profile left')
    end
end
'''
    with subprocess.Popen([APP, 'daemon', '--state-dir', str(STATE)], **AS_USER) as daemon:
        keyboard_fd = mouse_fd = None
        try:
            until(lambda: (STATE / 'service.sock').exists(), 'service socket')
            info = request('ServiceInfo')['Ok']['ServiceInfo']
            assert (info['build_version'], info['protocol_version']) == (BUILD, PROTOCOL), info
            scripted = save(profile(1, 'Script', source))
            plain = save(profile(2, 'Plain'))
            assert 'Ok' in request('SelectProfile', {'id': scripted['id']})
            assert request('Snapshot')['Ok']['Snapshot'].get('script_status') is None
            assert device(keyboard_name) is None and device(mouse_name) is None
            scripted['script']['enabled'] = True
            scripted = save(scripted)
            keyboard = until(lambda: device(keyboard_name), 'script keyboard')
            keyboard_fd = os.open(keyboard, os.O_RDONLY | os.O_NONBLOCK)
            keyboard_reports = pair(29, True) + pair(97, True) + pair(30, True) + pair(30, False) + pair(97, False)
            assert read_events(keyboard_fd, len(keyboard_reports)) == keyboard_reports
            mouse = until(lambda: device(mouse_name), 'script mouse')
            mouse_fd = os.open(mouse, os.O_RDONLY | os.O_NONBLOCK)
            mouse_reports = pair(0x110, True) + pair(0x111, True) + pair(0x111, False)
            mouse_reports += [(2, 0, -12), (2, 1, 8), (0, 0, 0), (2, 8, -3), (0, 0, 0)]
            assert read_events(mouse_fd, len(mouse_reports)) == mouse_reports
            status = until(lambda: phase('active'), 'active script')
            assert status['profile_id'] == scripted['id'] and status['error'] is None, status
            assert 'Ok' in request('SelectProfile', {'id': plain['id']})
            status = until(lambda: phase('stopped'), 'stopped script')
            assert status['log'] == 'profile left' and status['error'] is None, status
            until(lambda: not keyboard.exists() and not mouse.exists(), 'both script devices retired')
            assert 'Ok' in request('Shutdown')
            assert daemon.wait(timeout=4) == 0
        finally:
            for fd in [keyboard_fd, mouse_fd]:
                if fd is not None:
                    os.close(fd)
            if daemon.poll() is None:
                daemon.kill()
    print(json.dumps(dict(build=BUILD, protocol=PROTOCOL, kernel=os.uname().release,
                          keyboard_reports=len(keyboard_reports), mouse_reports=len(mouse_reports),
                          daemon_uid=1000, saved_profile_activated=True, input_devices_retired=True)))


if __name__ == '__main__':
    main()
