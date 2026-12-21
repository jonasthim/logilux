"""Run the flash replay as an unprivileged user in a disposable guest."""

import os
from pathlib import Path
import subprocess
from macro_uinput_guest import AS_USER, USER, prepare_user, until


def find_fixture(require_node=False):
    for node in Path('/sys/class/hidraw').glob('hidraw*'):
        try:
            fields = (node / 'device/uevent').read_text().splitlines()
        except FileNotFoundError:
            continue
        path = Path('/dev') / node.name
        if 'HID_UNIQ=logilux-flash-qa-only' in fields and (not require_node or path.exists()):
            return path
    return None


def replay(product, test, receipts):
    args = ['/usr/bin/onboard-shift-write-fixture']
    if product != 'c09b':
        args.append(product)
    emulator = subprocess.Popen(args)
    try:
        path = until(lambda: find_fixture(require_node=True), 'guest flash fixture')
        os.chown(path, USER, USER)
        os.chmod(path, 0o600)
        env = dict(AS_USER['env'], LOGILUX_FLASH_HIDRAW=str(path), LOGILUX_FLASH_PRODUCT=product)
        process = subprocess.run(['/usr/bin/onboard-shift-write-test', '--ignored', '--exact',
                                  f'devices::onboard::write_probe::{test}', '--nocapture'],
                                 **dict(AS_USER, env=env), timeout=12,
                                 stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
        print(process.stdout, end='', flush=True)
        if process.returncode:
            raise SystemExit(process.returncode)
        for receipt in receipts:
            if process.stdout.splitlines().count(receipt) != 1:
                raise RuntimeError(f'Missing guest receipt: {receipt}')
    finally:
        emulator.terminate()
        emulator.wait(timeout=3)
        until(lambda: find_fixture() is None, 'guest flash fixture removal')
        Path('/tmp/logilux-flash-qa.sock').unlink(missing_ok=True)


prepare_user()
replay('c09b', 'replay_through_guest_hidraw', [
    'Verified and restored through guest hidraw and the service with 181 write reports',
    'Verified two onboard selections through guest hidraw without flash writes',
    'Verified and restored the enabled profile directory through guest hidraw',
    'Verified and restored enabled and active format-7 profile settings through guest hidraw',
    'Verified combined stored sensitivity and button edits through guest hidraw',
])
for product, profile_format in (('c07d', 2), ('c332', 2), ('c08b', 2), ('c08d', 3)):
    replay(product, 'replay_legacy_through_guest_hidraw', [
        f'Verified format-{profile_format} {product} guest directory, name, scalar settings and eleven-button writes and restoration, including enabled and active slots',
        *(['Verified each input owner blocks active and enabled settings writes while permitting disabled-slot writes and restoration'] if product == 'c08d' else []),
    ])
replay('c092', 'replay_legacy_through_guest_hidraw', [
    'Verified format-4 c092 guest single active profile sensitivity, name and trigger write and restoration',
])
replay('c094', 'replay_legacy_through_guest_hidraw', [
    'Verified format-4 c094 guest directory, name, scalar settings and five-button writes and restoration, including enabled and active slots',
])
print(f'Unprivileged guest flash test passed on {os.uname().release}')
