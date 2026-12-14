#!/usr/bin/env python3
"""Exercise the real root helper only inside an unprivileged disposable container.
No host /etc, udev socket or device mounts may be passed to that container."""
import json
import os
from pathlib import Path
import subprocess
import shutil
import sys
assert os.geteuid()==0
assert Path('/.dockerenv').exists() or Path('/run/.containerenv').exists()
assert not Path('/run/udev/control').exists(), 'Do not test against a live udev server'
binary=sys.argv[1]
def invoke(*args, **kwargs):
    return subprocess.run([binary,'device-access',*args],capture_output=True,text=True,timeout=15,**kwargs)
assert not json.loads(invoke('status').stdout)['policy_installed']
mask=Path('/etc/udev/rules.d/60-logilux.rules'); mask.parent.mkdir(parents=True,exist_ok=True)
mask.symlink_to('/dev/null')
try:
    rejected=invoke('install-system')
    assert rejected.returncode!=0 and '60-logilux.rules' in rejected.stderr
    assert mask.is_symlink(), 'administrator mask was replaced'
finally:
    mask.unlink()
result=invoke('install-system',preexec_fn=lambda:os.umask(0o077))
assert result.returncode==0,result.stderr
report=json.loads(result.stdout)
assert report['status']['policy_installed'] and report['status']['module_load_configured']
assert report['activation_deferred'], 'offline container must not claim live ACL activation'
for path in ['/etc/udev/rules.d/60-logilux.rules', '/etc/modules-load.d/logilux.conf',
             '/etc/systemd/system/logilux-hidpp.socket', '/etc/systemd/system/logilux-hidpp.service']:
    info=Path(path).stat(); assert info.st_uid==0 and info.st_mode & 0o777==0o644
claim_program = Path('/usr/libexec/logilux-hidpp-claim')
assert claim_program.stat().st_uid == 0 and claim_program.stat().st_mode & 0o777 == 0o755
assert claim_program.read_bytes() == Path(binary).read_bytes()
if shutil.which('systemctl'):
    assert Path('/etc/systemd/system/sockets.target.wants/logilux-hidpp.socket').resolve() == Path('/etc/systemd/system/logilux-hidpp.socket')
value=subprocess.check_output(['runuser','-u','qa','--',binary,'device-access','status'],text=True)
status=json.loads(value)
assert status['policy_installed'] and status['module_load_configured'] and not status['blocked'],status
assert b'LOGILUX_INERT_AUTH_CANCELLATION' in Path('/usr/bin/pkexec').read_bytes()
repair=subprocess.run(['runuser','-u','qa','--',binary,'device-access','setup'],capture_output=True,text=True,timeout=15)
assert repair.returncode!=0 and 'cancelled or failed' in repair.stderr, 'installed policy must still allow explicit activation repair through authentication'
if 'verify' in subprocess.check_output(['udevadm','--help'],text=True):
    subprocess.run(['udevadm','verify','/etc/udev/rules.d/60-logilux.rules'],check=True)
print('Root helper respected mask; fixed local files installed under umask077; normal user reads policy; offline activation reported')
