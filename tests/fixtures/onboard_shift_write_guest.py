"""Run the flash replay as an unprivileged user in a disposable guest."""

import os
from pathlib import Path
import subprocess
from macro_uinput_guest import AS_USER, USER, prepare_user, until


def find_fixture():
    for node in Path('/sys/class/hidraw').glob('hidraw*'):
        fields = (node / 'device/uevent').read_text().splitlines()
        if 'HID_UNIQ=logilux-flash-qa-only' in fields:
            return Path('/dev') / node.name
    return None


prepare_user()
emulator = subprocess.Popen(['/usr/bin/onboard-shift-write-fixture'])
try:
    path = until(find_fixture, 'guest flash fixture')
    os.chown(path, USER, USER)
    os.chmod(path, 0o600)
    env = dict(AS_USER['env'], LOGILUX_FLASH_HIDRAW=str(path))
    process = subprocess.run(['/usr/bin/onboard-shift-write-test', '--ignored', '--exact',
                              'devices::onboard::write_probe::replay_through_guest_hidraw',
                              '--nocapture'], **dict(AS_USER, env=env), timeout=12,
                             stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    print(process.stdout, end='', flush=True)
    if process.returncode:
        raise SystemExit(process.returncode)
    receipt = 'Verified and restored through guest hidraw and the service with 109 write reports'
    if process.stdout.splitlines().count(receipt) != 1:
        raise RuntimeError('The test did not verify both flash transactions')
    if process.stdout.splitlines().count('Verified two onboard selections through guest hidraw without flash writes') != 1:
        raise RuntimeError('The test did not verify onboard profile selection')
    if process.stdout.splitlines().count('Verified and restored the enabled profile directory through guest hidraw') != 1:
        raise RuntimeError('The test did not verify directory enable and disable')
    if process.stdout.splitlines().count('Verified combined stored sensitivity and button edits through guest hidraw') != 1:
        raise RuntimeError('The test did not verify the combined profile write')
finally:
    emulator.terminate()
    emulator.wait(timeout=3)
    until(lambda: find_fixture() is None, 'guest flash fixture removal')
print(f'Unprivileged guest flash test passed on {os.uname().release}')
