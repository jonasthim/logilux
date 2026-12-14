#!/usr/bin/env python3
"""Run against an installed package in disposable containers only."""
import json
import os
import subprocess
from pathlib import Path
assert Path('/.dockerenv').exists() or Path('/run/.containerenv').exists()
assert os.geteuid()==0, 'Package policy QA requires disposable-container root'
value=json.loads(subprocess.check_output(['/usr/bin/logilux','device-access','status']))
assert value['policy_installed'] and value['module_load_configured'] and not value['blocked'], value
assert not Path('/etc/udev/rules.d/60-logilux.rules').exists(), 'native install must not create portable configuration'
assert not Path('/etc/modules-load.d/logilux.conf').exists()
policy = ['udev/rules.d/60-logilux.rules', 'modules-load.d/logilux.conf',
          'systemd/system/logilux-hidpp.service', 'systemd/system/logilux-hidpp.socket']
assert Path('/usr/libexec/logilux-hidpp-claim').readlink() == Path('../bin/logilux')
assert Path('/usr/lib/systemd/system/sockets.target.wants/logilux-hidpp.socket').readlink() == Path('../logilux-hidpp.socket')
for relative in policy:
    info=Path('/usr/lib',relative).stat()
    assert info.st_uid==0 and info.st_mode & 0o777==0o644
help_text=subprocess.check_output(['udevadm','--help'],text=True)
if 'verify' in help_text:
    subprocess.run(['udevadm','verify','/usr/lib/udev/rules.d/60-logilux.rules'],check=True)
# Exercise the shipped activation entry point with effective administrator
# overrides. Refusal precedes udev/module operations; leave each file intact.
for prefix in ['etc','run','usr/local/lib']:
    for relative in policy:
        path=Path('/',prefix,relative)
        path.parent.mkdir(parents=True,exist_ok=True)
        assert not path.exists() and not path.is_symlink()
        for mask in [True,False]:
            if mask:path.symlink_to('/dev/null')
            else:path.write_text('# Administrator-owned override\n')
            try:
                result=subprocess.run(['/usr/bin/logilux','device-access','activate-system'],capture_output=True,text=True,timeout=15)
                assert result.returncode!=0 and path.name in result.stderr,result
                assert path.is_symlink() if mask else path.read_text()=='# Administrator-owned override\n'
            finally:path.unlink()
print('Native policy owned/current; all effective masks and custom overrides preserved; no unmanaged portable files')
