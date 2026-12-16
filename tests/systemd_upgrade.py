#!/usr/bin/env python3
"""Hosted-CI-only actual user-manager handoff. Never run on a developer host.
Creates one temporary user, unit and empty profile state; always removes them.
"""
import json
import os
from pathlib import Path
import pwd
import signal
import shutil
import subprocess
import sys
import tempfile
import time
import uuid
assert os.geteuid()==0 and os.environ.get('GITHUB_ACTIONS')=='true', 'Disposable hosted CI only'
assert Path('/proc/1/comm').read_text().strip()=='systemd'
old=Path(sys.argv[1]).resolve();new=Path(sys.argv[2]).resolve()
assert old.is_file() and new.is_file()
user='lqlxqa'+uuid.uuid4().hex[:8]
created=False;uid=None
with tempfile.TemporaryDirectory(prefix='logilux-unit-qa-') as name:
    root=Path(name);root.chmod(0o755);home=root/'home'
    def run(*args,check=True,**kwargs):
        command=list(map(str,args))
        child=subprocess.Popen(command,stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True,start_new_session=True,**kwargs)
        try:
            output,errors=child.communicate(timeout=25)
        except subprocess.TimeoutExpired as error:
            # Report only this fixture's process tree, never arbitrary runner
            # commands. Distinguish a blocked command from inherited open pipes.
            pending=[child.pid];seen=set();details=[]
            while pending and len(seen)<32:
                pid=pending.pop()
                if pid in seen:continue
                seen.add(pid);directory=Path('/proc')/str(pid)
                try:
                    details.append({'pid':pid,'comm':(directory/'comm').read_text().strip(),'wchan':(directory/'wchan').read_text().strip()})
                    pending.extend(map(int,(directory/'task'/str(pid)/'children').read_text().split()))
                except FileNotFoundError:pass
            print('Fixture command timeout:',command,'parent_status:',child.returncode,'tree:',details,flush=True)
            try:os.killpg(child.pid,signal.SIGKILL)
            except ProcessLookupError:pass
            output,errors=child.communicate(timeout=5)
            print('Fixture output:',output,'stderr:',errors,flush=True)
            if check:raise error
            return subprocess.CompletedProcess(command,124,output,errors)
        result=subprocess.CompletedProcess(command,child.returncode,output,errors)
        if check:result.check_returncode()
        return result
    try:
        # A hosted runner blocked in filesystem IO while useradd initialized its
        # home/accounting files. This fixture needs neither skeleton files nor
        # login history; create only the account and our exact empty owned home.
        run('useradd','--no-log-init','--no-create-home','--user-group','--home-dir',home,'--shell','/bin/sh',user);created=True
        info=pwd.getpwnam(user);uid=info.pw_uid
        home.mkdir(mode=0o700);os.chown(home,uid,info.pw_gid)
        run('systemctl','start',f'user@{uid}.service')
        environment=['env',f'HOME={home}',f'XDG_CONFIG_HOME={home}/.config',f'XDG_STATE_HOME={home}/.local/state',f'XDG_RUNTIME_DIR=/run/user/{uid}',f'DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/{uid}/bus',f'PULSE_SERVER=unix:/run/user/{uid}/logilux-no-audio']
        def as_user(*args,**kwargs):return run('runuser','-u',user,'--',*environment,*args,**kwargs)
        def manager(*args,**kwargs):return as_user('systemctl','--user',*args,**kwargs)
        prefix=home/'bin';prefix.mkdir();os.chown(prefix,uid,info.pw_gid)
        executable=prefix/'logilux'
        shutil.copyfile(old,executable);executable.chmod(0o755);os.chown(executable,uid,info.pw_gid)
        state=home/'state';state.mkdir(mode=0o700);os.chown(state,uid,info.pw_gid)
        units=home/'.config/systemd/user';units.mkdir(parents=True)
        for path in [home/'.config',home/'.config/systemd',units]:os.chown(path,uid,info.pw_gid)
        unit=units/'logilux.service'
        unit.write_text(f'[Unit]\nDescription=Logilux isolated upgrade acceptance\n\n[Service]\nType=simple\nExecStart={executable} daemon --state-dir {state}\nEnvironment=PULSE_SERVER=unix:/run/user/{uid}/logilux-no-audio\nRestart=on-failure\nTimeoutStopSec=5\n\n[Install]\nWantedBy=default.target\n')
        os.chown(unit,uid,info.pw_gid)
        manager('daemon-reload');manager('enable','logilux.service');manager('start','logilux.service')
        def pid():return int(manager('show','--property=MainPID','--value','logilux.service').stdout.strip())
        old_pid=pid();assert old_pid>0
        deadline=time.monotonic()+10
        while not (state/'service.sock').exists():
            assert time.monotonic()<deadline,'old unit did not export its socket';time.sleep(.02)
        # Atomic binary replacement leaves the old unit alive from a deleted inode.
        with tempfile.NamedTemporaryFile(dir=prefix,delete=False) as target:
            with new.open('rb') as source:shutil.copyfileobj(source,target)
            os.fchmod(target.fileno(),0o755);os.fchown(target.fileno(),uid,info.pw_gid)
            replacement=target.name
        os.replace(replacement,executable)
        assert json.loads(as_user(executable,'profiles','list','--state-dir',state).stdout)==[]
        new_pid=pid();assert new_pid>0 and new_pid!=old_pid,'manager did not own the replacement'
        assert manager('is-active','logilux.service').stdout.strip()=='active'
        assert manager('is-enabled','logilux.service').stdout.strip()=='enabled'
        credentials=as_user(sys.executable,'-c','import socket,struct,sys; s=socket.socket(socket.AF_UNIX); s.connect(sys.argv[1]); print(struct.unpack("3i",s.getsockopt(socket.SOL_SOCKET,socket.SO_PEERCRED,12))[0]);s.close()',state/'service.sock')
        assert int(credentials.stdout)==new_pid,'service socket escaped its owning unit'
        manager('stop','logilux.service')
        assert pid()==0 and not (state/'service.sock').exists(),'systemctl stop no longer controls the daemon'
        print('Actual enabled user unit: deleted old executable -> current build handshake, owned new PID, enabled state preserved, systemctl stop removed socket')

        # A same-version AppImage must also leave a removed native installation.
        # The second launcher here is a copy of the exact current package binary.
        portable = home / 'portable-logilux'
        shutil.copyfile(new, portable)
        portable.chmod(0o755)
        manager('start', 'logilux.service')
        native_pid = pid()
        assert native_pid > 0
        deadline = time.monotonic() + 10
        while not (state / 'service.sock').exists():
            assert time.monotonic() < deadline, 'native unit did not export its socket'
            time.sleep(.02)
        as_user(executable, 'profiles', 'create', 'Generated install transition', '--state-dir', state)
        expected = json.loads(as_user(executable, 'profiles', 'list', '--state-dir', state).stdout)
        unit.unlink()
        executable.unlink()
        assert pid() == native_pid and Path(f'/proc/{native_pid}/exe').stat().st_nlink == 0
        try:
            profiles = json.loads(as_user(portable, 'profiles', 'list', '--state-dir', state).stdout)
            assert profiles == expected, profiles
            assert pid() == 0 and (state / 'service.sock').exists()
            print('Same-version removal: native unit stopped, app-owned service retained the saved profile')
        finally:
            as_user(portable, 'stop', '--state-dir', state, check=False)
    finally:
        # useradd may have written the account before an interrupted post-hook.
        # Recover this exact test-owned identity even if creation did not return.
        if not created:
            try:uid=pwd.getpwnam(user).pw_uid;created=True
            except KeyError:pass
        if created and uid is not None:
            run('systemctl','stop',f'user@{uid}.service',f'user-runtime-dir@{uid}.service',check=False)
        if created:run('userdel',user,check=False)
