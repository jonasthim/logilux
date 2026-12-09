#!/usr/bin/env python3
"""Benign shared-cache attack and successful AppImage administrator boundary.
ONLY in disposable containers without host /etc, udev or device mounts.
The inert authenticator is a test-only setuid trampoline inside that container.
"""
import ctypes
import hashlib
import json
import os
from pathlib import Path
import shutil
import struct
import subprocess
import sys
import tempfile
import threading
import time
assert os.geteuid()==0
assert Path('/.dockerenv').exists() or Path('/run/.containerenv').exists()
assert not Path('/run/udev/control').exists()
image=Path(sys.argv[1]).resolve(); appdir=Path(sys.argv[2]).resolve(); trampoline=Path(sys.argv[3]).resolve()
assert not json.loads(subprocess.check_output([str(appdir/'usr/bin/logilux'),'device-access','status']))['policy_installed']
shutil.copyfile(trampoline,'/usr/bin/pkexec'); os.chown('/usr/bin/pkexec',0,0);os.chmod('/usr/bin/pkexec',0o4755)
with tempfile.TemporaryDirectory(prefix='logilux-admin-boundary-') as name:
    evidence=Path(name);evidence.chmod(0o700)
    marker=evidence/'shared-cache-executed'
    shared=Path('/tmp/appimage_extracted_'+hashlib.md5(image.read_bytes()).hexdigest())
    assert not shared.exists(), 'fresh container/image cache required'
    shared.mkdir(mode=0o700)
    nobody=int(subprocess.check_output(['id','-u','nobody']))
    os.chown(shared,nobody,nobody)
    entry=shared/'AppRun'
    # Harmless proof only: the injected entrypoint records its effective UID.
    entry.write_text('#!/bin/sh\n/usr/bin/id -u > '+str(marker)+'\nexit 42\n')
    entry.chmod(0o755);os.chown(entry,nobody,nobody)
    libc=ctypes.CDLL(None,use_errno=True)
    watch=libc.inotify_init1(os.O_CLOEXEC|os.O_NONBLOCK);assert watch>=0
    assert libc.inotify_add_watch(watch,b'/tmp',0x00000100)>=0
    seen=[];stop=threading.Event()
    def monitor():
        while not stop.is_set():
            try:data=os.read(watch,65536)
            except BlockingIOError: time.sleep(.001);continue
            offset=0
            while offset+16<=len(data):
                _,_,_,length=struct.unpack_from('iIII',data,offset);offset+=16
                leaf=data[offset:offset+length].split(b'\0')[0].decode();offset+=length
                if leaf.startswith('logilux-setup.'):
                    path=Path('/tmp')/leaf
                    try:
                        metadata=path.stat();seen.append((path,metadata.st_uid,metadata.st_mode & 0o777))
                    except FileNotFoundError:pass
    thread=threading.Thread(target=monitor);thread.start()
    try:
        command=['runuser','-u','qa','--','env','APPIMAGE='+str(image),'APPDIR='+str(appdir),str(appdir/'usr/bin/logilux'),'device-access','setup']
        result=subprocess.run(command,capture_output=True,text=True,timeout=20)
    finally:
        stop.set();thread.join(timeout=2);os.close(watch)
    assert not marker.exists(), 'shared attacker cache executed with UID '+(marker.read_text().strip() if marker.exists() else '?')
    assert result.returncode==0,result.stderr
    report=json.loads(result.stdout)
    assert report['status']['policy_installed'] and report['status']['module_load_configured']
    assert seen,'administrator extraction did not establish a private cache after elevation'
    assert all(uid==0 and mode==0o700 for _,uid,mode in seen),seen
    assert all(not path.exists() for path,_,_ in seen),'administrator cache was not cleaned'
    assert entry.read_text().startswith('#!/bin/sh'), 'administrator runtime touched attacker cache'
    assert Path('/etc/udev/rules.d/60-logilux.rules').stat().st_uid==0
    shutil.rmtree(shared)
print('AppImage administrator path ignored attacker cache, used root-owned0700 extraction, installed fixed policy and cleaned private cache')
