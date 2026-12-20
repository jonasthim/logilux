#!/usr/bin/env python3
"""Exercise late direct-audio policy loading in a private PipeWire session."""

import argparse
from collections import Counter
from contextlib import contextmanager
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import tempfile
import uuid

from in_place_audio import capture_command, command, effect_lease, endpoints, node_record, running_client
from microphone_leases import input_fixture, voice_config
from microphone_release_handoff import spectrum, wait_for


COMPONENT = Path(__file__).resolve().parents[1] / 'packaging/wireplumber/eq-leases.lua'
MARKERS = {
    'logilux-in-place-eq-v2',
    'logilux-in-place-mic-retirement-v1',
    'logilux-in-place-mic-activation-v1',
    'logilux-in-place-surround-v3',
} | {f'logilux-in-place-{layout}mic-v{generation}'
     for generation in range(1, 3) for layout in ('', 'stereo-')}
CONFIG = '''
context.spa-libs = { support.* = support/libspa-support }
context.modules = [
  { name = libpipewire-module-protocol-native }
  { name = libpipewire-module-metadata }
]
wireplumber.profiles = { logilux-effects = { logilux.eq-leases = required } }
wireplumber.components = [
  { name = libwireplumber-module-lua-scripting type = module provides = support.lua-scripting }
  { name = logilux/eq-leases.lua type = script/lua provides = logilux.eq-leases requires = [ support.lua-scripting ] }
]
'''


def marker_counts():
    return Counter(re.findall(r'metadata.name = "(logilux-in-place-[^\"]+)"',
                              command('pw-cli', 'ls', 'Metadata')))


def prepare_policy(root):
    script = root / 'wireplumber-data/scripts/logilux/eq-leases.lua'
    script.parent.mkdir(parents=True)
    shutil.copyfile(COMPONENT, script)
    (root / 'activation.conf').write_text(CONFIG)


@contextmanager
def policy_process(root, copies):
    config = root / 'activation.conf'
    env = dict(os.environ, WIREPLUMBER_DATA_DIR=str(root / 'wireplumber-data'))
    with running_client(['wireplumber', '--config-file', str(config), '--profile', 'logilux-effects'],
                        env=env):
        expected = Counter({name: copies for name in MARKERS})
        wait_for(lambda: marker_counts() == expected,
                 f'Expected {copies} copy of each policy marker')
        yield


def identity(name):
    row = node_record(name)
    return row['id'], row['info']['props']['object.serial']


def defaults():
    return [command('pactl', f'get-default-{kind}') for kind in ('sink', 'source')]


def microphone_reader(helper, source):
    serial = int(identity(source)[1])
    spec = dict(source=dict(source=source, node=source, serial=serial, monitor=False,
                            layout='AuxMono'), graph=uuid.uuid4().hex,
                config=dict(voice_config(0.), character='robot'))
    return spec, [helper, 'probe-mic', json.dumps(spec)]


def eq_probe(helper, sink):
    spec = dict(sink=sink, serial=int(identity(sink)[1]), graph=uuid.uuid4().hex, gains=[0] * 10)
    return [helper, 'probe-eq', json.dumps(spec)]


def verify(helper):
    runtime = Path(os.environ['PIPEWIRE_RUNTIME_DIR'])
    assert runtime.parent.name.startswith('logilux-audio-qa-')
    assert os.environ.get('LOGILUX_PRIVATE_AUDIO') == '1'
    assert 'LOGILUX_PRIVATE_EQ_LEASES' not in os.environ
    assert not marker_counts(), 'The main session manager already loaded the Logilux policy'
    source = 'logilux_activation_input'
    recorder_name = 'logilux_activation_recorder'
    sink = 'logilux_qa_baseline'
    with tempfile.TemporaryDirectory(dir=runtime) as directory, input_fixture(runtime, source, 'aux0'):
        root = Path(directory)
        prepare_policy(root)
        origin = identity(source)
        spec, probe_mic = microphone_reader(helper, source)
        probe_eq = eq_probe(helper, sink)
        record = [*capture_command(source), '--channel-map=aux0', f'--property=node.name={recorder_name}']
        with tempfile.TemporaryFile(dir=runtime) as pcm, running_client(record, stdout=pcm):
            recorder = wait_for(lambda: identity(recorder_name), 'Recorder did not connect')
            routes, initial_defaults = endpoints(), defaults()

            def preserved():
                assert identity(recorder_name) == recorder and identity(source) == origin
                assert endpoints() == routes and defaults() == initial_defaults

            def measure():
                return spectrum(pcm, (375, 305, 445))

            def require_dry():
                levels = measure()
                assert levels['375.00'] > 3200 and max(levels['305.00'], levels['445.00']) < 100, levels
                return levels

            assert command(*probe_mic).endswith(' 2 no-policy')
            assert command(*probe_eq).endswith(' 1 no-policy')
            reply = command(helper, 'set-mic', json.dumps(dict(spec, report_update_status=True)))
            assert reply.startswith('Unchanged: ') and 'microphone policy is unavailable' in reply, reply
            legacy = subprocess.run([helper, 'set-mic', json.dumps(spec)],
                                    capture_output=True, text=True, timeout=4)
            assert legacy.returncode == 1 and not legacy.stdout, legacy
            dry_before = require_dry()
            with policy_process(root, copies=1):
                assert command(*probe_mic).endswith(' 2 yes')
                assert command(*probe_eq).endswith(' 1 yes')
                preserved()
                with effect_lease(helper, 'start-mic', spec):
                    robot = measure()
                    assert min(robot['305.00'], robot['445.00']) > 600, robot
                    preserved()
                dry_after = require_dry()
                preserved()
                conflict = 'Multiple Logilux audio policies are active'
                with effect_lease(helper, 'start-mic', spec, disconnected=True) as active:
                    with policy_process(root, copies=2):
                        assert active.wait(timeout=4) == 1
                        assert conflict in active.stderr.read()
                        for probe in (probe_mic, probe_eq):
                            result = subprocess.run(probe, capture_output=True, text=True, timeout=4)
                            assert result.returncode != 0, (probe[1], result.stdout)
                            assert conflict in result.stderr, result.stderr
                        require_dry()
                        preserved()
                wait_for(lambda: marker_counts() == Counter({name: 1 for name in MARKERS}),
                         'The duplicate policy markers are still registered')
                assert command(*probe_mic).endswith(' 2 yes')
                assert command(*probe_eq).endswith(' 1 yes')
            wait_for(lambda: not marker_counts(), 'Policy markers survived both owners')
            assert command(*probe_mic).endswith(' 2 no-policy')
            preserved()
    print(json.dumps(dict(recorder_preserved=True, source_preserved=True, defaults_preserved=True,
                          duplicate_owners_rejected=True, levels=dict(dry_before=dry_before,
                          robot=robot, dry_after=dry_after))))


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('helper', type=Path)
    verify(str(parser.parse_args().helper.resolve(strict=True)))
