"""Verify native HID++ button edges with the service's Wayland keyboard portal."""

from contextlib import ExitStack
import json
import os
from pathlib import Path
import select
import subprocess
import time

from hidpp_assignment_guest import new_button_profile, save_button_profile, start, start_emulator
from macro_uinput_guest import (
    APP, AS_USER, BUILD, PROTOCOL, STATE, KEY_LEFTCTRL, completed, event_node, pair,
    prepare_uinput, prepare_user, read_events, request, save, until,
)


def main():
    uinput = Path('/dev/uinput').exists()
    (prepare_uinput if uinput else prepare_user)()
    assert event_node() is None
    with ExitStack() as cleanup:
        portal = start(cleanup, [
            '/usr/bin/logilux-portal-fixture', '--ignored', '--exact',
            'input::keyboard_portal::receiver_guest::serve_portal', '--nocapture',
        ], stdin=subprocess.PIPE, stdout=subprocess.PIPE, bufsize=0, **AS_USER)

        def portal_line():
            assert select.select([portal.stdout], [], [], 4)[0], 'Portal fixture did not reply'
            line = portal.stdout.readline().strip()
            assert line or portal.poll() is None, portal.returncode
            return line

        address = None
        deadline = time.monotonic() + 4
        while time.monotonic() < deadline:
            line = portal_line()
            if line.startswith(b'PORTAL unix:'):
                address = line.removeprefix(b'PORTAL ').decode()
                break
        assert address is not None, 'Portal fixture did not start a private bus'

        def portal_command(command):
            portal.stdin.write(command + b'\n')
            portal.stdin.flush()
            return portal_line()

        def events():
            return json.loads(portal_command(b'keys'))

        _, path = start_emulator(cleanup, '--macro-service')
        receiver = os.open(path, os.O_RDWR | os.O_NONBLOCK)
        cleanup.callback(os.close, receiver)
        env = dict(AS_USER['env'], DBUS_SESSION_BUS_ADDRESS=address,
                   XDG_SESSION_TYPE='wayland', XDG_CURRENT_DESKTOP='KDE')
        daemon = start(cleanup, [APP, 'daemon', '--state-dir', str(STATE)], **dict(AS_USER, env=env))
        until(lambda: (STATE / 'service.sock').exists() and daemon.poll() is None, 'macro service')

        def snapshot():
            return request('Snapshot')['Ok']['Snapshot']

        device = next(device for device in snapshot()['devices'] if device['usb_id'] == '046d:c099')
        control = {'device_id': device['id'], 'control_id': 0x56}
        macro_id = save(90, 'WhileHeld', [{'Text': '€'}, {'Delay': 3000}, {'Text': 'x'}])

        def reporting(control_id=0x56):
            reply = request('AssignmentReporting', {**control, 'control_id': control_id,
                                                    'connection_epoch': 1, 'change': None})
            return reply['Ok']['AssignmentReporting']

        def flags(control_id=0x56):
            current = reporting(control_id)['mapping']['reporting']
            assert current['mapped_to'] == (None if control_id == 0x53 else 0x53), current
            return current['flags']

        def arm():
            return request('ArmButtonMacro', {**control, 'id': macro_id,
                'proof': {'observation': reporting()['mapping']['observation'], 'macro_revision': 1}})

        def press(down, control_id=0x56):
            action = int(down) if control_id == 0x56 else 8 + int(down)
            frame = bytes((0x11, 0xff, 0x7e, 0x0c, action)).ljust(20, b'\0')
            assert os.write(receiver, frame) == len(frame)

        def authorize():
            assert 'Snapshot' in request('AuthorizeMacroText')['Ok']

            def granted():
                state = snapshot()['macro_text_access']
                assert not isinstance(state, dict), state
                return state == 'ready'

            until(granted, 'keyboard permission')

        original = flags()
        assert original == 0x100
        assert 'Allow text playback' in arm()['Err']['message']
        assert flags() == original and events() == []
        authorize()
        assert 'Message' in arm()['Ok'] and flags() == 0x101
        euro = [[0x20ac, 1], [0x20ac, 0]]
        press(True)
        until(lambda: events() == euro, 'paired keys from the real hidraw trigger')
        press(False)
        completed('Macro stopped')
        assert events() == euro and flags() == 0x101

        press(True)
        until(lambda: events() == euro * 2, 'second held trigger')
        assert 'Snapshot' in request('RevokeMacroText')['Ok']
        assert flags() == original and not snapshot().get('button_macros')
        assert events() == euro * 2
        press(False)

        authorize()
        assert 'Message' in arm()['Ok']
        press(True)
        until(lambda: events() == euro * 3, 'trigger in the next keyboard session')
        assert portal_command(b'close') == b'closed'
        until(lambda: not snapshot().get('button_macros'), 'automatic restoration after Session.Closed')
        assert flags() == original and not snapshot().get('button_restore_pending')
        press(False)
        assert 'Allow text playback' in arm()['Err']['message']
        assert events() == euro * 3 and event_node() is None

        if uinput:
            authorize()
            raw_id = save(91, 'WhileHeld', [{'KeyDown': KEY_LEFTCTRL}, {'Delay': 15000}])
            profile = new_button_profile('Raw and text triggers', {device['id']: {'83': raw_id, '86': macro_id}})
            save_button_profile(profile)
            raw_original = flags(0x53)
            assert 'Snapshot' in request('SelectProfile', {'id': profile['id']})['Ok']

            def armed():
                return {binding['control_id'] for binding in snapshot().get('button_macros', [])}

            until(lambda: armed() == {0x53, 0x56}, 'both profile bindings')
            press(True, 0x53)
            node = until(event_node, 'raw macro keyboard')
            with open(node, 'rb', buffering=0) as keyboard:
                output = keyboard.fileno()
                assert read_events(output, 2) == pair(KEY_LEFTCTRL, True)
                assert 'Snapshot' in request('RevokeMacroText')['Ok']
                assert armed() == {0x53} and flags() == original
                assert flags(0x53) == (raw_original | 1)
                assert not select.select([output], [], [], 0.1)[0], 'Raw macro stopped when text permission ended'
                press(False, 0x53)
                assert read_events(output, 2) == pair(KEY_LEFTCTRL, False)
                completed('Macro stopped')
            authorize()
            until(lambda: armed() == {0x53, 0x56}, 'text profile binding rearmed after consent')
            assert 'Ok' in request('CancelMacro')
            assert flags() == original and flags(0x53) == raw_original

        assert 'Message' in request('Shutdown')['Ok']
        assert daemon.wait(timeout=4) == 0
        portal.stdin.write(b'quit\n')
        portal.stdin.flush()
        assert portal.wait(timeout=4) == 0
        print(json.dumps({'build': BUILD, 'protocol': PROTOCOL, 'receiver': '046d:c099',
                          'key_events': len(euro * 3), 'held_stopped': True,
                          'revocation_restored': True, 'portal_close_restored': True,
                          'uinput_present': uinput, 'raw_sibling_preserved': uinput}))


if __name__ == '__main__':
    main()
