"""Start the real unprivileged HID++ claim listener in a disposable guest."""

import os
from pathlib import Path
import socket
import subprocess
from macro_uinput_guest import APP, PROTOCOL, USER


def start_claim_listener(cleanup):
    if PROTOCOL < 26:
        return
    owner = USER + 2
    state = Path('/run/logilux-hidpp-claims')
    state.mkdir(mode=0o700, parents=True)
    os.chown(state, owner, owner)
    path = Path('/run/logilux-hidpp.sock')
    listener = cleanup.enter_context(socket.socket(socket.AF_UNIX, socket.SOCK_SEQPACKET))
    listener.bind(str(path))
    cleanup.callback(path.unlink)
    path.chmod(0o666)
    listener.listen()
    launcher = """import os, sys
fd = int(sys.argv[1])
if fd != 3:
    os.dup2(fd, 3)
    os.close(fd)
os.set_inheritable(3, True)
os.environ.update(LISTEN_PID=str(os.getpid()), LISTEN_FDS='1')
os.execv(sys.argv[2], [sys.argv[2], 'device-access', 'claim-listener'])
"""
    def launch():
        return start(cleanup, ['/usr/bin/python3', '-c', launcher, str(listener.fileno()), APP],
                     user=owner, group=owner, extra_groups=[], pass_fds=[listener.fileno()])

    return launch


def start(cleanup, argv, **kwargs):
    process = subprocess.Popen(argv, **kwargs)

    def stop():
        if process.poll() is None:
            process.terminate()
            try:
                process.wait(timeout=2)
            except subprocess.TimeoutExpired:
                process.kill()
                process.wait(timeout=2)

    cleanup.callback(stop)
    return process
