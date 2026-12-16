#!/usr/bin/env python3
"""Verify microphone recovery after the owning PipeWire server is retired."""

import argparse
from concurrent.futures import ThreadPoolExecutor
from contextlib import contextmanager
import itertools
import json
import os
from pathlib import Path
import shlex
import shutil
import socket
import subprocess
import sys
import tempfile
import time
from unittest.mock import patch

from in_place_audio import capture_command, command, running_client
from microphone_leases import input_fixture, voice_config
from microphone_release_handoff import tone_amplitude, wait_for


def stall_readiness(action, spec):
    helper = os.environ['LOGILUX_QA_NATIVE_MIC_HELPER']
    marker = Path(os.environ['LOGILUX_QA_MIC_GRAPH'])
    if action == 'verify-mic-detached' and marker.exists():
        if json.loads(spec)['graph'] == marker.read_text():
            sys.exit('fixture withheld confirmation of detach')
    if action != 'start-mic' or marker.exists():
        os.execv(helper, [helper, action, spec])

    # The real helper attaches the effects, but the service never gets READY.
    with subprocess.Popen([helper, action, spec], stdin=subprocess.PIPE, stdout=subprocess.PIPE) as child:
        cookie = child.stdout.readline()
        ready = child.stdout.readline()
        assert len(cookie) == 9 and ready.startswith(b'READY '), (cookie, ready)
        marker.write_text(json.loads(spec)['graph'])
        sys.stdout.buffer.write(cookie)
        sys.stdout.buffer.flush()
        time.sleep(20)


def stop_process(child):
    if child.poll() is None:
        child.terminate()
    try:
        return child.wait(timeout=8)
    except subprocess.TimeoutExpired:
        child.kill()
        child.wait(timeout=3)
        raise


@contextmanager
def process(args, env):
    with subprocess.Popen(args, env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL) as child:
        try:
            yield child
        finally:
            stop_process(child)


def retained_robot_window(recording, start):
    # The helper can attach near the Start deadline. Read the capture already
    # made during startup so samples after cleanup cannot replace that window.
    start -= start % 2
    end = os.fstat(recording.fileno()).st_size
    window = 9_600  # 100 ms of 48 kHz mono S16LE PCM
    stride = 2_400
    frequencies = (375, 305, 445)
    best = None
    strength = 0
    for offset in range(start, end - window + 1, stride):
        pcm = os.pread(recording.fileno(), window, offset)
        sides = min(tone_amplitude(pcm, hz) for hz in frequencies[1:])
        if best is None or sides > strength:
            best, strength = pcm, sides
    assert best is not None, 'The retained recorder did not produce a startup window'
    return {f'{hz:.2f}': round(tone_amplitude(best, hz), 2) for hz in frequencies}


def run(binary, helper):
    assert os.environ.get('LOGILUX_PRIVATE_AUDIO') == os.environ.get('LOGILUX_PRIVATE_EQ_LEASES') == '1'
    runtime = Path(os.environ['PIPEWIRE_RUNTIME_DIR'])
    assert runtime.parent.name.startswith('logilux-audio-qa-')
    assert all(node['type'] != 'PipeWire:Interface:Device' for node in json.loads(command('pw-dump')))
    original_env = os.environ.copy()
    remote = 'logilux-retired'
    retired_socket = runtime / remote
    pulse_runtime = runtime / 'retired-pulse'
    pulse_runtime.mkdir()
    pulse_socket = pulse_runtime / 'native'
    alternate_env = dict(original_env, PIPEWIRE_CORE=remote, PIPEWIRE_REMOTE=remote,
                         PULSE_RUNTIME_PATH=str(pulse_runtime), PULSE_SERVER=f'unix:{pulse_socket}')
    with tempfile.TemporaryDirectory(prefix='mic-', dir=runtime.parent) as temp:
        fixture = Path(temp)
        app = fixture / 'logilux'
        shutil.copy2(binary, app)
        shim = fixture / 'logilux-audio'
        shim.write_text('#!/bin/sh\nexec ' + shlex.join(
            [sys.executable, str(Path(__file__).resolve()), '--helper']) + ' "$@"\n')
        shim.chmod(0o700)
        state = fixture / 'state'
        service = state / 'service.sock'
        marker = fixture / 'graph'
        original_env.update(LOGILUX_QA_NATIVE_MIC_HELPER=str(helper), LOGILUX_QA_MIC_GRAPH=str(marker))
        alternate_env.update(LOGILUX_QA_NATIVE_MIC_HELPER=str(helper), LOGILUX_QA_MIC_GRAPH=str(marker))
        source = 'logilux_retirement_source'
        device = 'synthetic-microphone'
        requests = itertools.count(1)
        version = command(str(app), '--version').split()[1]
        protocol_source = Path(__file__).resolve().parents[1] / 'src/protocol.rs'
        protocol = int(next(line.split('=', 1)[1].strip().rstrip(';')
                            for line in protocol_source.read_text().splitlines()
                            if line.startswith('pub const VERSION: u32 = ')))

        def request(op, data=None, error=None):
            sequence = next(requests)
            query = dict(request=dict(op=op), version=protocol, id=sequence, client_version=version)
            if data is not None:
                query['request']['data'] = data
            with socket.socket(socket.AF_UNIX) as connection:
                connection.settimeout(10)
                connection.connect(str(service))
                connection.sendall(json.dumps(query).encode() + b'\n')
                with connection.makefile('rb') as lines:
                    reply = json.loads(lines.readline())
            assert reply['id'] == sequence and reply['service_version'] == version, reply
            if error is not None:
                assert error in str(reply['result'].get('Err', '')), reply
                return str(reply['result']['Err'])
            if op == 'StopMicrophone':
                return {'voice': reply['result']['Ok']['MicrophoneStatus']}
            return reply['result']['Ok']['Snapshot']

        daemon = [str(app), 'daemon', '--state-dir', str(state)]
        with process(['pipewire'], alternate_env) as alternate:
            wait_for(retired_socket.is_socket, 'The replacement PipeWire server did not start')
            with process(['wireplumber'], alternate_env), process(['pipewire-pulse'], alternate_env):
                wait_for(pulse_socket.is_socket, 'The replacement PulseAudio server did not start')
                fallback_env = dict(alternate_env, PIPEWIRE_REMOTE=f'[ "logilux-missing" "{remote}" ]')
                with patch.dict(os.environ, alternate_env):
                    with input_fixture(runtime, source, 'aux0'), tempfile.TemporaryFile(dir=runtime) as recording:
                        recorder = [*capture_command(source), '--channel-map=aux0']
                        with running_client(recorder, stdout=recording), process(daemon, fallback_env) as first:
                            wait_for(service.is_socket, 'The service did not start')
                            subprocess.run([str(app), 'profiles', 'create', 'Private microphone recovery',
                                            '--state-dir', str(state)], check=True, stdout=subprocess.DEVNULL, timeout=10)
                            profile = request('Snapshot')['profiles'][0]
                            profile['devices'][device] = dict(
                                dpi=[400, 800], active_dpi=0, report_rate=1000,
                                lighting=dict(effect='Off', color=[210, 246, 90], brightness=100, period_ms=3000),
                                headset=dict(sidetone=0, sleep_minutes=15, volume=70,
                                             microphone_gain=100, microphone_muted=False),
                                eq=[0] * 10, voice=dict(voice_config(0.), character='robot'),
                            )
                            saved = request('SaveProfile', dict(profile=profile, expected_revision=profile['revision']))
                            revision = next(p['revision'] for p in saved['profiles'] if p['id'] == profile['id'])
                            start = dict(source=source, profile_id=profile['id'], device_id=device,
                                         expected_revision=revision)
                            with ThreadPoolExecutor() as worker:
                                capture_start = os.fstat(recording.fileno()).st_size
                                startup = worker.submit(request, 'StartMicrophone', start, 'Operation timed out')
                                wait_for(marker.is_file, 'The helper did not attach microphone effects')
                                assert 'cleanup could not be verified' in startup.result(timeout=10)
                                levels = retained_robot_window(recording, capture_start)
                                assert min(levels['305.00'], levels['445.00']) > 600, levels
                            assert request('Snapshot')['voice']['phase'] == 'Failed'
                            pending, = state.glob('direct-mic-*.json')
                            original = json.loads(pending.read_text())
                            assert original['graph'] == marker.read_text()
                            assert Path(original['socket']) == retired_socket, original
                            assert original['peer']['pid'] == alternate.pid, original
                            assert stop_process(first) == 0
                            assert pending.is_file() and not service.exists()

                # The default core is healthy, but cannot prove retirement of
                # a graph held by another live server.
                with process(daemon, original_env):
                    wait_for(service.is_socket, 'The replacement service did not start')
                    assert request('Snapshot')['voice']['phase'] == 'Failed'
                    request('StopMicrophone')
                    assert request('Snapshot')['voice']['phase'] == 'Failed'
                    assert json.loads(pending.read_text()) == original
                    stop_process(alternate)
                    wait_for(lambda: not retired_socket.exists(), 'The retired PipeWire socket remained')
                    request('StopMicrophone')
                    assert request('Snapshot')['voice']['phase'] == 'Stopped'
                    assert not list(state.glob('direct-mic-*.json'))

        print(json.dumps(dict(fallback_socket=True, original_live_record_preserved=True,
                              retired_record_cleared=True, provisional_robot=levels)))


if __name__ == '__main__':
    if sys.argv[1:2] == ['--helper']:
        stall_readiness(*sys.argv[2:])
    else:
        parser = argparse.ArgumentParser(description=__doc__)
        parser.add_argument('binary', type=Path)
        parser.add_argument('helper', type=Path)
        args = parser.parse_args()
        run(args.binary.resolve(strict=True), args.helper.resolve(strict=True))
