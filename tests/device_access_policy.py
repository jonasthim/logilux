#!/usr/bin/env python3
"""Run against an installed package in disposable containers only."""
import json
import subprocess
from pathlib import Path
assert Path('/.dockerenv').exists() or Path('/run/.containerenv').exists()
value=json.loads(subprocess.check_output(['/usr/bin/logilux','device-access','status']))
assert value['policy_installed'] and value['module_load_configured'] and not value['blocked'], value
assert not Path('/etc/udev/rules.d/60-logilux-local.rules').exists(), 'native install must not create portable configuration'
assert not Path('/etc/modules-load.d/logilux-device-access.conf').exists()
for relative in ['udev/rules.d/60-logilux.rules','modules-load.d/logilux.conf']:
    info=Path('/usr/lib',relative).stat()
    assert info.st_uid==0 and info.st_mode & 0o777==0o644
help_text=subprocess.check_output(['udevadm','--help'],text=True)
if 'verify' in help_text:
    subprocess.run(['udevadm','verify','/usr/lib/udev/rules.d/60-logilux.rules'],check=True)
print('Native policy owned, current and complete; no unmanaged portable files')
