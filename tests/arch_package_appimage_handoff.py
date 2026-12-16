#!/usr/bin/env python3
"""Check AppImage takeover around pacman's actual removal of the native package."""

import argparse
import json
from pathlib import Path
import subprocess

from microphone_release_handoff import service_peer, wait_for


def verify(phase, state, native, appimage):
    socket = state / 'service.sock'
    initial = state.parent / 'native-service.json'

    def cli(binary, *args):
        return subprocess.check_output(
            [binary, *args, '--state-dir', str(state)], text=True, timeout=30,
        )

    def profiles(binary):
        return json.loads(cli(binary, 'profiles', 'list'))

    if phase == 'before-remove':
        name = 'Generated native package handoff profile'
        cli(native, 'profiles', 'create', name)
        saved = profiles(native)
        assert len(saved) == 1 and saved[0]['name'] == name, saved
        peer = service_peer(socket)
        executable = Path(f'/proc/{peer[0]}/exe')
        assert executable.readlink() == native, executable.readlink()
        assert profiles(appimage) == saved
        assert service_peer(socket) == peer, 'AppImage replaced the still-installed native service'
        initial.write_text(json.dumps({'peer': peer, 'profiles': saved}))
        print('AppImage reused the same-version installed service')
        return

    previous = json.loads(initial.read_text())
    old_peer = tuple(previous['peer'])
    old_executable = Path(f'/proc/{old_peer[0]}/exe')
    assert not native.exists(), 'Native binary still installed'
    assert service_peer(socket) == old_peer, 'Native service exited before the handoff check'
    assert old_executable.readlink() == Path(f'{native} (deleted)'), old_executable.readlink()
    try:
        assert profiles(appimage) == previous['profiles'], 'Handoff changed the saved profile'
        new_peer = service_peer(socket)
        assert new_peer != old_peer, 'AppImage reused the removed native service'
        new_executable = Path(f'/proc/{new_peer[0]}/exe').readlink()
        assert new_executable.is_relative_to(state) and new_executable.is_file(), new_executable
        wait_for(lambda: not old_executable.exists(), 'Removed native process did not exit')
    finally:
        cli(appimage, 'stop')
    wait_for(lambda: not socket.exists(), 'AppImage service did not release its socket')
    print('AppImage replaced the removed service and kept the saved profile')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('phase', choices=('before-remove', 'after-remove'))
    parser.add_argument('state_dir', type=Path)
    parser.add_argument('native', type=Path)
    parser.add_argument('appimage', type=Path)
    args = parser.parse_args()
    verify(args.phase, args.state_dir, args.native, args.appimage)
