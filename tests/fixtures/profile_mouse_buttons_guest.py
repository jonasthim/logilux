"""Exercise simultaneous Lua keyboard and mouse subscriptions in a disposable guest."""

import fcntl
import json
import os
import subprocess

from macro_uinput_guest import BUILD, PROTOCOL, USER, prepare_uinput, request, until, read_events, pair
from profile_gaming_keys_guest import command, routing, find_hidraw, script_status, start_daemon
from profile_lua_input_guest import device, profile, save


def start_fixture(*args):
    return subprocess.Popen(['/usr/bin/profile-gaming-keys-fixture', *args],
                            stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)


def permit(serial):
    raw = until(lambda: find_hidraw(serial), f'emulated {serial}')
    os.chown(raw, USER, USER)
    os.chmod(raw, 0o600)
    return raw


def active():
    status = script_status()
    return status.get('gaming_keys_active') and status.get('mouse_buttons_active')


def test_mouse_receiver(source):
    with start_fixture('--mouse-receiver') as mouse:
        daemon = None
        keyboard_fd = None
        try:
            raw = permit('logilux-mouse-button-fixture')
            daemon = start_daemon()
            parent = next(row for row in request('Snapshot')['Ok']['Snapshot']['devices']
                          if row['usb_id'] == '046d:c539')
            scripted = profile(3, 'Receiver mouse events', source)
            scripted['script']['enabled'] = True
            scripted['script']['gaming_mouse'] = f"{parent['id']}:hidpp:1:00000001000100020003"
            scripted = save(scripted)
            assert 'Ok' in request('SelectProfile', {'id': scripted['id']})
            until(lambda: script_status().get('mouse_buttons_active'), 'paired mouse subscription active', timeout=8)
            assert routing(mouse) == (1, 1, 0)
            assert command(mouse, 'b 2') == 'ok'
            assert command(mouse, 'b 0') == 'ok'
            until(lambda: 'MOUSE_BUTTON_RELEASED 3 mouse' in script_status().get('log', ''), 'primary reporting enabled on receiver')
            assert command(mouse, 'b 1') == 'ok'
            output = until(lambda: device('Logilux script keyboard'), 'held output from paired mouse')
            keyboard_fd = os.open(output, os.O_RDONLY | os.O_NONBLOCK)
            assert read_events(keyboard_fd, 2) == pair(29, True)
            with raw.open('rb') as locked:
                fcntl.flock(locked, fcntl.LOCK_EX | fcntl.LOCK_NB)
                assert command(mouse, 'b 0') == 'ok'
                until(lambda: not output.exists(), 'busy receiver retired held mouse output', timeout=5)
            os.close(keyboard_fd)
            keyboard_fd = None
            until(lambda: script_status().get('mouse_buttons_active'), 'busy mouse recovered', timeout=8)
            assert command(mouse, 'b 2') == 'ok'
            assert command(mouse, 'b 0') == 'ok'
            until(lambda: 'MOUSE_BUTTON_RELEASED 3 mouse' in script_status().get('log', ''), 'primary reporting reenabled')
            assert command(mouse, 'b 1') == 'ok'
            output = until(lambda: device('Logilux script keyboard'), 'held output from rearmed mouse')
            keyboard_fd = os.open(output, os.O_RDONLY | os.O_NONBLOCK)
            assert read_events(keyboard_fd, 2) == pair(29, True)
            before_replace = routing(mouse)
            assert command(mouse, 'replace') == 'ok'
            assert command(mouse, 'b 3') == 'ok'
            until(lambda: not output.exists(), 'replacement stopped script-owned input', timeout=5)
            os.close(keyboard_fd)
            keyboard_fd = None
            until(lambda: bool(script_status().get('mouse_buttons_error')), 'paired replacement rejected')
            assert routing(mouse) == before_replace
            plain = save(profile(4, 'Receiver plain'))
            assert 'Ok' in request('SelectProfile', {'id': plain['id']})
            assert routing(mouse) == before_replace
            assert command(mouse, 'original') == 'ok'
            until(lambda: routing(mouse) == (0, before_replace[1], before_replace[2] + 1),
                  'original mouse restored after profile exit', timeout=8)
            assert 'Ok' in request('SelectProfile', {'id': scripted['id']})
            until(lambda: script_status().get('mouse_buttons_active'), 'original paired mouse rearmed', timeout=8)
            assert routing(mouse) == (1, before_replace[1] + 1, before_replace[2] + 1)
            assert 'Ok' in request('Shutdown')
            assert daemon.wait(timeout=5) == 0
            assert routing(mouse) == (0, before_replace[1] + 1, before_replace[2] + 2)
            print(json.dumps(dict(mouse_receiver_replacement_rejected=True,
                                  original_mouse_rearmed=True, replacement_spy_preserved=True,
                                  busy_receiver_released=True, original_restored_after_profile_exit=True)))
        finally:
            if keyboard_fd is not None:
                os.close(keyboard_fd)
            if daemon is not None and daemon.poll() is None:
                daemon.kill()
                daemon.wait(timeout=4)
            mouse.stdin.close()
            mouse.wait(timeout=4)


def main():
    prepare_uinput()
    source = '''
function OnEvent(event, arg, family)
    if arg then
        OutputLogMessage('%s %d %s\\n', event, arg, family)
    else
        OutputLogMessage('%s\\n', event)
    end
    if event == 'MOUSE_BUTTON_PRESSED' and arg == 3 then
        EnablePrimaryMouseButtonEvents(true)
    elseif event == 'MOUSE_BUTTON_PRESSED' and arg == 1 then
        PressKey('lctrl')
        EnablePrimaryMouseButtonEvents(false)
    elseif event == 'MOUSE_BUTTON_RELEASED' and arg == 1 then
        ReleaseKey('lctrl')
    elseif event == 'MOUSE_BUTTON_PRESSED' and arg == 4 then
        assert(IsMouseButtonPressed(4))
        assert(not IsMouseButtonPressed(1))
        OutputLogMessage('poll started\\n')
        while not IsMouseButtonPressed(1) do Sleep(5) end
        OutputLogMessage('primary down\\n')
        while IsMouseButtonPressed(1) do Sleep(5) end
        OutputLogMessage('primary up\\n')
        while IsMouseButtonPressed(4) do Sleep(5) end
        OutputLogMessage('poll finished\\n')
    end
end
'''
    with start_fixture() as keyboard, start_fixture('--mouse') as mouse:
        daemon = None
        keyboard_fd = None
        try:
            permit('logilux-gaming-key-fixture')
            permit('logilux-mouse-button-fixture')
            daemon = start_daemon()
            devices = request('Snapshot')['Ok']['Snapshot']['devices']
            scripted = profile(1, 'Script input devices', source)
            scripted['script']['gaming_keyboard'] = next(row['id'] for row in devices if row['usb_id'] == '046d:c33e')
            scripted['script']['gaming_mouse'] = next(row['id'] for row in devices if row['usb_id'] == '046d:c08b')
            scripted = save(scripted)
            plain = save(profile(2, 'Plain'))
            assert 'Ok' in request('SelectProfile', {'id': scripted['id']})
            assert routing(keyboard) == routing(mouse) == (0, 0, 0)
            scripted['script']['enabled'] = True
            scripted = save(scripted)
            until(active, 'both script subscriptions active', timeout=8)
            assert routing(keyboard) == routing(mouse) == (1, 1, 0)
            # Primary button is suppressed by default. Physical slot two
            # reports as Lua button three and enables later primary events.
            assert command(mouse, 'b 1') == 'ok'
            assert command(mouse, 'b 0') == 'ok'
            assert command(mouse, 'b 2') == 'ok'
            assert command(mouse, 'b 0') == 'ok'
            expected = 'PROFILE_ACTIVATED\nMOUSE_BUTTON_PRESSED 3 mouse\nMOUSE_BUTTON_RELEASED 3 mouse\n'
            until(lambda: script_status().get('log') == expected, 'right and suppressed primary callbacks')
            assert command(mouse, 'b 1') == 'ok'
            output = until(lambda: device('Logilux script keyboard'), 'mouse callback virtual keyboard')
            keyboard_fd = os.open(output, os.O_RDONLY | os.O_NONBLOCK)
            assert read_events(keyboard_fd, 2) == pair(29, True)
            assert command(mouse, 'b 0') == 'ok'
            assert read_events(keyboard_fd, 2) == pair(29, False)
            # The script disabled primary reporting while held. The matching
            # release must still be delivered; the next primary tap is ignored.
            assert command(mouse, 'b 1') == 'ok'
            assert command(mouse, 'b 0') == 'ok'
            assert command(mouse, 'b 4') == 'ok'
            assert command(mouse, 'b 4') == 'ok'
            assert command(mouse, 'b 0') == 'ok'
            assert command(mouse, 'b 400') == 'ok'
            assert command(mouse, 'b 0') == 'ok'
            expected += ('MOUSE_BUTTON_PRESSED 1 mouse\nMOUSE_BUTTON_RELEASED 1 mouse\n'
                         'MOUSE_BUTTON_PRESSED 2 mouse\nMOUSE_BUTTON_RELEASED 2 mouse\n'
                         'MOUSE_BUTTON_PRESSED 11 mouse\nMOUSE_BUTTON_RELEASED 11 mouse\n')
            until(lambda: script_status().get('log') == expected, 'primary, middle and extra button callbacks')
            assert command(keyboard, 'g 1') == 'ok'
            assert command(keyboard, 'g 0') == 'ok'
            expected += 'G_PRESSED 1 kb\nG_RELEASED 1 kb\n'
            until(lambda: script_status().get('log') == expected, 'keyboard callbacks alongside mouse')
            # State updates must reach the running callback without waiting for
            # its completion or turning on primary-button callbacks.
            assert command(mouse, 'b 8') == 'ok'
            expected += 'MOUSE_BUTTON_PRESSED 4 mouse\npoll started\n'
            until(lambda: script_status().get('log') == expected, 'running mouse-state query')
            assert command(mouse, 'b 9') == 'ok'
            expected += 'primary down\n'
            until(lambda: script_status().get('log') == expected, 'suppressed primary state pressed')
            assert command(mouse, 'b 8') == 'ok'
            expected += 'primary up\n'
            until(lambda: script_status().get('log') == expected, 'suppressed primary state released')
            assert command(mouse, 'b 0') == 'ok'
            expected += 'poll finished\nMOUSE_BUTTON_RELEASED 4 mouse\n'
            until(lambda: script_status().get('log') == expected, 'mouse state loop completed before release callback')
            assert script_status().get('error') is None
            assert 'Ok' in request('SelectProfile', {'id': plain['id']})
            until(lambda: routing(keyboard) == routing(mouse) == (0, 1, 1), 'both subscriptions restored on switch')
            until(lambda: not output.exists(), 'script-owned output retired')
            os.close(keyboard_fd)
            keyboard_fd = None
            assert 'Ok' in request('SelectProfile', {'id': scripted['id']})
            until(active, 'both script subscriptions rearmed', timeout=8)
            assert routing(keyboard) == routing(mouse) == (1, 2, 1)
            daemon.kill()
            daemon.wait(timeout=4)
            assert routing(keyboard) == routing(mouse) == (1, 2, 1)
            daemon = start_daemon()
            until(active, 'both subscriptions recovered after daemon restart', timeout=8)
            assert routing(keyboard) == routing(mouse) == (1, 3, 2)
            assert 'Ok' in request('SelectProfile', {'id': plain['id']})
            until(lambda: routing(keyboard) == routing(mouse) == (0, 3, 3), 'both recovered subscriptions released')
            # A missing mouse start reply cannot erase the keyboard's independent
            # reservation. Mouse cleanup and retry leave the keyboard listening.
            assert command(mouse, 'lose enable') == 'ok'
            assert 'Ok' in request('SelectProfile', {'id': scripted['id']})
            until(lambda: routing(mouse) == (0, 4, 4), 'uncertain mouse subscription restored', timeout=8)
            assert routing(keyboard) == (1, 4, 3)
            assert script_status().get('gaming_keys_active') and not script_status().get('mouse_buttons_active')
            until(active, 'mouse subscription recovered', timeout=8)
            assert routing(mouse) == (1, 5, 4)
            assert 'Ok' in request('Shutdown')
            assert daemon.wait(timeout=5) == 0
            assert routing(keyboard) == (0, 4, 4)
            assert routing(mouse) == (0, 5, 5)
            print(json.dumps(dict(build=BUILD, protocol=PROTOCOL, kernel=os.uname().release,
                                  callback_edges=12, primary_default_suppressed=True, primary_release_preserved=True,
                                  live_mouse_state_queries=True, suppressed_primary_state_visible=True,
                                  both_devices_recovered=True, independent_mouse_retry=True,
                                  both_subscriptions_stopped=True)))
        finally:
            if keyboard_fd is not None:
                os.close(keyboard_fd)
            if daemon is not None and daemon.poll() is None:
                daemon.kill()
                daemon.wait(timeout=4)
            for fixture in (keyboard, mouse):
                fixture.stdin.close()
                fixture.wait(timeout=4)
    until(lambda: find_hidraw('logilux-mouse-button-fixture') is None, 'direct mouse removed')
    test_mouse_receiver(source)


if __name__ == '__main__':
    main()
