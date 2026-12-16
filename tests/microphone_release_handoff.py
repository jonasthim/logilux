#!/usr/bin/env python3
"""Verify a microphone upgrade between Logilux builds with a retained recorder."""

import argparse
from concurrent.futures import ThreadPoolExecutor
import itertools
import json
import os
from pathlib import Path
import shutil
import socket
import struct
import subprocess
import tempfile
from threading import Barrier
import time

from in_place_audio import capture_command, command, endpoints, node_record, running_client
from microphone_leases import input_fixture, tone_amplitude, voice_config


def wait_for(predicate, description):
    deadline = time.monotonic() + 6
    while True:
        try:
            if value := predicate():
                return value
        except StopIteration:
            pass
        assert time.monotonic() < deadline, description
        time.sleep(0.025)


def spectrum(recording, frequencies):
    start = os.fstat(recording.fileno()).st_size
    # Let queued samples from the previous state drain before measuring.
    end = wait_for(
        lambda: size if (size := os.fstat(recording.fileno()).st_size) >= start + 57600 else 0,
        'The retained recorder stopped delivering PCM',
    )
    end -= end % 2
    pcm = os.pread(recording.fileno(), 19200, end - 19200)
    return {f'{hz:.2f}': round(tone_amplitude(pcm, hz), 2) for hz in frequencies}


def expected_profile_after_upgrade(profile, profile_schemas, expected_profile_schema):
    if profile_schemas is not None:
        old_schema, expected_profile_schema = profile_schemas
        assert profile['schema_version'] == old_schema, profile['schema_version']
    if expected_profile_schema is None:
        return profile
    return dict(profile, schema_version=expected_profile_schema)


def service_peer(service):
    credentials = struct.Struct('=iii')
    with socket.socket(socket.AF_UNIX) as connection:
        connection.settimeout(4)
        connection.connect(str(service))
        peer = connection.getsockopt(socket.SOL_SOCKET, socket.SO_PEERCRED, credentials.size)
        pid, uid, _ = credentials.unpack(peer)
        assert uid == os.getuid() and pid > 0, (pid, uid)
        # Fields after the final parenthesis begin at field 3. Field 22 is the
        # process start time, so comparing peers also handles PID reuse.
        fields = Path(f'/proc/{pid}/stat').read_text().rsplit(')', 1)[1].split()
        return pid, int(fields[19])


def install_pair(binary, destination):
    for name in ('logilux', 'logilux-audio'):
        staged = destination / f'{name}.next'
        shutil.copy2(binary.with_name(name), staged)
        staged.replace(destination / name)


def verify_idle_replacement(old, new, root, profile_schemas, expected_profile_schema):
    installed = root / 'installed'
    installed.mkdir()
    state = root / 'idle-upgrade-state'
    service = state / 'service.sock'
    executable = installed / 'logilux'

    def cli(*args):
        result = subprocess.run([executable, *args, '--state-dir', str(state)], text=True,
                                capture_output=True, timeout=15)
        assert result.returncode == 0, (args, result.stderr)
        return result.stdout

    install_pair(old, installed)
    try:
        cli('profiles', 'create', 'Generated idle upgrade profile')
        [profile] = json.loads(cli('profiles', 'list'))
        old_peer = service_peer(service)
        original = Path(f'/proc/{old_peer[0]}/exe')
        assert os.readlink(original) == str(executable)
        install_pair(new, installed)
        assert os.readlink(original) == f'{executable} (deleted)'
        assert service_peer(service) == old_peer
        client_count = 8
        ready = Barrier(client_count)

        def reload_profiles(_):
            ready.wait(timeout=5)
            return json.loads(cli('profiles', 'list')), service_peer(service)

        with ThreadPoolExecutor(max_workers=client_count) as clients:
            outcomes = list(clients.map(reload_profiles, range(client_count)))
        expected = [expected_profile_after_upgrade(profile, profile_schemas, expected_profile_schema)]
        assert all(profiles == expected for profiles, _ in outcomes), outcomes
        new_peer = service_peer(service)
        assert new_peer != old_peer
        assert {peer for _, peer in outcomes} == {new_peer}, outcomes
        wait_for(lambda: not original.exists(), 'Old executable remains live after idle upgrade')
        return client_count
    finally:
        if service.is_socket():
            cli('stop')


def verify(old, new, profile_schemas=None, expect_virtual_fallback=False, expected_profile_schema=None,
           check_idle_upgrade=False):
    runtime = Path(os.environ['PIPEWIRE_RUNTIME_DIR'])
    assert runtime.parent.name.startswith('logilux-audio-qa-')
    assert os.environ['LOGILUX_PRIVATE_AUDIO'] == os.environ['LOGILUX_PRIVATE_EQ_LEASES'] == '1'
    idle_clients = 0
    if check_idle_upgrade:
        idle_clients = verify_idle_replacement(
            old, new, runtime.parent, profile_schemas, expected_profile_schema)
    installed = runtime.parent / 'active-installed'
    installed.mkdir()
    install_pair(old, installed)
    executable = installed / 'logilux'
    state = runtime.parent / 'cross-version-state'
    service = state / 'service.sock'
    source = 'logilux_upgrade_source'
    stream = 'logilux_upgrade_recording'
    device = 'fixture-headset'
    requests = itertools.count(1)

    def cli(*args, allowed=True):
        call = subprocess.run([executable, *args, '--state-dir', str(state)], text=True,
                              capture_output=True, timeout=15)
        assert (call.returncode == 0) == allowed, (args, call.stderr)
        return call.stdout if allowed else call.stderr

    def exchange(version, protocol, op, data=None):
        sequence = next(requests)
        body = dict(request=dict(op=op), version=protocol, id=sequence, client_version=version)
        if data is not None:
            body['request']['data'] = data
        with socket.socket(socket.AF_UNIX) as connection:
            connection.settimeout(8)
            connection.connect(str(service))
            connection.sendall(json.dumps(body).encode() + b'\n')
            with connection.makefile('rb') as lines:
                reply = json.loads(lines.readline())
        assert (reply['id'], reply['version']) == (sequence, protocol), reply
        if version is not None:
            assert reply['service_version'] == version, reply
        assert 'Ok' in reply['result'], reply
        return reply['result']['Ok']

    def identify():
        info = exchange(None, 1, 'ServiceInfo')['ServiceInfo']
        version, protocol = info['build_version'], info['protocol_version']
        assert isinstance(version, str) and version, info
        assert isinstance(protocol, int) and protocol > 1, info
        return version, protocol

    def snapshot(service_identity, op, data=None):
        return exchange(*service_identity, op, data)['Snapshot']

    def properties(name):
        return node_record(name)['info']['props']

    def default_names():
        return [command('pactl', f'get-default-{kind}') for kind in ('sink', 'source')]

    with input_fixture(runtime, source, 'aux0'):
        original_endpoints = endpoints()
        original_defaults = default_names()
        source_serial = properties(source)['object.serial']
        cli('profiles', 'create', 'Private microphone upgrade')
        old_identity = identify()
        old_version = old_identity[0]
        profile = json.loads(cli('profiles', 'list'))[0]
        voice = voice_config(0.)
        voice['character'] = 'robot'
        profile['devices'][device] = dict(
            dpi=[400, 800], active_dpi=0, report_rate=1000,
            lighting=dict(effect='Off', color=[210, 246, 90], brightness=100, period_ms=3000),
            headset=dict(sidetone=0, sleep_minutes=15, volume=70, microphone_gain=100, microphone_muted=False),
            eq=[0] * 10, voice=voice,
        )
        profile = snapshot(old_identity, 'SaveProfile', dict(
            profile=profile, expected_revision=profile['revision'],
        ))['profiles'][0]
        def start_for(identity):
            start = dict(source=source, profile_id=profile['id'], device_id=device)
            if identity[1] >= 27:
                start['expected_revision'] = profile['revision']
            return start
        recorder = [*capture_command(source), '--channel-map=aux0', f'--property=node.name={stream}']
        try:
            with tempfile.TemporaryFile(dir=runtime) as recording, running_client(recorder, stdout=recording):
                stream_serial = wait_for(lambda: properties(stream)['object.serial'],
                                         'Recorder did not connect')

                def assert_route(expected_endpoints=original_endpoints):
                    assert properties(stream)['object.serial'] == stream_serial
                    assert properties(source)['object.serial'] == source_serial
                    assert endpoints() == expected_endpoints
                    assert default_names() == original_defaults

                levels = {'dry_before': spectrum(recording, (375, 305, 445))}
                assert levels['dry_before']['375.00'] > 3200, levels
                first = snapshot(old_identity, 'StartMicrophone', start_for(old_identity))['voice']
                assert first['in_place'] and first['output'] == source, first
                levels['old_robot'] = spectrum(recording, (375, 305, 445))
                assert min(levels['old_robot'][hz] for hz in ('305.00', '445.00')) > 600, levels
                assert_route()
                first_peer = service_peer(service)
                first_inode = service.stat().st_ino
                old_executable = Path(f'/proc/{first_peer[0]}/exe')
                assert os.readlink(old_executable) == str(executable)
                install_pair(new, installed)
                assert os.readlink(old_executable) == f'{executable} (deleted)'
                assert service_peer(service) == first_peer

                rejection = cli('profiles', 'list', allowed=False)
                assert 'microphone' in rejection.lower(), rejection
                assert service_peer(service) == first_peer, 'Refusal replaced the active daemon'
                assert snapshot(old_identity, 'Snapshot')['voice']['phase'] == 'Processing'
                levels['after_refusal'] = spectrum(recording, (375, 305, 445))
                assert min(levels['after_refusal'][hz] for hz in ('305.00', '445.00')) > 600, levels
                assert_route()

                cli('stop')
                wait_for(lambda: not service.exists(), 'Old service did not exit after explicit Stop')
                wait_for(lambda: not old_executable.exists(), 'Old executable remains live after Stop')
                levels['after_stop'] = spectrum(recording, (375, 305, 445))
                assert levels['after_stop']['375.00'] > 3200, levels
                assert max(levels['after_stop'][hz] for hz in ('305.00', '445.00')) < 100, levels
                assert_route()
                expected_profile = expected_profile_after_upgrade(profile, profile_schemas, expected_profile_schema)
                profiles_after = json.loads(cli('profiles', 'list'))
                assert profiles_after == [expected_profile], (expected_profile, profiles_after)
                new_identity = identify()
                new_version = new_identity[0]
                assert old_identity != new_identity, 'The fixture requires a different build version or service protocol'
                next_peer = service_peer(service)
                assert next_peer != first_peer, 'The same daemon served both versions'
                assert os.readlink(f'/proc/{next_peer[0]}/exe') == str(executable)
                socket_inode_reused = service.stat().st_ino == first_inode
                after = snapshot(new_identity, 'StartMicrophone', start_for(new_identity))['voice']
                if expect_virtual_fallback:
                    assert not after['in_place'] and after['started_without_direct_policy'], after
                    fallback = after['output']
                    assert fallback not in original_endpoints['sources'], fallback
                    with_fallback = dict(original_endpoints, sources=sorted([*original_endpoints['sources'], fallback]))
                    assert_route(with_fallback)
                    levels['regular_with_fallback'] = spectrum(recording, (375, 305, 445))
                    assert levels['regular_with_fallback']['375.00'] > 3200, levels
                    assert max(levels['regular_with_fallback'][hz] for hz in ('305.00', '445.00')) < 100, levels
                    with tempfile.TemporaryFile(dir=runtime) as virtual_recording, running_client(
                        capture_command(fallback), stdout=virtual_recording,
                    ):
                        levels['new_robot'] = spectrum(virtual_recording, (375, 305, 445))
                    assert_route(with_fallback)
                else:
                    assert after['in_place'] and after['output'] == source, after
                    wait_for(lambda: snapshot(new_identity, 'Snapshot')['voice']['phase'] == 'Processing',
                             'New service did not detect the retained recording')
                    levels['new_robot'] = spectrum(recording, (375, 305, 445))
                    assert_route()
                assert min(levels['new_robot'][hz] for hz in ('305.00', '445.00')) > 600, levels
                if new_identity[1] >= 35:
                    stopped = exchange(*new_identity, 'StopMicrophone')['MicrophoneStatus']
                    assert stopped['phase'] == 'Stopped' and not stopped.get('error'), stopped
                else:
                    snapshot(new_identity, 'StopMicrophone')
                levels['dry_after'] = spectrum(recording, (375, 305, 445))
                assert levels['dry_after']['375.00'] > 3200, levels
                assert max(levels['dry_after'][hz] for hz in ('305.00', '445.00')) < 100, levels
                assert_route()
                print(json.dumps(dict(old=old_version, new=new_version,
                                      old_protocol=old_identity[1], new_protocol=new_identity[1],
                                      old_schema=profile['schema_version'],
                                      new_schema=profiles_after[0]['schema_version'],
                                      route='direct' if after['in_place'] else 'virtual',
                                      retained_recorder=stream_serial, idle_replaced=check_idle_upgrade,
                                      idle_clients=idle_clients, active_executable_replaced=True,
                                      old_service_pid=first_peer[0], new_service_pid=next_peer[0],
                                      socket_inode_reused=socket_inode_reused,
                                      source=source_serial, defaults_unchanged=True, levels=levels)))
        finally:
            if service.exists():
                cli('stop')
                wait_for(lambda: not service.exists(), 'Private service did not exit')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('old', type=Path, help='Path to the older Logilux executable')
    parser.add_argument('new', type=Path, help='Path to the newer Logilux executable')
    schemas = parser.add_mutually_exclusive_group()
    schemas.add_argument('--profile-schemas', type=int, nargs=2, metavar=('OLD', 'NEW'),
                         help='Allow only the stated change to the profile schema number')
    schemas.add_argument('--expected-profile-schema', type=int, metavar='NEW',
                         help='Expect the new schema number and preserve every other profile value')
    parser.add_argument('--expect-virtual-fallback', action='store_true',
                        help='Verify the virtual input when the running policy is too old for direct effects')
    parser.add_argument('--check-idle-upgrade', action='store_true',
                        help='Also replace the executable of an idle service and verify automatic takeover')
    args = parser.parse_args()
    verify(args.old.resolve(), args.new.resolve(), args.profile_schemas, args.expect_virtual_fallback,
           args.expected_profile_schema, args.check_idle_upgrade)
