#!/usr/bin/env python3
"""Private-state AppImage parent/daemon extraction lifetime, no settings/capture.
Run as an ordinary user in a disposable package-test container."""
import json
import os
from pathlib import Path
import socket
import struct
import subprocess
import sys
import tempfile
import time
import uuid
assert os.geteuid()!=0
assert Path('/.dockerenv').exists() or Path('/run/.containerenv').exists()
assert os.getpid()>1, 'Run under a retained container shell; a capture helper owner cannot be PID1'
image=Path(sys.argv[1]).resolve()
with tempfile.TemporaryDirectory(prefix='logilux-image-lifetime-') as name:
    state=Path(name); state.chmod(0o700)
    client_cache=state / "client-cache"; client_cache.mkdir(mode=0o700)
    environment=dict(os.environ, TMPDIR=str(client_cache))
    def run(action):
        output=subprocess.run([str(image),'--appimage-extract-and-run',*action,'--state-dir',name],capture_output=True,text=True,timeout=15,env=environment)
        assert output.returncode==0, output.stderr
        return output.stdout
    pid=None
    executable=None
    try:
        assert json.loads(run(['profiles','list']))==[]
        with socket.socket(socket.AF_UNIX) as client:
            client.connect(str(state/'service.sock'))
            pid,uid,_=struct.unpack('3i',client.getsockopt(socket.SOL_SOCKET,socket.SO_PEERCRED,12))
        assert uid==os.geteuid() and pid!=os.getpid()
        executable=Path(os.readlink(f'/proc/{pid}/exe'))
        assert executable.is_file(), 'daemon executable extraction disappeared with parent'
        audio_helper=executable.with_name('logilux-audio')
        assert audio_helper.is_file() and os.access(audio_helper, os.X_OK), 'paired helper disappeared with parent extraction'
        helper_version=subprocess.run([str(audio_helper),'--version'],capture_output=True,text=True,timeout=5,env=environment)
        assert helper_version.returncode==0 and helper_version.stdout.startswith('logilux-audio '), helper_version.stderr
        # The service pins its app, not the short-lived client's extraction.
        # Exercise that actual retained file after the initial client has exited.
        pinned=[]
        for descriptor in Path(f'/proc/{pid}/fd').iterdir():
            try:
                if descriptor.samefile(executable):pinned.append(descriptor)
            except (FileNotFoundError,PermissionError):pass
        assert pinned, 'daemon has no retained camera-helper app descriptor'
        session=uuid.uuid4().bytes
        def packet(kind):return struct.pack('<4sHH16sQIII',b'LPVX',1,kind,session,0,0,0,0)
        preview=subprocess.run([str(pinned[0]),'camera-preview-helper','fixture-never-open-camera',str(uuid.UUID(bytes=session))],input=packet(3),capture_output=True,timeout=3,env=environment)
        assert preview.returncode==0 and preview.stdout==packet(4),(preview.returncode,preview.stdout,preview.stderr)
        command=dict(device_id='fixture-never-open-camera',intent=str(uuid.uuid4()),id=9963776,value=128,expected_current=128,connection='fixture-never-open-camera')
        adjustment=subprocess.run([str(pinned[0]),'camera-control-helper'],input=(json.dumps(command)+'\n').encode(),capture_output=True,timeout=4,env=environment)
        assert adjustment.returncode==0,(adjustment.returncode,adjustment.stderr)
        reply=json.loads(adjustment.stdout)
        assert reply['command']==command and reply['outcome']['status']=='rejected',reply
        assert 'no longer connected' in reply['outcome']['message'],reply
        read=dict(device_id='fixture-never-open-camera',intent=str(uuid.uuid4()))
        query=subprocess.run([str(pinned[0]),'camera-control-helper'],input=(json.dumps(read)+'\n').encode(),capture_output=True,timeout=4,env=environment)
        assert query.returncode==0,(query.returncode,query.stderr)
        observed=json.loads(query.stdout)
        assert observed['command']==read and observed['outcome']['status']=='rejected',observed
        assert not executable.is_relative_to(client_cache), 'daemon shares its parent extraction cache'
        daemon_cache=executable.parents[3]
        assert daemon_cache.parent==state and daemon_cache.name.startswith('.appimage-')
        time.sleep(.2)
        assert json.loads(run(['profiles','list']))==[]
        assert executable.is_file()
    finally:
        if (state/'service.sock').exists(): run(['stop'])
    end=time.monotonic()+5
    while pid is not None and Path(f'/proc/{pid}').exists() and time.monotonic()<end:
        time.sleep(.02)
    # The launcher must reap and retire its owned extraction after clean stop.
    assert executable is not None
    # rm removes individual files before its extraction root. The executable
    # disappearing is not a barrier for the supervisor's full cache cleanup.
    while daemon_cache.exists() and time.monotonic()<end: time.sleep(.02)
    assert not (state/'service.sock').exists()
    assert not daemon_cache.exists(), 'daemon launcher left its owned extraction directory behind'
print('AppImage parent exit preserved daemon extraction and audio sibling; pinned preview Stop-before-Hello and control-helper read/write no-device rejection, repeated client and clean stop passed')
