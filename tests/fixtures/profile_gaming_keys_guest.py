"""Exercise saved Lua profiles and G/M keys through real guest hidraw and evdev."""

from contextlib import ExitStack
import fcntl
import json
import os
from pathlib import Path
import select
import subprocess
import time

from hidpp_claim_listener import start_claim_listener
from macro_uinput_guest import APP, AS_USER, BUILD, PROTOCOL, STATE, USER, prepare_uinput, request, until, read_events, pair
from profile_lua_input_guest import device, profile, save


def command(emulator, text):
    emulator.stdin.write(text + '\n')
    emulator.stdin.flush()
    assert select.select([emulator.stdout], [], [], 3)[0], text
    return emulator.stdout.readline().strip()


def routing(emulator):
    return tuple(map(int, command(emulator, 'state').split()))


def m_led(emulator):
    return tuple(map(int, command(emulator, 'mled').split()))


def find_hidraw(serial="logilux-gaming-key-fixture"):
    for node in Path('/sys/class/hidraw').glob('hidraw*'):
        if f'HID_UNIQ={serial}' in (node / 'device/uevent').read_text().splitlines():
            raw = Path('/dev') / node.name
            if raw.exists():
                return raw
    return None


def script_status():
    return request('Snapshot')['Ok']['Snapshot'].get('script_status') or {}


def start_daemon():
    daemon = subprocess.Popen([APP, 'daemon', '--state-dir', str(STATE)], **AS_USER)
    def serving():
        assert daemon.poll() is None, 'daemon exited before serving'
        try:
            info = request('ServiceInfo', timeout=1)['Ok']['ServiceInfo']
            return info['build_version'] == BUILD and info['protocol_version'] == PROTOCOL
        except OSError:
            return False
    until(serving, 'service socket', timeout=8)
    return daemon


def selectable_keyboard():
    return next(row['id'] for row in request('Snapshot')['Ok']['Snapshot']['devices']
                if row['model_id'] == 'g915')


def test_receiver(source):
    with subprocess.Popen(['/usr/bin/profile-gaming-keys-fixture', '--receiver'],
                          stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True) as emulator:
        daemon = None
        keyboard_fd = None
        try:
            raw = until(find_hidraw, 'emulated LIGHTSPEED receiver')
            os.chown(raw, USER, USER)
            os.chmod(raw, 0o600)
            daemon = start_daemon()
            parent = next(row for row in request('Snapshot')['Ok']['Snapshot']['devices']
                          if row['usb_id'] == '046d:c539')
            scripted = profile(3, 'Receiver gaming keys', source)
            scripted['script']['enabled'] = True
            scripted['script']['gaming_keyboard'] = f"{parent['id']}:hidpp:1:00000001000100020003"
            scripted = save(scripted)
            assert 'Ok' in request('SelectProfile', {'id': scripted['id']})
            until(lambda: script_status().get('gaming_keys_active'), 'paired gaming keyboard activation', timeout=8)
            assert routing(emulator) == (1, 1, 0)
            assert command(emulator, 'g 1') == 'ok'
            keyboard = until(lambda: device('Logilux script keyboard'), 'receiver script keyboard')
            keyboard_fd = os.open(keyboard, os.O_RDONLY | os.O_NONBLOCK)
            assert read_events(keyboard_fd, 2) == pair(29, True)
            # A busy receiver can delay identity checks but cannot retain held input.
            with raw.open('rb') as locked:
                fcntl.flock(locked, fcntl.LOCK_EX | fcntl.LOCK_NB)
                assert command(emulator, 'g 0') == 'ok'
                until(lambda: not keyboard.exists(), 'busy receiver retired held input', timeout=5)
            os.close(keyboard_fd)
            keyboard_fd = None
            until(lambda: script_status().get('gaming_keys_active'), 'busy receiver recovered', timeout=8)
            assert command(emulator, 'g 1') == 'ok'
            keyboard = until(lambda: device('Logilux script keyboard'), 'rearmed receiver keyboard')
            keyboard_fd = os.open(keyboard, os.O_RDONLY | os.O_NONBLOCK)
            assert read_events(keyboard_fd, 2) == pair(29, True)
            before_replace = routing(emulator)
            before_led = m_led(emulator)
            # The replacement slot reports input while already routed externally.
            # It must never be treated as the original keyboard or undiverted.
            assert command(emulator, 'replace') == 'ok'
            assert command(emulator, 'g 3') == 'ok'
            until(lambda: not keyboard.exists(), 'slot replacement retired held input', timeout=5)
            os.close(keyboard_fd)
            keyboard_fd = None
            until(lambda: bool(script_status().get('gaming_keys_error')), 'replacement rejection')
            assert routing(emulator) == before_replace
            assert m_led(emulator) == before_led
            assert 'G_PRESSED 2' not in script_status().get('log', '')
            plain = save(profile(4, 'Receiver plain'))
            assert 'Ok' in request('SelectProfile', {'id': plain['id']})
            assert routing(emulator) == before_replace
            assert command(emulator, 'original') == 'ok'
            until(lambda: routing(emulator) == (0, before_replace[1], before_replace[2] + 1),
                  'original keyboard routing restored after profile exit', timeout=8)
            assert 'Ok' in request('SelectProfile', {'id': scripted['id']})
            until(lambda: script_status().get('gaming_keys_active'), 'original paired keyboard rearmed', timeout=8)
            assert routing(emulator) == (1, before_replace[1] + 1, before_replace[2] + 1)
            assert 'Ok' in request('Shutdown')
            assert daemon.wait(timeout=5) == 0
            assert routing(emulator) == (0, before_replace[1] + 1, before_replace[2] + 2)
            print(json.dumps(dict(receiver_slot_replacement_rejected=True, original_slot_rearmed=True,
                                  replacement_routing_preserved=True, busy_receiver_released=True,
                                  original_restored_after_profile_exit=True)))
        finally:
            if keyboard_fd is not None:
                os.close(keyboard_fd)
            if daemon is not None and daemon.poll() is None:
                daemon.kill()
                daemon.wait(timeout=4)
            emulator.stdin.close()
            emulator.wait(timeout=4)


def main():
    prepare_uinput()
    source = '''
function OnEvent(event, arg, family)
    if event == 'PROFILE_ACTIVATED' or event == 'PROFILE_DEACTIVATED' then
        OutputLogMessage('%s\\n', event)
        if event == 'PROFILE_ACTIVATED' then
            assert(GetMKeyState() == 1 and GetMKeyState('mouse') == 1)
            SetMKeyState(3)
            SetMKeyState(2, 'mouse')
            assert(GetMKeyState() == 3 and GetMKeyState('mouse') == 2)
        end
    else
        if event == 'M_PRESSED' or event == 'M_RELEASED' then
            assert(GetMKeyState() == arg and GetMKeyState('mouse') == 2)
        end
        OutputLogMessage('%s %d %s\\n', event, arg, family)
        if event == 'G_PRESSED' and arg == 1 then PressKey('lctrl') end
        if event == 'G_RELEASED' and arg == 1 then ReleaseKey('lctrl') end
        if event == 'G_PRESSED' and arg == 2 then while true do end end
        if event == 'G_PRESSED' and arg == 3 then
            OutputLogMessage('delayed begin\\n')
            Sleep(700)
            OutputLogMessage('delayed end\\n')
        end
    end
end
'''
    with subprocess.Popen(['/usr/bin/profile-gaming-keys-fixture'], stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE, text=True) as emulator:
        daemon = None
        keyboard_fd = None
        try:
            raw = until(find_hidraw, 'emulated G915 hidraw node')
            os.chown(raw, USER, USER)
            os.chmod(raw, 0o600)
            daemon = start_daemon()
            scripted = profile(1, 'Gaming keys', source)
            scripted['script']['gaming_keyboard'] = selectable_keyboard()
            scripted = save(scripted)
            plain = save(profile(2, 'Plain'))
            assert 'Ok' in request('SelectProfile', {'id': scripted['id']})
            assert routing(emulator) == (0, 0, 0)
            scripted['script']['enabled'] = True
            scripted = save(scripted)
            until(lambda: script_status().get('gaming_keys_active'), 'G-key activation', timeout=8)
            assert routing(emulator) == (1, 1, 0)
            until(lambda: m_led(emulator) == (4, 1), 'activation selected M3 indicator')
            assert command(emulator, 'g 1') == 'ok'
            keyboard = until(lambda: device('Logilux script keyboard'), 'script output keyboard')
            keyboard_fd = os.open(keyboard, os.O_RDONLY | os.O_NONBLOCK)
            assert read_events(keyboard_fd, 2) == pair(29, True)
            assert command(emulator, 'g 1') == 'ok'  # unchanged state produces no duplicate
            assert command(emulator, 'm 2') == 'ok'
            assert command(emulator, 'g 0') == 'ok'
            assert read_events(keyboard_fd, 2) == pair(29, False)
            assert command(emulator, 'm 0') == 'ok'
            expected = ('PROFILE_ACTIVATED\nG_PRESSED 1 kb\nM_PRESSED 2 kb\n'
                        'G_RELEASED 1 kb\nM_RELEASED 2 kb\n')
            until(lambda: script_status().get('log') == expected, 'four numbered Lua callbacks')
            until(lambda: m_led(emulator) == (2, 2), 'physical M2 selected indicator')
            assert not script_status().get('gaming_keys_error'), script_status()
            # A failed command before journal reservation leaves the previously
            # acknowledged indicator intact. Selecting that bank again must
            # clear its stale error without another hardware write.
            journal_lock = (Path('/home/qa/.local/state/logilux/hidpp-lighting') /
                            Path('/proc/sys/kernel/random/boot_id').read_text().strip() /
                            f'{raw.name}.lock')
            with journal_lock.open('rb') as locked:
                fcntl.flock(locked, fcntl.LOCK_EX | fcntl.LOCK_NB)
                assert command(emulator, 'm 1') == 'ok'
                assert command(emulator, 'm 0') == 'ok'
                expected += 'M_PRESSED 1 kb\nM_RELEASED 1 kb\n'
                until(lambda: 'M-key indicator' in (script_status().get('gaming_keys_error') or ''), 'busy indicator journal')
                until(lambda: script_status().get('log') == expected, 'busy M1 callbacks')
                assert m_led(emulator) == (2, 2)
                assert command(emulator, 'm 2') == 'ok'
                assert command(emulator, 'm 0') == 'ok'
                expected += 'M_PRESSED 2 kb\nM_RELEASED 2 kb\n'
                until(lambda: script_status().get('log') == expected and not script_status().get('gaming_keys_error'),
                      'acknowledged bank cleared stale indicator error')
                assert m_led(emulator) == (2, 2), 'cached selection unexpectedly wrote the indicator'
            # The LED command can reach the keyboard without a reply. Do not retry
            # it automatically or retain the older acknowledgement after failure.
            assert command(emulator, 'lose mled') == 'ok'
            assert command(emulator, 'm 4') == 'ok'
            assert command(emulator, 'm 0') == 'ok'
            expected += 'M_PRESSED 3 kb\nM_RELEASED 3 kb\n'
            until(lambda: 'M-key indicator' in (script_status().get('gaming_keys_error') or ''), 'unconfirmed indicator')
            until(lambda: script_status().get('log') == expected, 'M3 callbacks after lost LED reply')
            assert m_led(emulator) == (4, 3)
            time.sleep(.5)
            assert m_led(emulator) == (4, 3), 'uncertain absolute indicator was retried'
            assert command(emulator, 'm 2') == 'ok'
            assert command(emulator, 'm 0') == 'ok'
            expected += 'M_PRESSED 2 kb\nM_RELEASED 2 kb\n'
            until(lambda: m_led(emulator) == (2, 4), 'explicit selection after uncertainty')
            previous_id, current_id = map(int, command(emulator, 'mled ids').split())
            assert previous_id != current_id, (previous_id, current_id)
            until(lambda: script_status().get('log') == expected and not script_status().get('gaming_keys_error'), 'indicator retry cleared error')
            assert 'Ok' in request('SelectProfile', {'id': plain['id']})
            until(lambda: routing(emulator) == (0, 1, 1), 'profile switch restored keyboard routing')
            until(lambda: script_status().get('phase') == 'stopped', 'script stopped')
            assert script_status()['log'] == expected + 'PROFILE_DEACTIVATED\n'
            until(lambda: not keyboard.exists(), 'script keyboard retired')
            os.close(keyboard_fd)
            keyboard_fd = None

            # Abrupt service termination leaves an on-device command to recover.
            assert 'Ok' in request('SelectProfile', {'id': scripted['id']})
            until(lambda: script_status().get('gaming_keys_active'), 'G-key reactivation')
            assert routing(emulator) == (1, 2, 1)
            assert command(emulator, 'g 1') == 'ok'
            keyboard = until(lambda: device('Logilux script keyboard'), 'reopened keyboard')
            keyboard_fd = os.open(keyboard, os.O_RDONLY | os.O_NONBLOCK)
            assert read_events(keyboard_fd, 2) == pair(29, True)
            daemon.kill()
            daemon.wait(timeout=4)
            until(lambda: not keyboard.exists(), 'abrupt daemon exit retired held input')
            os.close(keyboard_fd)
            keyboard_fd = None
            assert routing(emulator) == (1, 2, 1)
            daemon = start_daemon()
            until(lambda: script_status().get('gaming_keys_active'), 'G-key recovery and reactivation', timeout=8)
            assert routing(emulator) == (1, 3, 2)
            assert script_status()['log'] == 'PROFILE_ACTIVATED\n'
            assert 'Ok' in request('SelectProfile', {'id': plain['id']})
            until(lambda: routing(emulator) == (0, 3, 3), 'recovered keyboard release')

            # A setter that changes the emulator but loses its reply must be
            # tracked and released before the later retry enables a new session.
            assert command(emulator, 'lose enable') == 'ok'
            assert 'Ok' in request('SelectProfile', {'id': scripted['id']})
            until(lambda: routing(emulator) == (0, 4, 4), 'uncertain setter recovered', timeout=8)
            assert not script_status().get('gaming_keys_active')
            until(lambda: script_status().get('gaming_keys_active'), 'recovered routing retried', timeout=8)
            assert routing(emulator) == (1, 5, 4)

            # A stalled hardware callback must retire input and release routing.
            assert command(emulator, 'g 1') == 'ok'
            keyboard = until(lambda: device('Logilux script keyboard'), 'keyboard before callback timeout')
            keyboard_fd = os.open(keyboard, os.O_RDONLY | os.O_NONBLOCK)
            assert read_events(keyboard_fd, 2) == pair(29, True)
            assert command(emulator, 'g 3') == 'ok'
            until(lambda: script_status().get('phase') == 'failed', 'gaming callback timed out', timeout=8)
            assert 'time limit' in script_status()['error'], script_status()
            until(lambda: routing(emulator) == (0, 5, 5), 'routing restored after callback timeout')
            until(lambda: not keyboard.exists(), 'held input retired after callback timeout')
            os.close(keyboard_fd)
            keyboard_fd = None
            assert 'Ok' in request('SelectProfile', {'id': plain['id']})
            assert 'Ok' in request('SelectProfile', {'id': scripted['id']})
            until(lambda: script_status().get('gaming_keys_active'), 'G-key reactivation after timeout', timeout=8)
            assert routing(emulator) == (1, 6, 5)

            # A second callback must wait for the first EventFinished reply.
            assert command(emulator, 'g 4') == 'ok'
            delayed = 'PROFILE_ACTIVATED\nG_PRESSED 3 kb\ndelayed begin\n'
            until(lambda: script_status().get('log') == delayed, 'first callback in flight')
            assert command(emulator, 'm 2') == 'ok'
            assert command(emulator, 'm 0') == 'ok'
            assert command(emulator, 'g 0') == 'ok'
            assert script_status().get('log') == delayed
            delayed += 'delayed end\nM_PRESSED 2 kb\nM_RELEASED 2 kb\nG_RELEASED 3 kb\n'
            until(lambda: script_status().get('log') == delayed, 'queued callbacks completed in order')

            # Keep one callback in flight and hold a real virtual key. Exactly
            # 64 subsequent edges fit; the 65th must stop the helper and release
            # its input rather than silently dropping a release.
            assert command(emulator, 'g 1') == 'ok'
            keyboard = until(lambda: device('Logilux script keyboard'), 'keyboard before callback overflow')
            keyboard_fd = os.open(keyboard, os.O_RDONLY | os.O_NONBLOCK)
            assert read_events(keyboard_fd, 2) == pair(29, True)
            assert command(emulator, 'g 3') == 'ok'
            in_flight = delayed + 'G_PRESSED 1 kb\nG_PRESSED 2 kb\n'
            until(lambda: script_status().get('log') == in_flight, 'overflow callback in flight')
            for i in range(64):
                assert command(emulator, f'm {1 if i % 2 == 0 else 0}') == 'ok'
                time.sleep(0.025)
            time.sleep(0.05)
            assert script_status().get('phase') == 'active'
            assert script_status().get('log') == in_flight
            assert command(emulator, 'm 1') == 'ok'
            until(lambda: script_status().get('phase') == 'failed', '65th queued event stopped helper', timeout=4)
            assert 'queue is full' in script_status()['error'], script_status()
            assert 'M_PRESSED 1 kb' not in script_status()['log']
            until(lambda: routing(emulator) == (0, 6, 6), 'routing restored after event overflow')
            until(lambda: not keyboard.exists(), 'held input retired after event overflow')
            os.close(keyboard_fd)
            keyboard_fd = None
            assert 'Ok' in request('SelectProfile', {'id': plain['id']})
            assert 'Ok' in request('SelectProfile', {'id': scripted['id']})
            until(lambda: script_status().get('gaming_keys_active'), 'G-key reactivation after overflow', timeout=8)
            assert routing(emulator) == (1, 7, 6)
            assert script_status()['log'] == 'PROFILE_ACTIVATED\n'
            assert 'Ok' in request('Shutdown')
            assert daemon.wait(timeout=5) == 0
            assert routing(emulator) == (0, 7, 7)
            print(json.dumps(dict(build=BUILD, protocol=PROTOCOL, kernel=os.uname().release,
                                  callback_edges=4, m_bank_family_state=True, m_indicator_acknowledgement_recovered=True, m_cached_bank_clears_error=True,
                                  repeated_state_suppressed=True, recovered_crash=True,
                                  lost_reply_restored=True, callback_timeout_restored=True, routing_restored_on_shutdown=True,
                                 single_flight_callbacks=True, queued_edges_before_overflow=64, overflow_released_input=True)))
        finally:
            if keyboard_fd is not None:
                os.close(keyboard_fd)
            if daemon is not None and daemon.poll() is None:
                daemon.kill()
                daemon.wait(timeout=4)
            emulator.stdin.close()
            emulator.wait(timeout=4)
    until(lambda: find_hidraw() is None, 'direct keyboard removed')
    test_receiver(source)


if __name__ == '__main__':
    with ExitStack() as cleanup:
        listener = start_claim_listener(cleanup)()
        main()
        assert listener.poll() is None, 'HID++ claim listener stopped unexpectedly'
